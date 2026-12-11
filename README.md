<div align="center">
  <img src="docs/media/chiselith-icon.png" alt="Chiselith Icon" width="128" height="128" />
  <h1>Chiselith</h1>
  <p><strong>Ultra-lightweight native Rust Windows live ASCII wallpaper engine</strong></p>
  <p>
    Convert images (<code>JPG</code>, <code>PNG</code>) and videos (<code>MP4</code>, <code>MKV</code>, <code>WEBM</code>, <code>MOV</code>, <code>AVI</code>, <code>GIF</code>) into real-time ASCII art rendered behind your Windows desktop icons at ~2 MB private RAM.
  </p>
  <p>
    <a href="https://github.com/Light01ongithub/Chiselith/releases/latest"><strong>Download Latest Installer (.exe)</strong></a> ·
    <a href="#how-to-operate"><strong>How to Operate</strong></a> ·
    <a href="#build-from-source"><strong>Build from Source</strong></a>
  </p>
</div>

---

## Real Output Samples

| Original Image | True Color ASCII | Monochrome ASCII |
| :---: | :---: | :---: |
| <img src="docs/media/sample-original.jpg" alt="Original Wallpaper Input" width="100%" /> | <img src="docs/media/sample-truecolor.jpg" alt="Chiselith True Color Desktop Output" width="100%" /> | <img src="docs/media/sample-monochrome.jpg" alt="Chiselith Monochrome Desktop Output" width="100%" /> |

- **True Color**: Preserves per-cell RGB colors from your image or video while mapping luminance to ASCII density.
- **Monochrome**: Renders crisp single-tone palettes using your chosen **Glyph Color** and **Background** (including grayscale, phosphor green `#2DFF72`, or custom themes).

---

## Why Chiselith?

Most desktop wallpaper engines embed heavy Chromium/Electron or shader-compiler runtimes that idle at hundreds of megabytes of RAM. **Chiselith** is built directly on native Win32 + DirectComposition:

| Feature | How Chiselith Does It |
|---|---|
| **~2 MB Idle RAM** | CPU `fontdue` Consolas glyph cache + direct D3D11/DirectComposition `UpdateSubresource` (no `wgpu`, `egui`, or runtime shader compilers) + `EmptyWorkingSet` trimming. |
| **Zero Dialog Bloat** | Windows file picker (`GetOpenFileNameW`) runs in a short-lived `--pick-file` subprocess so shell/cloud DLLs never stay loaded in background RAM. |
| **Desktop Integration** | Parents cleanly behind `SHELLDLL_DefView` (`WorkerW` on Windows 10, `Progman` DirectComposition on Windows 11 24H2/26H2+). |
| **Smart Power Saving** | Automatically pauses rendering (and stops `ffmpeg.exe`) when a fullscreen game/app is focused or your workstation is locked. |
| **Resilient Hosting** | Automatically rebuilds surfaces on monitor plug/unplug or DPI/resolution changes (`WM_DISPLAYCHANGE`) and recovers behind Explorer if `explorer.exe` restarts (`TaskbarCreated`). |

---

## Installation

### Option 1: One-Click Windows Installer (Recommended)
1. Download **`Chiselith-Setup-v0.1.0.exe`** from the [Releases](https://github.com/Light01ongithub/Chiselith/releases/latest) page.
2. Run the installer *(if Windows SmartScreen appears for an unsigned binary, click **More info → Run anyway**)*.
3. Chiselith installs per-user into `%LOCALAPPDATA%\Programs\Chiselith\` (no admin UAC prompt required) with a private copy of `ffmpeg.exe` & `ffprobe.exe` — your system `PATH` is untouched.
4. Optionally check **Start Chiselith when Windows starts** during setup.

**Clean Uninstall**: Removing **Chiselith** from **Windows Settings → Apps → Installed apps** deletes the program folder, bundled FFmpeg, Start Menu shortcut, startup registry entry, and `%APPDATA%\chiselith\`.

### Option 2: Build from Source
Requires Windows 10/11 (x64), [Rust](https://rustup.rs/), Visual Studio Build Tools (MSVC + Windows SDK `rc.exe`), and `ffmpeg.exe`/`ffprobe.exe` on `PATH` (for video files):

```powershell
cargo build --release
.\target\release\chiselith.exe
```

---

## How to Operate

### Launching & System Tray
- **Normal Launch**: Opens **Chiselith Settings** and immediately applies your last saved wallpaper behind desktop icons.
- **Silent Tray Launch**: Run `chiselith.exe --minimized` (used automatically by **Start with Windows**).
- **System Tray Icon**:
  - **Left-click** the Chiselith tray icon (or right-click → **Open Settings**) to bring back the Settings window.
  - **Right-click → Quit** completely exits Chiselith.

### Settings Reference

1. **Media Source**
   - Click **Choose Media (JPG, PNG, MP4)** to select any supported image or video (`JPG`, `PNG`, `MP4`, `MKV`, `WEBM`, `MOV`, `AVI`, `GIF`).
   - Click **Clear** to revert to the dark background canvas.

2. **Color & Appearance**
   - **Color Mode**: Switch between **True Color** (original colors) and **Monochrome** (custom two-tone palette).
   - **Glyph Color** / **Background**: Click either swatch or hex badge to pick custom colors.

3. **ASCII Character Set**
   - **Ramp Type**: Choose a built-in density ramp (**Standard**, **Dense**, **Blocks**) or select **Custom** to type your own ordered dark-to-bright characters in **Character Ramp**.

4. **Adjustments**
   - **Cell Size** (`2–48 px`): Controls ASCII grid resolution (smaller = sharper detail down to `2px`, larger = classic chunky characters).
   - **Brightness** (`-0.50` to `+0.50`): Shifts luminance before character selection.
   - **Contrast** (`0.20x` to `3.00x`): Boosts or softens tonal separation.
   - **Video FPS** (`5–60 fps`): Caps playback frame rate for video wallpapers.
   - *Live Preview*: Changes preview onto your desktop right away (on slider release or button click) without overwriting saved settings until you click **Apply Settings**. Closing without applying reverts back to your saved wallpaper.

5. **Display & Layout**
   - **Fit Mode**: **Cover** (fill screen, crop overflow), **Contain** (letterbox entire frame), or **Stretch**.
   - **Rotation**: Rotate vertical phone images/videos (`0°`, `90°`, `180°`, `270°`) to fit landscape or portrait monitors.

6. **Preferences & Settings**
   - **Auto-pause on fullscreen app or lock**: Pauses video decoding (`ffmpeg.exe`) when playing fullscreen games, watching fullscreen media, or locking Windows—and resumes from where the video left off.
   - **Start with Windows (minimized in tray)**: Toggles `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Chiselith` so your wallpaper restores silently on sign-in.

7. **History Tab (`Settings | History`)**
   - Automatically records applied images and videos (along with their color/cell/rotation settings) in `%APPDATA%\chiselith\history.json`.
   - Click any saved item to switch back to it in one click, or use checkboxes + **Delete** / **`×`** / **Clear** to selectively remove sensitive entries anytime (only removes from Chiselith history—never deletes your source files).

### Action Buttons & Shortcuts
| Action | Effect |
|---|---|
| **Apply Settings** (or press **`Enter`**) | Saves settings to `%APPDATA%\chiselith\config.json`, updates startup setting, and applies changes to all monitors. |
| **Reset Defaults** | Restores visual settings to defaults while keeping your selected media file. |
| **Window `X`** (or press **`Esc`**) | Closes only the Settings window — the wallpaper and tray icon keep running in the background. |
| **Quit** | Terminates Chiselith completely, stops any active `ffmpeg.exe` stream, and removes the wallpaper overlay. |

---

## Configuration & Logs

- **Settings & History Files**: `%APPDATA%\chiselith\config.json` and `%APPDATA%\chiselith\history.json`
- **Diagnostics**: `%APPDATA%\chiselith\runtime.log` and `%APPDATA%\chiselith\error.log`

---

## Architecture Overview

```text
src/
├── main.rs    # Win32 WaitMessage + adaptive SetTimer loop, tray/UI event dispatch, recovery orchestration
├── win32.rs   # Progman/WorkerW discovery, D3D11 + DirectComposition hosts, ResilienceWatcher, Startup registry, auto-pause
├── media.rs   # Pure-Rust image decoder (JPG/PNG) & exe-adjacent/PATH ffprobe/ffmpeg RGBA pipe (max 640px wide)
├── render.rs  # CPU fontdue glyph coverage cache -> BGRA rasterizer (rotation, fit modes, TrueColor/Mono)
├── ui.rs      # Double-buffered GDI custom dark Settings UI, tray icon/menu, isolated --pick-file dialog
└── config.rs  # JSON persistence & parameter clamping
```
