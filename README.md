<div align="center">
  <img src="docs/media/chiselith-icon.png" alt="Chiselith Icon" width="128" height="128" />
  <h1>Chiselith</h1>
  <p><strong>Ultra-lightweight native Rust Windows desktop live ASCII wallpaper engine</strong></p>
  <p>
    Convert images (<code>JPG</code>, <code>PNG</code>) and videos (<code>MP4</code>, <code>MKV</code>, <code>WEBM</code>, <code>MOV</code>, <code>AVI</code>, <code>GIF</code>) into real-time ASCII art rendered behind your Windows desktop icons at <strong>~5–6 MB</strong> RAM (static) / <strong>~11–22 MB</strong> combined Private Working Set (live video).
  </p>
  <p>
    <a href="https://github.com/Light01ongithub/Chiselith/releases/latest"><strong>Download Latest Installer (.exe)</strong></a> ·
    <a href="#how-to-operate"><strong>How to Operate</strong></a> ·
    <a href="#build-from-source"><strong>Build from Source</strong></a>
  </p>
</div>

---

## Real Output Samples

| Original Image | True Color ASCII (`2 px`) | Monochrome ASCII (`2 px`) |
| :---: | :---: | :---: |
| <img src="docs/media/sample-original.jpg" alt="Original Wallpaper Input" width="100%" /> | <img src="docs/media/sample-truecolor.jpg" alt="Chiselith True Color Desktop Output" width="100%" /> | <img src="docs/media/sample-monochrome.jpg" alt="Chiselith Monochrome Desktop Output" width="100%" /> |

- **True Color**: Preserves per-cell RGB colors from your image or video while mapping luminance to crisp Consolas glyphs on the GPU.
- **Monochrome**: Renders high-contrast two-tone palettes using your chosen **Glyph Color** and **Background** (classic white/gray, phosphor green `#2DFF72`, amber, or any custom hex color).

---

## Why Chiselith?

Most desktop wallpaper engines embed heavy Chromium/Electron or shader-compiler runtimes that consume hundreds of megabytes of RAM. **Chiselith** runs directly on native Win32 + D3D11 + DirectComposition:

| Feature | How Chiselith Does It |
|---|---|
| **GPU ASCII Shader & Low RAM** | Precompiled D3D11 HLSL pixel shader (`ascii_vs.dxbc` / `ascii_ps.dxbc`) + `fontdue` Consolas glyph atlas + one-time `640px` H.264 video proxy cache + `EmptyWorkingSet` trimming (`~5–6 MB` static / `~11–22 MB` combined Private Working Set and `~0.5–1.5%` CPU even on 4K AV1 video). |
| **Zero Dialog Bloat** | Windows file picker (`GetOpenFileNameW`) runs in a short-lived `--pick-file` subprocess so shell/cloud DLLs never stay loaded in background memory. |
| **Native Desktop Layering** | Parents cleanly behind `SHELLDLL_DefView` (`WorkerW` on Windows 10, `Progman` DirectComposition on Windows 11 `24H2`/`26H2+`). |
| **Smart Auto-Pause & Resume** | Pauses rendering and stops `ffmpeg.exe` when a fullscreen game/app is focused or Windows is locked—then seamlessly resumes video playback from where it paused. |
| **Resilient & Accessible** | Auto-rebuilds on display/scaling changes (`WM_DISPLAYCHANGE`) and Explorer restarts (`TaskbarCreated`), adapts to compact screens with scrolling, supports full keyboard navigation (`Tab`/arrows/`Enter`/`Esc`), and exposes Windows UI Automation (UIA) controls. |

---

## Installation

### Option 1: One-Click Windows Installer (Recommended)
1. Download **`Chiselith-Setup-v0.2.4.exe`** from the [Releases](https://github.com/Light01ongithub/Chiselith/releases/latest) page.
2. Run the installer *(if Windows SmartScreen appears for an unsigned binary, click **More info → Run anyway**)*.
3. Chiselith installs per-user into `%LOCALAPPDATA%\Programs\Chiselith\` (no admin UAC prompt required) with a private copy of `ffmpeg.exe` & `ffprobe.exe` — your system `PATH` is untouched.
4. Optionally check **Start Chiselith when Windows starts** during setup.

**Clean Uninstall**: Removing **Chiselith** from **Windows Settings → Apps → Installed apps** removes the program folder, bundled FFmpeg, Start Menu shortcut, Startup registry entry, and `%APPDATA%\chiselith\`.

### Option 2: Build from Source
Requires Windows 10/11 (`x64`), [Rust](https://rustup.rs/), Visual Studio Build Tools (MSVC + Windows SDK `rc.exe`), and `ffmpeg.exe`/`ffprobe.exe` on `PATH` (for video files):

```powershell
cargo build --release
.\target\release\chiselith.exe
```

---

## How to Operate

### Launching & System Tray
- **Normal Launch**: Opens **Chiselith Settings** and immediately applies your saved wallpaper behind desktop icons.
- **Silent Tray Launch**: Run `chiselith.exe --minimized` (used automatically by **Start with Windows**).
- **System Tray Icon**:
  - **Left-click** the Chiselith tray icon (or right-click → **Open Settings**) to restore the Settings window.
  - **Right-click → Quit** exits Chiselith cleanly and removes the background overlay.

### Settings Tab
1. **Media Source**
   - Click **Choose Media (JPG, PNG, MP4)** to select any image or video (`JPG`, `PNG`, `MP4`, `MKV`, `WEBM`, `MOV`, `AVI`, `GIF`).
   - Inline status displays filename/size—or amber media/FFmpeg guidance if a file fails to open.
   - Heavy/high-res videos (`>640px` or non-H.264 up to 5 min) show the first frame right away with `Optimizing...` while creating a lightweight `640px` H.264 copy once in `%APPDATA%\chiselith\cache\` (every future loop, boot, History switch, and resume starts instantly at `~11–22 MB` total RAM).
   - Click **Clear** to revert to the dark background canvas.
2. **Color & Appearance**
   - **Color Mode**: Toggle between **True Color** and **Monochrome**.
   - **Glyph Color** / **Background**: Click either color swatch or hex badge (`ChooseColorW`). Picking a **Glyph Color** while in True Color automatically switches to **Monochrome** so your change appears right away.
3. **ASCII Character Set**
   - **Ramp Type**: Pick **Standard**, **Dense**, **Blocks**, or **Custom** (`dark → bright`) and customize characters in **Character Ramp** (`Ctrl+A` selects all).
4. **Adjustments**
   - **Cell Size (`2–48 px`)**: Controls ASCII detail from ultra-fine **`2 px (fine)`** grids up to large chunky glyphs.
   - **Brightness (`-0.50` to `+0.50`)**: Shifts luminance before glyph mapping.
   - **Contrast (`0.20x` to `3.00x`)**: Boosts or softens tonal separation.
   - **Video FPS (`5–60 fps`)**: Caps playback frame rate for videos (automatically clamped to native video FPS and dimmed for static images).
   - *Live Preview*: Adjustments preview immediately onto your desktop (on slider release or control click) without overwriting saved config until you click **Apply Settings**. Closing without applying reverts cleanly.
5. **Display & Layout**
   - **Fit Mode**: **Cover**, **Contain**, or **Stretch**.
   - **Rotation**: Rotate vertical photos/videos (`0°`, `90°`, `180°`, `270°`).
6. **Preferences & Settings**
   - **Auto-pause on fullscreen app or lock**: Stops `ffmpeg.exe` while gaming/watching fullscreen content or locked, and resumes from the saved video timestamp afterward.
   - **Start with Windows (minimized in tray)**: Updates `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Chiselith`.

### History Tab (`Settings | History`)
- Automatically saves applied wallpapers (along with their color mode, cell size, rotation, and parameters) in `%APPDATA%\chiselith\history.json`.
- Click any saved entry to load and preview it immediately, or manage entries with:
  - Per-row checkboxes + **Select All** / **Unselect** + **Delete**
  - Single-row **`×`** delete buttons
  - **Clear** with a 4-second **Confirm?** safety prompt (automatically detects deleted source files as `(missing)` without overwriting your active wallpaper)
  - Scroll wheel and draggable scrollbar support
- *Note*: Deleting entries clears them from Chiselith history and removes any matching pre-scaled video cache inside `%APPDATA%\chiselith\cache\`—your original media files on disk are never touched.

### Action Buttons & Keyboard Shortcuts
| Action / Key | Effect |
|---|---|
| **Apply Settings** (or **`Enter`**) | Saves config to `%APPDATA%\chiselith\config.json`, updates History & Startup registration, and applies to all monitors. |
| **Reset Style** | Restores visual settings to defaults while preserving your active media file. |
| **Quit Engine** | Terminates Chiselith completely, stops any active `ffmpeg.exe` stream, and removes the desktop overlay. |
| **Window `X`** (or **`Esc`**) | Hides the Settings window to the tray while keeping your wallpaper running (reverts unapplied preview edits). |
| **`Tab` / `Shift+Tab`**, **Arrows**, **`Space`** | Full keyboard navigation with visible focus rings across tabs, segments, sliders, toggles, buttons, and History rows. |

---

## Configuration & Logs

- **Settings, History & Proxy Cache**: `%APPDATA%\chiselith\config.json`, `%APPDATA%\chiselith\history.json`, and `%APPDATA%\chiselith\cache\`
- **Diagnostics**: `%APPDATA%\chiselith\runtime.log` and `%APPDATA%\chiselith\error.log`

---

## Architecture Overview

```text
assets/
├── ascii_vs.dxbc / ascii_ps.dxbc  # Precompiled HLSL D3D11 shaders
└── chiselith.ico / tray_32.rgba   # Multi-size application & tray icons
src/
├── main.rs    # Win32 WaitMessage + adaptive SetTimer loop, tray/UI dispatch, auto-pause resume, recovery
├── win32.rs   # Progman/WorkerW host discovery, D3D11 + DirectComposition shader hosts, WorkingSet trim, ResilienceWatcher, Startup registry
├── ascii.hlsl # Full-screen GPU ASCII glyph-sampling shader (Cover/Contain/Stretch, Rotation, TrueColor/Mono)
├── media.rs   # Native JPG/PNG loader + exe-adjacent/PATH ffprobe/ffmpeg pipeline + one-time 640px proxy cache (`-threads 1`, `-ss` resume)
├── render.rs  # Fontdue glyph-atlas strip packing (2-48px) & constant-buffer dispatch into DcompHostSet
├── ui.rs      # Custom dark Win32 Settings | History UI, keyboard nav, lazy Windows UIA provider, adaptive scroll, --pick-file
└── config.rs  # JSON settings & history persistence + clamping
```

## License

Chiselith is distributed under the [MIT License](LICENSE). Third-party components retain their own licenses.
