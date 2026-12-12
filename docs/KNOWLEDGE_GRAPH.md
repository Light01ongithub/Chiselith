# Knowledge Graph

> **Maintenance rule**: Keep `[EXISTS]` vs `[PLANNED]` accurate on every modification. Agents should read this file before opening or searching source files.

## 1. Existing Workspace Nodes `[EXISTS]`

| Node ID | Path | Kind | Purpose | Key Symbols / Contents | Outgoing Edges |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `agents_rule` | `AGENTS.md` | Rule | Always-on instructions: KG/context/skills protocol + Ponytail (`full`) | Context/KG/skills rules, Ponytail coding discipline | `references -> project_context`, `references -> knowledge_graph`, `references -> skills_doc`, `references -> skill_ponytail` |
| `project_context` | `docs/PROJECT_CONTEXT.md` | Doc | Living project spec, stack, env status, mod log | v1 decisions, planned stack, env status | `summarizes -> project_root` |
| `readme_doc` | `README.md`, `docs/media/chiselith-icon.png`, `docs/media/sample-original.jpg`, `docs/media/sample-truecolor.jpg`, `docs/media/sample-monochrome.jpg` | Doc | Project README, logo, & real desktop TrueColor/Monochrome ASCII samples, installation & usage guide | Overview, installer/build instructions, UI & tray controls, architecture | `documents -> project_root` |
| `knowledge_graph` | `docs/KNOWLEDGE_GRAPH.md` | Doc | Structural map of files, modules, symbols, edges | Node & edge tables | `maps -> project_root` |
| `skills_doc` | `docs/SKILLS.md` | Doc | Registry of project & global skills and when to use each | Workspace & global skill tables | `indexes -> .agents/skills/*`, `indexes -> skill_ponytail` |
| `skill_grill_me` | `.agents/skills/grill-me/SKILL.md` | Skill | `/grill-me` skill entrypoint | Delegates to `grilling` | `calls -> skill_grilling` |
| `skill_grilling` | `.agents/skills/grilling/SKILL.md` | Skill | Design-tree interview protocol | Round-based grilling rules | — |
| `skills_lock` | `skills-lock.json` | Config | Installed workspace skills manifest | `grill-me`, `grilling`, `rust-binary-record-byte-order`, `rust-pro`, `windows-agent-shell` | `tracks -> .agents/skills/*` |
| `skill_ponytail` | `~/.gemini/config/skills/ponytail/SKILL.md` | Global Skill | Ponytail (`lite`/`full`/`ultra`) minimal-diff coding mode (+ `audit`, `debt`, `gain`, `help`, `review`) | `DietrichGebert/ponytail` 6-skill pack | — |
| `skill_rust_pro` | `.agents/skills/rust-pro/SKILL.md` | Skill | Rust 1.75+ idioms, safety/FFI invariants, testing & perf guidelines | `rust-pro` (`sickn33/agentic-awesome-skills`) | — |
| `skill_rust_bytes` | `.agents/skills/rust-binary-record-byte-order/SKILL.md` | Skill | `bytemuck` alignment, fixed-width binary layout & byte-order checks | `rust-binary-record-byte-order` + `references/` | — |
| `skill_win_shell` | `.agents/skills/windows-agent-shell/SKILL.md` | Skill | Windows PowerShell 5.1 / Git Bash quoting, UTF-8, CRLF & CLI pitfalls | `windows-agent-shell` + `scripts/check_text.py`, `scripts/probe_argv.py` | — |

## 2. Rust Codebase Nodes `[EXISTS]`

| Node ID | Path | Responsibility | Key Symbols | Outgoing Edges |
| :--- | :--- | :--- | :--- | :--- |
| `cargo_manifest` | `Cargo.toml`, `Cargo.lock`, `.gitignore`, `build.rs`, `app.manifest`, `app.rc`, `assets/chiselith.ico`, `assets/tray_32.rgba`, `installer.iss`, `.github/workflows/ci.yml`, `.github/workflows/release.yml` | Crate manifest, Git ignore rules, Win32 manifest/icon resource compiler (`rc.exe`), Inno Setup installer, & GitHub CI/Release workflows | `chiselith` | `configures -> crate_root` |
| `crate_root` | `src/main.rs` | Win32 message loop (`WaitMessage` + `SetTimer`), `--pick-file` mode, single-instance check, live instant preview + revert-on-close, video auto-pause resume tracking, display/Explorer resilience recovery, history persistence, runtime logging, static-frame disposal | `EngineState`, `EngineState::init`, `EngineState::preview_config`, `EngineState::record_video_progress_and_stop`, `EngineState::try_recover_hosts`, `apply_media_and_render`, `app_data_dir`, `log_runtime`, `report_fatal`, `is_video_path`, `main` | `owns -> win32`, `owns -> media`, `owns -> render`, `owns -> ui`, `owns -> config` |
| `config` | `src/config.rs` | Load/save & clamp settings (`config.json`) + wallpaper history (`history.json`) in `%APPDATA%\chiselith\` | `AppConfig`, `WallpaperHistory`, `HistoryEntry`, `ColorMode`, `FitMode`, `Rotation` | `persists_to -> %APPDATA%` |
| `win32` | `src/win32.rs` | `Progman`/`WorkerW` discovery (Win10 + Win11 24H2/26H2+ behind `DefView`), D3D11 + DirectComposition (`IDCompositionTarget` + `CreateSwapChainForComposition`) hosts, `ResilienceWatcher` (`WM_DISPLAYCHANGE` + `TaskbarCreated`), `EmptyWorkingSet`, single-instance mutex, fullscreen/lock guard, `HKCU\...\Run` startup registration, `Ctrl+C` handler | `MonitorRect`, `DcompHostSet`, `MonitorSurfaceHost`, `ResilienceWatcher`, `ResilienceEvents`, `SingleInstanceGuard`, `acquire_single_instance`, `create_monitor_hosts`, `trim_working_set`, `should_auto_pause`, `format_startup_command`, `is_startup_enabled`, `set_startup_enabled`, `install_ctrl_c_handler`, `ctrl_c_requested`, `show_error_box` | `hosts -> render`, `pauses -> media` |
| `media` | `src/media.rs` | Static RGB24 decode (`image` crate) + exe-adjacent/`PATH` `ffprobe` (`width/height/fps/duration`) & single-thread `ffmpeg.exe` (`-threads 1`, longest edge `<= 640`, native-FPS cap, `-pix_fmt rgb24`, buffer recycling) with `-ss` resume seek | `FrameBuffer`, `MediaPlayer`, `MediaPlayer::open_at`, `MediaPlayer::recycle_frame`, `resolve_tool_with_dir`, `effective_video_fps`, `parse_ffprobe_info`, `parse_ffprobe_dimensions`, `compute_scaled_dimensions` | `spawns -> ffmpeg.exe`, `feeds -> render` |
| `render` | `src/render.rs` | CPU ASCII rasterizer (`fontdue` `GlyphCache`, `2–48px` cells) uploading BGRA pixels to `DcompHostSet` swapchains | `AsciiRenderer`, `GlyphCache`, `build_glyph_cache`, `render_ascii_buffer` | `renders_to -> win32` |
| `ui` | `src/ui.rs` | System tray icon/menu (`tray-icon`) & double-buffered custom-painted dark Win32 Settings/History UI (`Settings \| History` tabs, GDI brand badge, keyboard `Tab`/arrow navigation + focus rings, lazy Windows UIA screen-reader provider, inline preview error pill, work-area clamped + adaptive short-screen scroll, instant preview, History timed confirm-clear & interactive scrollbar, `--pick-file` child `GetOpenFileNameW`) | `TrayController`, `TrayAction`, `SettingsWindow`, `SettingsWindow::set_monitor_count`, `SettingsWindow::set_media_error`, `SettingsWindow::set_history`, `UiEvent`, `drain_ui_events`, `run_file_picker_and_print`, `UiLayout`, `HitTarget`, `UiTab`, `RampPreset` | `mutates -> config`, `uses -> win32`, `uses -> is_video_path` |

## 3. Core Dataflow Graph `[EXISTS]`

```text
[ui (TrayController + Win32 Settings + --pick-file)] --(media path + settings)--> [config (%APPDATA%)]
         |                                                                                |
         v                                                                                v
[media (image / ffmpeg.exe 640px)] --(RGBA FrameBuffer)--> [render (CPU fontdue glyph cache -> BGRA)]
                                                                  |
[win32 (should_auto_pause)] --(pause/resume)----------------------+
                                                                  v
                                                    [win32 (D3D11 + DirectComposition Progman hosts)]
```
