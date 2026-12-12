#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod media;
mod render;
mod ui;
mod win32;

use config::{AppConfig, WallpaperHistory};
use media::{FrameBuffer, MediaPlayer};
use render::AsciiRenderer;
use std::path::Path;
use std::time::{Duration, Instant};
use ui::{SettingsWindow, TrayAction, TrayController, UiEvent};
use win32::{DcompHostSet, ResilienceWatcher};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, KillTimer, PeekMessageW, SetProcessDPIAware, SetTimer, TranslateMessage,
    WaitMessage, MSG, PM_REMOVE, WM_QUIT,
};

struct EngineState {
    saved_config: AppConfig,
    active_config: AppConfig,
    history: WallpaperHistory,
    hosts: DcompHostSet,
    renderer: AsciiRenderer,
    player: MediaPlayer,
    preview_frame: Option<FrameBuffer>,
    tray: TrayController,
    watcher: ResilienceWatcher,
    settings: Option<SettingsWindow>,
    auto_paused: bool,
    video_elapsed_secs: f64,
    video_started_at: Option<Instant>,
    pending_host_rebuild: bool,
    pending_tray_refresh: bool,
    last_guard_check: Instant,
    last_monitor_check: Instant,
    video_trimmed: bool,
    next_frame_at: Instant,
}

impl EngineState {
    fn init(start_minimized: bool) -> Result<Self, String> {
        let config = AppConfig::load_default();
        let history = WallpaperHistory::load_default();
        let (mut hosts, host_summary) = win32::create_monitor_hosts()?;
        log_runtime(&format!("hosts: {host_summary}"));
        let mut renderer = AsciiRenderer::new(&config);
        let tray = TrayController::new()?;
        let mut player = match &config.media_path {
            Some(path) => {
                let p = MediaPlayer::open(path, config.fps_cap);
                if let Some(err) = &p.error {
                    log_runtime(&format!("media open error: {err}"));
                }
                p
            }
            None => MediaPlayer::empty(),
        };

        let frame_opt = player.take_latest_frame();
        if let Some(frame) = &frame_opt {
            renderer.render_to_hosts(frame, &config, &mut hosts, player.is_video || !start_minimized);
        } else {
            let placeholder = default_placeholder_frame();
            renderer.render_to_hosts(&placeholder, &config, &mut hosts, !start_minimized);
        }
        let preview_frame = if (!start_minimized && !player.is_video) || player.is_optimizing {
            frame_opt
        } else {
            None
        };
        if !player.is_video {
            player.stop();
        }
        let video_started_at =
            (player.is_video && !player.is_optimizing && player.error.is_none()).then(Instant::now);

        let settings = if start_minimized {
            None
        } else {
            Some(SettingsWindow::open(
                &config,
                hosts.hosts.len(),
                player.error.as_deref(),
                &history,
            )?)
        };
        let watcher = ResilienceWatcher::new();

        win32::trim_working_set();
        let now = Instant::now();
        Ok(Self {
            saved_config: config.clone(),
            active_config: config,
            history,
            hosts,
            renderer,
            player,
            preview_frame,
            tray,
            watcher,
            settings,
            auto_paused: false,
            video_elapsed_secs: 0.0,
            video_started_at,
            pending_host_rebuild: false,
            pending_tray_refresh: false,
            last_guard_check: now,
            last_monitor_check: now,
            video_trimmed: false,
            next_frame_at: now,
        })
    }

    fn record_video_progress_and_stop(&mut self) {
        if let Some(started) = self.video_started_at.take() {
            let mut total = self.video_elapsed_secs + started.elapsed().as_secs_f64();
            if let Some(dur) = self.player.duration_secs.filter(|&d| d > 0.5) {
                total %= dur;
            }
            self.video_elapsed_secs = total;
        }
        self.player.stop();
        self.player = MediaPlayer::empty();
    }

    fn try_recover_hosts(&mut self) {
        if self.pending_tray_refresh {
            match TrayController::new() {
                Ok(new_tray) => {
                    self.tray = new_tray;
                    self.pending_tray_refresh = false;
                    log_runtime("tray re-registered after Explorer restart");
                }
                Err(err) => {
                    log_runtime(&format!("tray re-register pending: {err}"));
                }
            }
        }
        if self.pending_host_rebuild {
            match win32::create_monitor_hosts() {
                Ok((new_hosts, summary)) => {
                    self.hosts = new_hosts;
                    self.pending_host_rebuild = false;
                    log_runtime(&format!("hosts rebuilt: {summary}"));
                    if let Some(s) = &self.settings {
                        s.set_monitor_count(self.hosts.hosts.len());
                    }
                    self.apply_media_and_render(false);
                }
                Err(err) => {
                    log_runtime(&format!("host rebuild pending: {err}"));
                }
            }
        }
    }

    fn apply_media_and_render(&mut self, update_status: bool) {
        self.apply_media_with_policy(update_status, true);
    }

    fn apply_media_with_policy(&mut self, update_status: bool, allow_proxy: bool) {
        let keep_preview = self.settings.is_some();
        let prev_is_video = self.player.is_video;
        if prev_is_video {
            self.record_video_progress_and_stop();
        } else {
            self.player.stop();
        }

        self.player = match &self.active_config.media_path {
            Some(path) if !self.auto_paused || !is_video_path(path) => {
                if is_video_path(path) {
                    MediaPlayer::open_at_with_policy(
                        path,
                        self.active_config.fps_cap,
                        self.video_elapsed_secs,
                        allow_proxy,
                    )
                } else {
                    MediaPlayer::open(path, self.active_config.fps_cap)
                }
            }
            _ => MediaPlayer::empty(),
        };
        if self.player.is_video && !self.player.is_optimizing && self.player.error.is_none() {
            self.video_started_at = Some(Instant::now());
            self.video_trimmed = false;
        } else {
            self.video_started_at = None;
        }

        let frame_opt = self.player.take_latest_frame();
        if let Some(frame) = &frame_opt {
            self.renderer.render_to_hosts(
                frame,
                &self.active_config,
                &mut self.hosts,
                self.player.is_video || keep_preview,
            );
            if keep_preview || self.player.is_optimizing {
                self.preview_frame = frame_opt;
            }
        } else if self.active_config.media_path.is_none() {
            self.preview_frame = None;
            let placeholder = default_placeholder_frame();
            self.renderer.render_to_hosts(
                &placeholder,
                &self.active_config,
                &mut self.hosts,
                keep_preview,
            );
        }
        if !self.player.is_video {
            self.player.stop();
        }

        if let Some(s) = &self.settings {
            s.set_media_error(self.player.error.as_deref());
            if self.player.is_optimizing {
                s.set_status("Optimizing...");
            } else if update_status {
                let msg = if self.player.error.is_some() {
                    "Media error"
                } else if self.active_config.media_path.is_some() {
                    "Applied to desktop"
                } else {
                    "Cleared"
                };
                s.set_status(msg);
            }
        }
        win32::trim_working_set();
    }

    fn preview_config(&mut self, cfg: AppConfig) {
        let same_media = self.active_config.media_path == cfg.media_path;
        let same_fps = self.active_config.fps_cap == cfg.fps_cap;
        self.active_config = cfg;

        if !same_media {
            self.video_elapsed_secs = 0.0;
            self.video_started_at = None;
            self.preview_frame = None;
            self.apply_media_and_render(false);
            return;
        }

        if let Some(frame) = &self.preview_frame {
            self.renderer
                .render_to_hosts(frame, &self.active_config, &mut self.hosts, true);
        } else if self.active_config.media_path.is_none() {
            let placeholder = default_placeholder_frame();
            self.renderer.render_to_hosts(
                &placeholder,
                &self.active_config,
                &mut self.hosts,
                true,
            );
        }

        if self.player.is_video && !same_fps && !self.auto_paused && !self.player.is_optimizing {
            self.record_video_progress_and_stop();
            self.apply_media_and_render(false);
        }
    }
}

fn default_placeholder_frame() -> FrameBuffer {
    FrameBuffer {
        width: 2,
        height: 2,
        rgba: vec![
            18, 22, 28, 255, 24, 30, 38, 255, 24, 30, 38, 255, 18, 22, 28, 255,
        ],
    }
}

pub fn is_video_path(path: &Path) -> bool {
    !matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png")
    )
}

fn app_data_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join("chiselith"))
}

pub fn log_runtime(line: &str) {
    if let Some(dir) = app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("runtime.log"))
        {
            use std::io::Write;
            let _ = writeln!(f, "{line}");
        }
    }
}

fn clear_runtime_log() {
    if let Some(dir) = app_data_dir() {
        let _ = std::fs::remove_file(dir.join("runtime.log"));
    }
}

fn report_fatal(message: &str) {
    log_runtime(&format!("FATAL: {message}"));
    if let Some(dir) = app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("error.log"), message);
    }
    eprintln!("chiselith error: {message}");
    win32::show_error_box("Chiselith Error", message);
}

fn main() {
    if std::env::args().any(|a| a == "--pick-file") {
        ui::run_file_picker_and_print();
        return;
    }

    win32::install_ctrl_c_handler();
    unsafe {
        let _ = SetProcessDPIAware();
    }

    let Some(_instance_guard) = win32::acquire_single_instance() else {
        win32::show_error_box(
            "Chiselith",
            "Chiselith is already running (check the system tray '#' icon).",
        );
        return;
    };
    clear_runtime_log();
    log_runtime("starting chiselith (D3D11 + DirectComposition engine)");

    std::panic::set_hook(Box::new(|info| {
        report_fatal(&format!("Panic: {info}"));
    }));

    let start_minimized = std::env::args().any(|a| a == "--minimized");
    let mut state = match EngineState::init(start_minimized) {
        Ok(s) => s,
        Err(err) => {
            report_fatal(&err);
            return;
        }
    };

    let desired_timer_ms = |s: &EngineState| -> u32 {
        if !s.auto_paused && s.player.is_video && !s.player.is_optimizing {
            (1000 / s.player.effective_fps.clamp(5, 60)).clamp(16, 100)
        } else if s.player.is_optimizing {
            200
        } else {
            400
        }
    };
    let mut active_timer_ms = desired_timer_ms(&state);
    let timer_id = unsafe { SetTimer(None, 0, active_timer_ms, None) };
    let mut msg = MSG::default();

    loop {
        if unsafe { WaitMessage() }.is_err() {
            break;
        }
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                state.player.stop();
                if timer_id != 0 {
                    unsafe {
                        let _ = KillTimer(None, timer_id);
                    }
                }
                return;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if win32::ctrl_c_requested() {
            state.player.stop();
            break;
        }

        match state.tray.poll_action() {
            TrayAction::OpenSettings => {
                if let Some(s) = &state.settings {
                    s.focus();
                } else if let Ok(s) = SettingsWindow::open(
                    &state.saved_config,
                    state.hosts.hosts.len(),
                    state.player.error.as_deref(),
                    &state.history,
                ) {
                    if state.player.is_optimizing {
                        s.set_status("Optimizing...");
                    }
                    state.settings = Some(s);
                    if let Some(p) = &state.saved_config.media_path {
                        if !is_video_path(p) && state.preview_frame.is_none() {
                            let tmp = MediaPlayer::open(p, state.saved_config.fps_cap);
                            state.preview_frame = tmp.take_latest_frame();
                        }
                    }
                }
            }
            TrayAction::Quit => {
                state.player.stop();
                break;
            }
            TrayAction::None => {}
        }

        for ev in ui::drain_ui_events() {
            match ev {
                UiEvent::Preview(new_cfg) => {
                    state.preview_config(*new_cfg);
                }
                UiEvent::Apply(new_cfg) => {
                    let media_changed = state.saved_config.media_path != new_cfg.media_path;
                    state.saved_config = *new_cfg;
                    let _ = state.saved_config.save_default();
                    if media_changed {
                        state.video_elapsed_secs = 0.0;
                        state.video_started_at = None;
                        state.preview_frame = None;
                    }
                    let same_live = state.active_config == state.saved_config
                        && (!state.player.is_video
                            || state.video_started_at.is_some()
                            || state.player.is_optimizing);
                    state.active_config = state.saved_config.clone();
                    if same_live
                        && (state.preview_frame.is_some()
                            || state.player.is_video
                            || state.player.is_optimizing)
                    {
                        if let Some(s) = &state.settings {
                            s.set_media_error(state.player.error.as_deref());
                            let msg = if state.player.error.is_some() {
                                "Media error"
                            } else if state.player.is_optimizing {
                                "Optimizing..."
                            } else if state.active_config.media_path.is_some() {
                                "Applied to desktop"
                            } else {
                                "Cleared"
                            };
                            s.set_status(msg);
                        }
                    } else {
                        state.apply_media_and_render(true);
                    }
                    if state.player.error.is_none() {
                        if let Some(path) = &state.saved_config.media_path {
                            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                            state
                                .history
                                .record(&state.saved_config, is_video_path(path), size);
                            let _ = state.history.save_default();
                            if let Some(s) = &state.settings {
                                s.set_history(&state.history);
                            }
                        }
                    }
                }
                UiEvent::DeleteHistory(indices) => {
                    let removed: Vec<_> = indices
                        .iter()
                        .filter_map(|&i| state.history.entries.get(i).filter(|e| e.is_video).map(|e| e.path.clone()))
                        .collect();
                    state.history.delete_indices(&indices);
                    for path in removed {
                        media::remove_cache_for_path(&path);
                    }
                    let _ = state.history.save_default();
                    if let Some(s) = &state.settings {
                        s.set_history(&state.history);
                    }
                }
                UiEvent::ClearHistory => {
                    state.history.clear();
                    media::clear_all_cache();
                    let _ = state.history.save_default();
                    if let Some(s) = &state.settings {
                        s.set_history(&state.history);
                    }
                }
                UiEvent::CloseWindow => {
                    state.settings = None;
                    state.preview_frame = None;
                    if state.active_config != state.saved_config {
                        let media_changed =
                            state.active_config.media_path != state.saved_config.media_path;
                        state.active_config = state.saved_config.clone();
                        if media_changed {
                            state.video_elapsed_secs = 0.0;
                            state.video_started_at = None;
                        }
                        state.apply_media_and_render(false);
                    } else {
                        win32::trim_working_set();
                        state.player.trim_child_working_set();
                    }
                }
                UiEvent::Quit => {
                    state.player.stop();
                    if timer_id != 0 {
                        unsafe {
                            let _ = KillTimer(None, timer_id);
                        }
                    }
                    return;
                }
            }
        }

        let events = state.watcher.poll_events();
        if events.display_changed {
            state.pending_host_rebuild = true;
        }
        if events.explorer_restarted {
            state.pending_host_rebuild = true;
            state.pending_tray_refresh = true;
        }

        let now = Instant::now();
        if now.duration_since(state.last_guard_check) >= Duration::from_millis(400) {
            state.last_guard_check = now;
            if !state.hosts.is_parent_alive() {
                state.pending_host_rebuild = true;
                state.pending_tray_refresh = true;
            } else if !state.pending_host_rebuild
                && now.duration_since(state.last_monitor_check) >= Duration::from_millis(2000)
            {
                state.last_monitor_check = now;
                if !state.hosts.monitors_match(&win32::enumerate_monitors()) {
                    state.pending_host_rebuild = true;
                }
            }
            if state.pending_host_rebuild || state.pending_tray_refresh {
                state.try_recover_hosts();
            }

            let new_auto = if state.active_config.auto_pause {
                let settings_hwnd = state.settings.as_ref().map(|s| s.hwnd_raw());
                win32::should_auto_pause(settings_hwnd)
            } else {
                false
            };

            if new_auto != state.auto_paused {
                state.auto_paused = new_auto;
                if let Some(p) = &state.active_config.media_path {
                    if is_video_path(p) {
                        state.apply_media_and_render(false);
                    }
                }
            }
        }

        if let Some(proxy_res) = state.player.poll_proxy_ready() {
            match proxy_res {
                Ok(()) => {
                    log_runtime("video proxy cache ready; switching to optimized playback");
                    state.apply_media_and_render(state.settings.is_some());
                }
                Err(err) => {
                    log_runtime(&format!("proxy optimization skipped ({err}); falling back to direct stream"));
                    state.apply_media_with_policy(state.settings.is_some(), false);
                }
            }
        }

        if state.player.is_video
            && !state.player.is_optimizing
            && !state.auto_paused
            && state.settings.is_none()
            && !state.video_trimmed
            && state
                .video_started_at
                .is_some_and(|t| now.duration_since(t) >= Duration::from_secs(3))
        {
            state.video_trimmed = true;
            win32::trim_working_set();
            state.player.trim_child_working_set();
        }

        if !state.auto_paused
            && state.player.is_video
            && !state.player.is_optimizing
            && now >= state.next_frame_at
        {
            if let Some(frame) = state.player.take_latest_frame() {
                let keep_preview = state.settings.is_some();
                state
                    .renderer
                    .render_to_hosts(&frame, &state.active_config, &mut state.hosts, true);
                if keep_preview {
                    state.preview_frame = Some(frame);
                } else {
                    state.player.recycle_frame(frame);
                }
                let interval =
                    Duration::from_secs_f64(1.0 / state.player.effective_fps.max(5) as f64);
                state.next_frame_at = now + interval;
            }
        }

        let target_ms = desired_timer_ms(&state);
        if target_ms != active_timer_ms && timer_id != 0 {
            active_timer_ms = target_ms;
            unsafe {
                let _ = SetTimer(None, timer_id, active_timer_ms, None);
            }
        }
    }

    state.player.stop();
    if timer_id != 0 {
        unsafe {
            let _ = KillTimer(None, timer_id);
        }
    }
}
