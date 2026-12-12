use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct FrameBuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

struct FrameMailbox {
    latest: Option<FrameBuffer>,
    spare: Vec<u8>,
}

pub struct MediaPlayer {
    mailbox: Arc<Mutex<FrameMailbox>>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    child: Arc<Mutex<Option<Child>>>,
    pub is_video: bool,
    pub effective_fps: u32,
    pub duration_secs: Option<f64>,
    pub error: Option<String>,
}

impl MediaPlayer {
    pub fn empty() -> Self {
        Self {
            mailbox: Arc::new(Mutex::new(FrameMailbox {
                latest: None,
                spare: Vec::new(),
            })),
            stop_flag: Arc::new(AtomicBool::new(false)),
            worker: None,
            child: Arc::new(Mutex::new(None)),
            is_video: false,
            effective_fps: 30,
            duration_secs: None,
            error: None,
        }
    }

    pub fn open(path: &Path, fps_cap: u32) -> Self {
        Self::open_at(path, fps_cap, 0.0)
    }

    pub fn open_at(path: &Path, fps_cap: u32, seek_secs: f64) -> Self {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();

        if matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
            match load_static_image(path) {
                Ok(frame) => {
                    let mailbox = Arc::new(Mutex::new(FrameMailbox {
                        latest: Some(frame),
                        spare: Vec::new(),
                    }));
                    return Self {
                        mailbox,
                        stop_flag: Arc::new(AtomicBool::new(false)),
                        worker: None,
                        child: Arc::new(Mutex::new(None)),
                        is_video: false,
                        effective_fps: 30,
                        duration_secs: None,
                        error: None,
                    };
                }
                Err(err) => {
                    let mut player = Self::empty();
                    player.error = Some(err);
                    return player;
                }
            }
        }

        match spawn_video_stream(path, fps_cap, seek_secs) {
            Ok(player) => player,
            Err(err) => {
                let mut player = Self::empty();
                player.error = Some(err);
                player
            }
        }
    }

    pub fn take_latest_frame(&self) -> Option<FrameBuffer> {
        self.mailbox.lock().ok()?.latest.take()
    }

    pub fn recycle_frame(&self, frame: FrameBuffer) {
        if let Ok(mut guard) = self.mailbox.lock() {
            if guard.spare.is_empty() {
                guard.spare = frame.rgba;
            }
        }
    }

    pub fn trim_child_working_set(&self) {
        #[cfg(windows)]
        if let Ok(guard) = self.child.lock() {
            if let Some(child) = guard.as_ref() {
                use std::os::windows::io::AsRawHandle;
                crate::win32::trim_process_working_set(child.as_raw_handle() as isize);
            }
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MediaPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn load_static_image(path: &Path) -> Result<FrameBuffer, String> {
    let img = image::open(path).map_err(|e| format!("Image load failed: {e}"))?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(FrameBuffer {
        width: width.max(1),
        height: height.max(1),
        rgba: rgba.into_raw(),
    })
}

fn spawn_ffmpeg_child(
    path: &Path,
    vf: &str,
    seek_secs: Option<f64>,
) -> Result<(Child, std::process::ChildStdout), String> {
    let mut cmd = Command::new(resolve_tool("ffmpeg.exe"));
    // Cap decoder/filter/output threads for minimal heap + stacks; -re paces 1x real time.
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-filter_complex_threads",
        "1",
        "-re",
    ]);
    if let Some(seek) = seek_secs {
        cmd.args(["-ss", &format!("{seek:.2}")]);
    } else {
        cmd.args(["-stream_loop", "-1"]);
    }
    cmd.arg("-i")
        .arg(path)
        .args([
            "-an",
            "-threads",
            "1",
            "-vf",
            vf,
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| tool_missing_or_err("ffmpeg.exe", e))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg stdout was not piped".to_string())?;
    Ok((child, stdout))
}

fn spawn_video_stream(path: &Path, fps_cap: u32, seek_secs: f64) -> Result<MediaPlayer, String> {
    let (src_w, src_h, src_fps, duration_secs) = probe_video_details(path)?;
    // Cap longest edge to 640px with fast_bilinear scaling for ~60% lower FFmpeg CPU & RAM.
    let (out_w, out_h) = compute_scaled_dimensions(src_w, src_h, 640);
    let out_fps = effective_video_fps(fps_cap, src_fps);
    let vf = format!("fps={out_fps},scale={out_w}:{out_h}:flags=fast_bilinear");

    let initial_seek = if seek_secs > 0.05 {
        let wrapped = duration_secs
            .filter(|&d| d > 0.5)
            .map(|d| seek_secs % d)
            .unwrap_or(seek_secs);
        (wrapped > 0.05).then_some(wrapped)
    } else {
        None
    };

    let (child, mut stdout) = spawn_ffmpeg_child(path, &vf, initial_seek)?;
    let child_slot = Arc::new(Mutex::new(Some(child)));
    let child_for_thread = Arc::clone(&child_slot);
    let mailbox = Arc::new(Mutex::new(FrameMailbox {
        latest: None,
        spare: Vec::new(),
    }));
    let mailbox_for_thread = Arc::clone(&mailbox);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_for_thread = Arc::clone(&stop_flag);
    let path_owned = path.to_path_buf();
    let had_initial_seek = initial_seek.is_some();

    let byte_len = (out_w as usize) * (out_h as usize) * 4;
    let worker = thread::spawn(move || {
        let mut buf = vec![0u8; byte_len];
        let mut can_restart_loop = had_initial_seek;
        loop {
            while !stop_for_thread.load(Ordering::Relaxed) {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                if let Ok(mut guard) = mailbox_for_thread.lock() {
                    let prev = guard.latest.replace(FrameBuffer {
                        width: out_w,
                        height: out_h,
                        rgba: buf,
                    });
                    buf = if let Some(old) = prev {
                        old.rgba
                    } else if guard.spare.len() == byte_len {
                        std::mem::take(&mut guard.spare)
                    } else {
                        vec![0u8; byte_len]
                    };
                }
            }
            if let Ok(mut guard) = child_for_thread.lock() {
                if let Some(mut proc) = guard.take() {
                    let _ = proc.kill();
                    let _ = proc.wait();
                }
            }
            // After finishing the partial resumed pass (-ss -> EOF), switch to full -stream_loop -1.
            if stop_for_thread.load(Ordering::Relaxed) || !can_restart_loop {
                break;
            }
            can_restart_loop = false;
            match spawn_ffmpeg_child(&path_owned, &vf, None) {
                Ok((next_child, next_stdout)) => {
                    if let Ok(mut guard) = child_for_thread.lock() {
                        *guard = Some(next_child);
                    }
                    stdout = next_stdout;
                }
                Err(_) => break,
            }
        }
    });

    Ok(MediaPlayer {
        mailbox,
        stop_flag,
        worker: Some(worker),
        child: child_slot,
        is_video: true,
        effective_fps: out_fps,
        duration_secs,
        error: None,
    })
}

fn probe_video_details(path: &Path) -> Result<(u32, u32, Option<f64>, Option<f64>), String> {
    let mut cmd = Command::new(resolve_tool("ffprobe.exe"));
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height,avg_frame_rate:format=duration",
        "-of",
        "csv=p=0:s=x",
    ])
    .arg(path)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| tool_missing_or_err("ffprobe.exe", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ffprobe error: {}", err.trim()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_ffprobe_full(&text)
}

pub fn effective_video_fps(fps_cap: u32, src_fps: Option<f64>) -> u32 {
    let cap = fps_cap.clamp(5, 60);
    match src_fps {
        Some(sf) if sf.is_finite() && sf > 0.5 => cap.min(sf.round().clamp(5.0, 60.0) as u32),
        _ => cap,
    }
}

fn parse_ffprobe_fps(token: &str) -> Option<f64> {
    if let Some((num_s, den_s)) = token.split_once('/') {
        let num: f64 = num_s.trim().parse().ok()?;
        let den: f64 = den_s.trim().parse().ok()?;
        (den > 0.0 && num > 0.0).then_some(num / den)
    } else {
        token
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite() && *f > 0.0)
    }
}

fn parse_ffprobe_full(text: &str) -> Result<(u32, u32, Option<f64>, Option<f64>), String> {
    let mut stream_info = None;
    let mut duration = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if stream_info.is_none() && line.contains('x') {
            let mut parts = line.split('x');
            let w_s = parts.next().unwrap_or("");
            let h_s = parts.next().unwrap_or("");
            let (w, h) = parse_ffprobe_dimensions(&format!("{w_s}x{h_s}"))?;
            let fps = parts.next().and_then(parse_ffprobe_fps);
            stream_info = Some((w, h, fps));
        } else if duration.is_none() {
            duration = line.parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0);
        }
    }
    let (w, h, fps) = stream_info.ok_or_else(|| "ffprobe returned no video dimensions".to_string())?;
    Ok((w, h, fps, duration))
}

#[cfg(test)]
pub fn parse_ffprobe_info(text: &str) -> Result<(u32, u32, Option<f64>), String> {
    let (w, h, _, duration) = parse_ffprobe_full(text)?;
    Ok((w, h, duration))
}

pub fn parse_ffprobe_dimensions(text: &str) -> Result<(u32, u32), String> {
    let first_line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .ok_or_else(|| "ffprobe returned empty output".to_string())?;
    let (w_str, h_str) = first_line
        .trim()
        .split_once('x')
        .ok_or_else(|| format!("Unexpected ffprobe output: {first_line}"))?;
    let w: u32 = w_str
        .trim()
        .parse()
        .map_err(|_| format!("Invalid video width: {w_str}"))?;
    let h: u32 = h_str
        .trim()
        .parse()
        .map_err(|_| format!("Invalid video height: {h_str}"))?;
    if w == 0 || h == 0 {
        return Err("Video reported zero dimensions".to_string());
    }
    Ok((w, h))
}

pub fn compute_scaled_dimensions(src_w: u32, src_h: u32, max_edge: u32) -> (u32, u32) {
    if src_w.max(src_h) <= max_edge {
        return ((src_w.max(2)) & !1, (src_h.max(2)) & !1);
    }
    if src_w >= src_h {
        let out_w = (max_edge.max(2)) & !1;
        let scaled_h = ((src_h as u64 * out_w as u64) / src_w as u64).max(2) as u32;
        (out_w, (scaled_h + (scaled_h & 1)).max(2))
    } else {
        let out_h = (max_edge.max(2)) & !1;
        let scaled_w = ((src_w as u64 * out_h as u64) / src_h as u64).max(2) as u32;
        ((scaled_w + (scaled_w & 1)).max(2), out_h)
    }
}

fn resolve_tool(exe_name: &str) -> PathBuf {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    resolve_tool_with_dir(dir.as_deref(), exe_name)
}

pub fn resolve_tool_with_dir(exe_dir: Option<&Path>, exe_name: &str) -> PathBuf {
    if let Some(dir) = exe_dir {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe_name)
}

fn tool_missing_or_err(tool: &str, err: std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::NotFound {
        format!("{tool} not found next to chiselith.exe or on PATH — add it or choose JPG/PNG")
    } else {
        format!("Failed to run {tool}: {err}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_exe_adjacent_tool_before_path_fallback() {
        let dir = std::env::temp_dir().join("chiselith_tool_lookup_test");
        let _ = std::fs::create_dir_all(&dir);
        let fake_ffmpeg = dir.join("ffmpeg.exe");
        std::fs::write(&fake_ffmpeg, b"").unwrap();
        assert_eq!(resolve_tool_with_dir(Some(&dir), "ffmpeg.exe"), fake_ffmpeg);
        assert_eq!(
            resolve_tool_with_dir(Some(&dir), "ffprobe.exe"),
            PathBuf::from("ffprobe.exe")
        );
        let msg = tool_missing_or_err(
            "ffmpeg.exe",
            std::io::Error::new(std::io::ErrorKind::NotFound, "missing"),
        );
        assert!(msg.contains("JPG/PNG"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_ffprobe_dimensions() {
        assert_eq!(parse_ffprobe_dimensions("1920x1080\r\n").unwrap(), (1920, 1080));
        assert_eq!(
            parse_ffprobe_info("1920x1080\r\n12.500000\r\n").unwrap(),
            (1920, 1080, Some(12.5))
        );
        assert_eq!(
            parse_ffprobe_info("640x480\nN/A\n").unwrap(),
            (640, 480, None)
        );
        assert!(parse_ffprobe_dimensions("0x1080").is_err());
        assert!(parse_ffprobe_dimensions("invalid").is_err());
    }

    #[test]
    fn scales_4k_down_keeping_even_dims() {
        assert_eq!(compute_scaled_dimensions(3840, 2160, 1280), (1280, 720));
        assert_eq!(compute_scaled_dimensions(720, 1280, 640), (360, 640));
        assert_eq!(compute_scaled_dimensions(801, 601, 1280), (800, 600));
        assert_eq!(effective_video_fps(60, Some(29.97)), 30);
        assert_eq!(effective_video_fps(24, Some(60.0)), 24);
        let full = parse_ffprobe_full("720x1280x30/1\r\n15.5\r\n").unwrap();
        assert_eq!(full.0, 720);
        assert_eq!(full.1, 1280);
        assert_eq!(full.2, Some(30.0));
        assert_eq!(full.3, Some(15.5));
    }

    #[test]
    #[ignore = "requires local ffmpeg.exe / ffprobe.exe in PATH"]
    fn streams_mp4_frames_and_stops_cleanly() {
        let mp4 = std::env::temp_dir().join("chiselith_live_test.mp4");
        let gen = Command::new("ffmpeg")
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720:rate=30",
                "-t",
                "2",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&mp4)
            .status()
            .expect("ffmpeg test clip generation");
        assert!(gen.success());

        let mut player = MediaPlayer::open(&mp4, 30);
        assert!(player.is_video, "expected video stream: {:?}", player.error);
        assert!(player.error.is_none(), "unexpected error: {:?}", player.error);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
        let mut got = None;
        while std::time::Instant::now() < deadline {
            if let Some(frame) = player.take_latest_frame() {
                got = Some(frame);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let frame = got.expect("timed out waiting for ffmpeg RGBA frame");
        assert_eq!((frame.width, frame.height), (640, 360));
        assert_eq!(frame.rgba.len(), 640 * 360 * 4);
        assert!(player.duration_secs.is_some());
        player.stop();

        // Also test resume seek from ~1.0s on a 4s two-color video (blue first 2s, red last 2s).
        let seek_mp4 = std::env::temp_dir().join("chiselith_seek_test.mp4");
        let gen2 = Command::new("ffmpeg")
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=320x180:r=10:d=2[a];color=c=red:s=320x180:r=10:d=2[b];[a][b]concat=n=2:v=1:a=0",
                "-g",
                "10",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&seek_mp4)
            .status()
            .expect("ffmpeg seek clip generation");
        assert!(gen2.success());

        let mut resumed = MediaPlayer::open_at(&seek_mp4, 10, 2.1);
        assert!(resumed.is_video && resumed.error.is_none());
        let deadline2 = std::time::Instant::now() + std::time::Duration::from_secs(4);
        let mut rframe = None;
        while std::time::Instant::now() < deadline2 {
            if let Some(f) = resumed.take_latest_frame() {
                rframe = Some(f);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let rf = rframe.expect("timed out waiting for resumed frame");
        // Resumed at 2.1s -> should be red (R > B), not blue!
        assert!(rf.rgba[0] > 180 && rf.rgba[2] < 80, "expected red resumed frame, got RGB=({},{},{})", rf.rgba[0], rf.rgba[1], rf.rgba[2]);
        resumed.stop();

        let _ = std::fs::remove_file(&mp4);
        let _ = std::fs::remove_file(&seek_mp4);
    }
}
