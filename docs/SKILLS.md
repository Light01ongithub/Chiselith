# Active Skills Registry

> **Maintenance rule**: Update this file (alongside [`docs/KNOWLEDGE_GRAPH.md`](KNOWLEDGE_GRAPH.md) and [`docs/PROJECT_CONTEXT.md`](PROJECT_CONTEXT.md)) whenever any skill is added, removed, or enabled/disabled for this project.

## 1. Workspace Skills (`.agents/skills/`)

| Skill | Path | Source | When to Use in This Project |
| :--- | :--- | :--- | :--- |
| `rust-pro` | [`.agents/skills/rust-pro/SKILL.md`](../.agents/skills/rust-pro/SKILL.md) | `sickn33/agentic-awesome-skills` | Writing/optimizing Rust code, Win32 FFI safety invariants, error handling, and unit tests. |
| `rust-binary-record-byte-order` | [`.agents/skills/rust-binary-record-byte-order/SKILL.md`](../.agents/skills/rust-binary-record-byte-order/SKILL.md) | `sickn33/agentic-awesome-skills` | Verifying `bytemuck` struct alignment/padding for `wgpu` WGSL uniforms and raw `ffmpeg.exe` RGBA frame buffers. |
| `windows-agent-shell` | [`.agents/skills/windows-agent-shell/SKILL.md`](../.agents/skills/windows-agent-shell/SKILL.md) | `sickn33/agentic-awesome-skills` | Running PowerShell 5.1 / Git Bash commands safely on Windows (quoting, UTF-8, CRLF checks via `scripts/check_text.py`). |
| `grill-me` | [`.agents/skills/grill-me/SKILL.md`](../.agents/skills/grill-me/SKILL.md) | `mattpocock/skills` | User-invoked (`/grill-me`) structured design interview; delegates to `grilling`. |
| `grilling` | [`.agents/skills/grilling/SKILL.md`](../.agents/skills/grilling/SKILL.md) | `mattpocock/skills` | Decision-tree interviewing before major architecture or feature changes. |

## 2. Global Skills Used by This Project (`~/.gemini/config/skills/`)

| Skill | Path | Source | When to Use in This Project |
| :--- | :--- | :--- | :--- |
| `ponytail` | `~/.gemini/config/skills/ponytail/SKILL.md` | `DietrichGebert/ponytail` | **Always active (`full` mode)** via [`AGENTS.md`](../AGENTS.md): smallest complete change, zero bloat, reuse first. |
| `ponytail-review` | `~/.gemini/config/skills/ponytail-review/SKILL.md` | `DietrichGebert/ponytail` | Code review of diffs and connected code (`/ponytail-review`). |
| `ponytail-audit` | `~/.gemini/config/skills/ponytail-audit/SKILL.md` | `DietrichGebert/ponytail` | Whole-repo quality, bug, and bloat audit (`/ponytail-audit`). |
| `ponytail-debt` | `~/.gemini/config/skills/ponytail-debt/SKILL.md` | `DietrichGebert/ponytail` | List all `shortcut:` debt comments (`/ponytail-debt`). |
| `ponytail-gain` | `~/.gemini/config/skills/ponytail-gain/SKILL.md` | `DietrichGebert/ponytail` | Display Ponytail benchmark savings (`/ponytail-gain`). |
| `ponytail-help` | `~/.gemini/config/skills/ponytail-help/SKILL.md` | `DietrichGebert/ponytail` | Quick reference for Ponytail levels and commands (`/ponytail-help`). |
| `impeccable` | `~/.gemini/config/skills/impeccable/SKILL.md` | `pbakaus/impeccable` | Frontend/UI design, critique, audit, polish, layout, typography, color, and motion (`v4.13.8`). |
