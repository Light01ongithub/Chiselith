#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod media;
mod render;
mod ui;
mod win32;

use config::AppConfig;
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
    config: AppConfig,
    hosts: DcompHostSet,
    renderer: AsciiRenderer,
    player: MediaPlayer,
    tray: TrayController,
    watcher: ResilienceWatcher,
    settings: Option<SettingsWindow>,
    auto_paused: bool,
    pending_host_rebuild: bool,
    pending_tray_refresh: bool,
    last_guard_check: Instant,
    next_frame_at: Instant,
}

impl EngineState {
    fn init(start_minimized: bool) -> Result<Self, String> {
        let config = AppConfig::load_default();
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

        if let Some(frame) = player.take_latest_frame() {
            renderer.render_to_hosts(&frame, &config, &mut hosts, player.is_video);
        } else {
            let placeholder = default_placeholder_frame();
            renderer.render_to_hosts(&placeholder, &config, &mut hosts, false);
        }
        if !player.is_video {
            player.stop();
        }

        let settings = if start_minimized {
            None
        } else {
            Some(SettingsWindow::open(
                &config,
                hosts.hosts.len(),
                player.error.as_deref(),
            )?)
        };
        let watcher = ResilienceWatcher::new();

        win32::trim_working_set();
        let now = Instant::now();
        Ok(Self {
            config,
            hosts,
            renderer,
            player,
            tray,
            watcher,
            settings,
            auto_paused: false,
            pending_host_rebuild: false,
            pending_tray_refresh: false,
            last_guard_check: now,
            next_frame_at: now,
        })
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
                    self.apply_media_and_render();
                }
                Err(err) => {
                    log_runtime(&format!("host rebuild pending: {err}"));
                }
            }
        }
    }

    fn apply_media_and_render(&mut self) {
        self.player.stop();
        self.player = match &self.config.media_path {
            Some(path) if !self.auto_paused || !is_video_path(path) => {
                MediaPlayer::open(path, self.config.fps_cap)
            }
            _ => MediaPlayer::empty(),
        };

        if let Some(frame) = self.player.take_latest_frame() {
            self.renderer
                .render_to_hosts(&frame, &self.config, &mut self.hosts, self.player.is_video);
        } else if self.config.media_path.is_none() {
            let placeholder = default_placeholder_frame();
            self.renderer
                .render_to_hosts(&placeholder, &self.config, &mut self.hosts, false);
        }

        if let Some(s) = &self.settings {
            let msg = if let Some(err) = &self.player.error {
                format!("Error: {err}")
            } else if self.config.media_path.is_some() {
                "Applied to desktop".to_string()
            } else {
                "Cleared".to_string()
            };
            s.set_status(&msg);
        }
        win32::trim_working_set();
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

fn is_video_path(path: &Path) -> bool {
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
        if !s.auto_paused && s.player.is_video {
            (1000 / s.config.fps_cap.max(5)).clamp(16, 100)
        } else {
            200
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
                    &state.config,
                    state.hosts.hosts.len(),
                    state.player.error.as_deref(),
                ) {
                    state.settings = Some(s);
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
                UiEvent::Apply(new_cfg) => {
                    state.config = *new_cfg;
                    let _ = state.config.save_default();
                    state.apply_media_and_render();
                }
                UiEvent::CloseWindow => {
                    state.settings = None;
                    win32::trim_working_set();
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
        if now.duration_since(state.last_guard_check) >= Duration::from_millis(300) {
            state.last_guard_check = now;
            if !state.hosts.is_parent_alive() {
                state.pending_host_rebuild = true;
                state.pending_tray_refresh = true;
            } else if !state.pending_host_rebuild
                && !state.hosts.monitors_match(&win32::enumerate_monitors())
            {
                state.pending_host_rebuild = true;
            }
            if state.pending_host_rebuild || state.pending_tray_refresh {
                state.try_recover_hosts();
            }

            let new_auto = if state.config.auto_pause {
                let settings_hwnd = state.settings.as_ref().map(|s| s.hwnd_raw());
                win32::should_auto_pause(settings_hwnd)
            } else {
                false
            };

            if new_auto != state.auto_paused {
                state.auto_paused = new_auto;
                if let Some(p) = &state.config.media_path {
                    if is_video_path(p) {
                        state.apply_media_and_render();
                    }
                }
            }
        }

        if !state.auto_paused && state.player.is_video && now >= state.next_frame_at {
            if let Some(frame) = state.player.take_latest_frame() {
                state
                    .renderer
                    .render_to_hosts(&frame, &state.config, &mut state.hosts, true);
                let interval =
                    Duration::from_secs_f64(1.0 / state.config.fps_cap.max(5) as f64);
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
