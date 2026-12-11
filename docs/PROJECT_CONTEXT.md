# Project Context

## 1. Overview
A **lightweight native Rust Windows desktop live wallpaper engine (`Chiselith`)** that converts media (`JPG`, `PNG`, `MP4` and other video files) into real-time ASCII art and renders it behind Windows desktop icons.

## 2. Settled Design Decisions (v1 Scope)
| Area | Decision |
| :--- | :--- |
| **Platform** | Windows desktop (`WorkerW` / `Progman` parenting behind `SHELLDLL_DefView`) |
| **Language / Runtime** | Native **Rust** (lightweight background footprint) |
| **Media Inputs (v1)** | Static images (`JPG`, `PNG` decoded natively in Rust) + video files (`MP4` and other video formats) |
| **Video Decoding** | `ffmpeg.exe` subprocess streaming raw frames (capped at 640px width for minimal RAM & pipe overhead) |
| **Rendering Pipeline** | CPU ASCII rasterizer (`fontdue` glyph cache) + native D3D11/DirectComposition (`IDCompositionDevice` + `CreateSwapChainForComposition`) — zero shader compiler (`igc64`/`d3dcompiler`) or `wgpu` overhead |
| **Visual Modes** | True-color RGB + Monochrome / custom two-tone tint modes; core controls: char ramp, cell size (density), brightness/contrast, FPS cap, aspect fit (`Cover` / `Contain` / `Stretch`), rotation (`0°`/`90°`/`180°`/`270°`) |
| **UI & Control Surface** | System tray icon (`tray-icon`) + native Win32 Settings window (`ChooseColorW`, trackbars, **Apply**, **Quit**) + isolated `--pick-file` subprocess (`GetOpenFileNameW`) |
| **Multi-Monitor** | Auto-cover all connected monitors; same active media & ASCII settings rendered cleanly on each monitor (adapted to each monitor's resolution/aspect ratio) |
| **Audio** | Silent only in v1 (no audio playback/sync) |
| **Interactivity** | Passive background behind desktop icons (no mouse-reactive effects; clicks pass through normally) |
| **Power / Idle** | Auto-pause rendering when a fullscreen app/game is focused or workstation is locked |

## 3. Implemented Architecture
- **Win32 Desktop Layer** ([`src/win32.rs`](../src/win32.rs)): Discovers `WorkerW` / `Progman` behind `SHELLDLL_DefView` (Win10 sibling `WorkerW` + Win11 `24H2`/`26H2` `Progman` behind `DefView`), attaches a native D3D11 + DirectComposition (`IDCompositionTarget` + `CreateSwapChainForComposition`) visual per monitor, trims idle pages with `EmptyWorkingSet`, and detects fullscreen/lock via `SHQueryUserNotificationState` + monitor rect checks.
- **CPU + DirectComposition ASCII Renderer** ([`src/render.rs`](../src/render.rs)): Builds a compact `fontdue` Consolas glyph-coverage cache (`GlyphCache`) and uploads BGRA ASCII frames directly via `UpdateSubresource` + `Present(0, 0)` (reusing/dropping the CPU scratch buffer for static images).
- **Media Pipeline** ([`src/media.rs`](../src/media.rs)): Pure-Rust `image` crate decoding for `JPG`/`PNG` (dropped immediately after rendering static images); `ffprobe.exe` + `ffmpeg.exe` (`CREATE_NO_WINDOW`, `-stream_loop -1`, max width 640px) streaming raw RGBA frames on a background thread.
- **UI & Tray** ([`src/ui.rs`](../src/ui.rs)): `tray-icon` menu (`Open Settings`, `Quit`) + native Win32 Settings window (`Segoe UI`, trackbars, `ChooseColorW`, **Apply**, **Reset Defaults**, **Quit**) + isolated `--pick-file` subprocess so shell/OneDrive file-dialog DLLs never remain in the background process.
- **Persistence & Loop** ([`src/config.rs`](../src/config.rs), [`src/main.rs`](../src/main.rs)): Persists `AppConfig` to `%APPDATA%\chiselith\config.json`; uses a pure Win32 `WaitMessage` + adaptive `SetTimer` loop (`200ms` idle / `fps_cap` video).

## 4. Environment Status (Verified on Host)
- **Ready**:
  - `rustc` `1.100.1` & `cargo` `1.100.1` (`C:\Users\anujg\.cargo\bin`, in User `PATH`).
  - Visual Studio Build Tools 2022 (`17.14.46`, MSVC `14.44.35207` with `VC.Tools.x86.x64`) at `C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`.
  - `ffmpeg.exe` (`C:\Users\anujg\Downloads\ffmpeg-9.0.2-essentials_build\ffmpeg-9.0.2-essentials_build\bin\ffmpeg.exe`).
  - `node` (`v24.15.0`), `python` (`3.12`), `git` (`2.55.0`).

## 5. Engineering Workflow & Active Skills
- **Ponytail (`full` mode)** is installed globally in Antigravity (`~/.gemini/config/skills/ponytail*`) and enforced for this project via [`AGENTS.md`](../AGENTS.md): keep modules flat, dependencies minimal, and diffs as small as completely solves the task.
- **Active Skill Registry**: See [`docs/SKILLS.md`](SKILLS.md) for the maintained list of workspace (`.agents/skills/`) and global (`~/.gemini/config/skills/`) skills and when each should be used.

## 6. Current Project Status
- **Stage**: v1 Ultra-Low-RAM D3D11+DirectComposition Engine Verified Live (`6.16 MB` Working Set / `76.23 MB` Private RAM; wallpaper confirmed applying on Win11 `26H2` desktop).
- **Verified Checks**:
  - `cargo clippy --all-targets -- -D warnings` — 0 warnings.
  - `cargo test` — 5/5 unit tests passing (`config`, `media`, `render`).
  - `cargo build --release` — `target\release\chiselith.exe` (`1.27 MB`) built cleanly.
  - Live desktop run (`PID 18444`, Win11 `26H2` `26300`): `DirectComposition D3D11 Present succeeded`; `6.16 MB` Working Set / `76.23 MB` Private Memory (down from `378.66 MB` / `322.81 MB` with `wgpu` DX12).
- **Next Steps**:
  1. Visually verify live `.mp4` wallpaper playback, FPS cap, and fullscreen/lock auto-pause directly on your interactive Windows desktop (sandboxed `run_command` desktop `exebox-*` isolates `Progman`, while `ffprobe`/`ffmpeg` `.mp4` streaming + clean stop verified via `--ignored` test).
  2. **Release & Distribution Pipeline (`installer.iss`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`)**:
     - Builds a single per-user Inno Setup `Chiselith-Setup-v<version>.exe` (`PrivilegesRequired=lowest` to `{localappdata}\Programs\Chiselith\`) bundling `chiselith.exe`, private `ffmpeg.exe` + `ffprobe.exe`, and `FFMPEG-LICENSE.txt` without touching system `PATH`.
     - `src/media.rs` (`resolve_tool_with_dir`) checks exe-adjacent `ffmpeg.exe`/`ffprobe.exe` first before falling back to `PATH` and surfaces a clear missing-FFmpeg error message; uninstalling removes program files, Start Menu shortcut, `HKCU\...\Run\Chiselith`, and `%APPDATA%\chiselith\`.

## 7. Modification Log
- **2026-12-10**: Installed `grill-me` and `grilling` skills in `.agents/skills/`; completed `/grill-me` design interview; created `AGENTS.md`, `docs/PROJECT_CONTEXT.md`, and `docs/KNOWLEDGE_GRAPH.md`.
- **2026-12-10**: Installed `ponytail` skill suite (`ponytail`, `ponytail-audit`, `ponytail-debt`, `ponytail-gain`, `ponytail-help`, `ponytail-review`) globally in `~/.gemini/config/skills/`; activated Ponytail (`full`) ruleset in `AGENTS.md` and flattened the planned `src/` layout in `docs/KNOWLEDGE_GRAPH.md`.
- **2026-12-10**: Reviewed `sickn33/agentic-awesome-skills` (3,327 skills) and installed the 3 project-relevant skills (`rust-pro`, `rust-binary-record-byte-order`, `windows-agent-shell`) into `.agents/skills/`; updated `docs/KNOWLEDGE_GRAPH.md` and `docs/PROJECT_CONTEXT.md`.
- **2026-12-10**: Added maintained [`docs/SKILLS.md`](SKILLS.md) listing all active workspace and global skills for this project, and linked it into `AGENTS.md`, `docs/KNOWLEDGE_GRAPH.md`, and `docs/PROJECT_CONTEXT.md`.
- **2026-12-11**: Verified host toolchain installed (`rustc 1.100.1`, `cargo 1.100.1`, VS Build Tools 2022 MSVC `14.44.35207`); updated `docs/PROJECT_CONTEXT.md` environment status.
- **2026-12-11**: Built v1 MVP (`Cargo.toml`, `src/main.rs`, `src/config.rs`, `src/win32.rs`, `src/media.rs`, `src/render.rs`, `src/ascii.wgsl`, `src/ui.rs`); verified `cargo clippy`, 6 unit tests, and `cargo build`; updated `docs/PROJECT_CONTEXT.md` and `docs/KNOWLEDGE_GRAPH.md`.
- **2026-12-11**: Fixed `0xc0000409` crash root cause (replaced invalid `WS_POPUP | WS_CHILD` style, switched DX12 to `DxgiFromVisual` DirectComposition for cross-process `WorkerW` swapchains, added `0x052C(0, 0)` fallback, and replaced panics inside `winit` callbacks with `%APPDATA%\ascii_wallpaper\error.log` + `MessageBoxW`); verified `cargo build --release` and 6/6 tests.
- **2026-12-11**: Enabled `egui`'s `default_fonts` feature in `Cargo.toml` (fixes missing-glyph `□□□` tofu boxes in `egui 0.38`) and added an in-window **Quit** button in `src/ui.rs` / `src/main.rs`; verified `cargo clippy`, 6/6 tests, and `cargo build --release`.
- **2026-12-11**: Added `AttachConsole(ATTACH_PARENT_PROCESS)` + `SetConsoleCtrlHandler` in `src/win32.rs` / `src/main.rs` so `Ctrl + C` cleanly stops release GUI builds launched from PowerShell; updated `docs/KNOWLEDGE_GRAPH.md` and `docs/PROJECT_CONTEXT.md`.
- **2026-12-11**: Fixed Windows 11 26H2 (build 26300) desktop hosting (`Progman` direct child behind `SHELLDLL_DefView` with `WS_POPUP`->`WS_CHILD` style swap), added single-instance mutex (`acquire_single_instance`), opened Settings window on launch (`--minimized` to start in tray), and added `%APPDATA%\ascii_wallpaper\runtime.log` diagnostics.
- **2026-12-11**: Fixed `wgpu` surface validation loop (`Suboptimal(frame)` was calling `configure()` before `present()`), prioritized `DX12` (`DxgiFromVisual`) over `Vulkan` for `Progman` composition, swapped `WS_EX_TRANSPARENT` for `WM_NCHITTEST` `HTTRANSPARENT`, and replaced Pause/Resume with draft editing + **Apply** button in `src/ui.rs` / `src/main.rs`.
- **2026-12-11**: Replaced `wgpu`, `egui`, `winit`, `rfd`, and `bytemuck` with Option 3 ultra-low-RAM Win32 GDI (`CreateDIBSection` + `BitBlt`), native Win32 Settings window, `--pick-file` isolated file dialog, and `EmptyWorkingSet` trimming; removed `src/ascii.wgsl`; binary shrank to `1.23 MB`; verified `cargo clippy`, 5/5 tests, and `cargo build --release`.
- **2026-12-11**: Measured live static-image run (`furi.jpg`, `PID 19312`): `5.08 MB` Working Set / `10.85 MB` Private Memory (98.7% reduction from `378.66 MB`).
- **2026-12-11**: Added `WS_EX_LAYERED` + `SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA)` in `src/win32.rs` so DWM composites GDI child surfaces inside Windows 11 `24H2`/`26H2` `WS_EX_NOREDIRECTIONBITMAP` `Progman` between `SHELLDLL_DefView` and `WorkerW`.
- **2026-12-11**: Switched `present_dib()` to `UpdateLayeredWindow` (with `SetLayeredWindowAttributes`+`BitBlt` fallback), pushed `Progman`'s child `WorkerW` behind our surface, and added `EnumChildWindows(Progman)` Z-order logging in `runtime.log`.
- **2026-12-11**: Added `app.manifest` + `build.rs` (`/MANIFEST:EMBED`) declaring Windows 10/11 `<supportedOS>` compatibility (required by Windows DWM to composite `WS_EX_LAYERED` on `WS_CHILD` windows) and Common-Controls v6 theming; verified embedded manifest + `cargo clippy`, 5/5 tests, and `cargo build --release`.
- **2026-12-11**: Replaced GDI `UpdateLayeredWindow` (invisible inside Win11 `26H2` `WS_EX_NOREDIRECTIONBITMAP` `Progman`) with native **D3D11 + DirectComposition** (`CreateTargetForHwnd` + `CreateSwapChainForComposition` + `UpdateSubresource`) in `src/win32.rs` / `src/render.rs` — keeping the lean Win32 UI and avoiding `wgpu`/`D3D12`/`igc64`; verified `cargo clippy`, 5/5 tests, and `cargo build --release`.
- **2026-12-11**: Verified live D3D11+DirectComposition run (`PID 18444`): wallpaper applies cleanly behind desktop icons at `6.16 MB` Working Set / `76.23 MB` Private Memory.
- **2026-12-11**: Added `-re` real-time pacing flag to `ffmpeg.exe` in `src/media.rs` so video playback runs at 1x speed without spinning CPU; verified `cargo clippy`, 5/5 tests, and `cargo build --release`.
- **2026-12-11**: Added `Rotation` (`0°` / `90°` / `180°` / `270°`) support across `src/config.rs`, `src/render.rs`, and `src/ui.rs` so vertical images/videos can be rotated to landscape; verified `cargo clippy`, 6/6 tests, and `cargo build --release`.
- **2026-12-11**: Reorganized `src/ui.rs` Settings window into 3 Win32 group sections (`Media Source`, `ASCII Style`, `Layout & Playback`) with centered `AdjustWindowRectEx` sizing, live `Glyph`/`Bg` color swatches, `TrueColor` glyph-picker disable state, and live `Unapplied changes` status indicator; verified `cargo clippy`, 6/6 tests, and `cargo build --release`.
- **2026-12-11**: Replaced standard Win32 child controls in `src/ui.rs` with a double-buffered GDI custom-painted dark rounded-card Settings window (`DwmSetWindowAttribute` dark chrome + `Win32_Graphics_Dwm`, 6 cards: `Media Source` with file size summary, `Color & Appearance`, `ASCII Character Set` with `Standard`/`Dense`/`Blocks`/`Custom` presets and dark `EDIT` control, `Adjustments` draggable sliders, `Display & Layout`, `Preferences & Settings` toggle switch, green `Apply Settings` / `Reset Defaults` / `Quit` action bar) and added unit tests for ramp presets, slider mappings, and byte formatting.
- **2026-12-11**: Recorded the Inno Setup + private `ffmpeg.exe` single-installer release plan in `docs/PROJECT_CONTEXT.md` for future GitHub release workflow automation.
- **2026-12-11**: Added per-user `Start with Windows` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` `AsciiWallpaper` -> `"<exe>" --minimized`) via `Win32_System_Registry` (`is_startup_enabled`, `set_startup_enabled`, `format_startup_command` in `src/win32.rs`) and wired a second toggle into the `Preferences & Settings` card of `src/ui.rs` committed on **Apply Settings**; verified `cargo clippy`, tests, and release build.
- **2026-12-11**: Renamed application, Cargo package/binary (`chiselith.exe`), manifest identity, window/tray titles (`Chiselith Settings`, `Chiselith`), Win32 classes/mutex (`Local\ChiselithSingleInstance`), startup registry entry (`Chiselith`), and `%APPDATA%\chiselith\` directory (copied `%APPDATA%\ascii_wallpaper\config.json` to `%APPDATA%\chiselith\config.json` and cleaned up stale `ascii_wallpaper` artifacts).
- **2026-12-11**: Added Monitor & Explorer Resilience: hidden top-level `ResilienceWatcher` (`src/win32.rs`) listening for `WM_DISPLAYCHANGE` and `TaskbarCreated`, `DcompHostSet::is_parent_alive` / `monitors_match` guards, `EngineState::try_recover_hosts` (`src/main.rs`) with 300ms retry/debounce to rebuild D3D11+DirectComposition hosts, refresh tray icon, and redraw wallpaper, plus `SettingsWindow::set_monitor_count` (`src/ui.rs`).
- **2026-12-11**: Verified `.mp4` `ffprobe`/`ffmpeg` streaming pipeline (`media::tests::streams_mp4_frames_and_stops_cleanly -- --ignored`: 1280x720 -> 640x360 RGBA + clean `MediaPlayer::stop`) and fixed two video/UI bugs in `src/main.rs` (only advance `next_frame_at` when a decoded frame actually arrives, and remove duplicate `Monitors:` prefix from `apply_media_and_render` status text); verified `cargo clippy`, `11/11` unit tests, `1/1` ignored FFmpeg test, and release build.
- **2026-12-11**: Embedded custom multi-size transparent app icon (`assets/chiselith.ico` + `assets/tray_32.rgba`, `app.rc`, `rc.exe` linking in `build.rs`) for `chiselith.exe`, Settings window (`LoadIconW`), taskbar, and system tray (`build_tray_icon`), and added `Enter` (Apply Settings) / `Esc` (Close to tray) keyboard shortcuts across both `settings_wnd_proc` and `ramp_edit_wnd_proc` in `src/ui.rs`.
- **2026-12-11**: Added `.gitignore`, initialized Git (`main`), and pushed initial Chiselith source tree to `https://github.com/Light01ongithub/Chiselith.git`.
- **2026-12-11**: Implemented release distribution pipeline on branch `feat/release-installer`: added exe-adjacent `ffmpeg.exe`/`ffprobe.exe` lookup + clear `NotFound` error (`resolve_tool_with_dir`, `tool_missing_or_err` in `src/media.rs`), per-user Inno Setup script (`installer.iss` with full uninstall cleanup), and GitHub Actions CI/Release workflows (`.github/workflows/ci.yml`, `.github/workflows/release.yml`).
- **2026-12-11**: Switched `.github/workflows/release.yml` FFmpeg download from `gyan.dev` (returned HTTP 503 on runner) to GitHub-hosted `GyanD/codexffmpeg` release assets with `BtbN/FFmpeg-Builds` fallback.
- **2026-12-11**: Added `README.md` with project overview, generated logo (`docs/media/chiselith-icon.png`) and Consolas TrueColor/Monochrome ASCII showcase (`docs/media/ascii-samples.png`), installer/source setup, full operation/shortcut reference, and architecture layout.
- **2026-12-11**: Replaced synthetic README showcase with real tested desktop captures (`docs/media/sample-original.jpg`, `docs/media/sample-truecolor.jpg`, `docs/media/sample-monochrome.jpg`).
- **2026-12-11**: Implemented v0.2 features: lowered min `cell_size` from `4px` to `2px` (`config.rs`, `render.rs`, `ui.rs` with `3.5px` font floor), instant live desktop preview (on slider release + immediate control clicks, reverting on unapplied close while dropping cached preview buffer on close), video auto-pause resume timestamp (`probe_video_info` duration + `-ss` single-pass resume in `media.rs` & `main.rs`), and persistent `WallpaperHistory` (`%APPDATA%\chiselith\history.json`) with tabbed `Settings | History` UI featuring 1-click load and selective/bulk deletion.
- **2026-12-11**: Fixed header status dot/text overlap (`draw_header_status` in `src/ui.rs` now uses `DT_CALCRECT` exact GDI width measurement + `DT_END_ELLIPSIS`).
- **2026-12-11**: Bumped package version to `0.2.0` in `Cargo.toml` / `Cargo.lock` for GitHub release `v0.2.0`.
