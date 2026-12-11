# Workspace Agent Instructions

This repository is **Chiselith**, a **lightweight native Rust Windows desktop ASCII live wallpaper engine** (media-to-ASCII converter & player rendering behind desktop icons).

## Mandatory Context & Knowledge Graph Protocol

To avoid wasting tokens traversing the codebase, **every agent and model MUST follow this workflow**:

1. **Before reading or searching source files**:
   - Read [`docs/PROJECT_CONTEXT.md`](docs/PROJECT_CONTEXT.md) for project goals, settled design decisions, tech stack, environment state, and current status.
   - Read [`docs/KNOWLEDGE_GRAPH.md`](docs/KNOWLEDGE_GRAPH.md) to locate exact files, modules, symbols, dataflows, and dependencies before opening code files.
   - Check [`docs/SKILLS.md`](docs/SKILLS.md) to see which project and global skills apply to your task.
   - Only read the specific target files/line ranges relevant to your task.

2. **On EVERY modification** (code edits, new/deleted/renamed files, architecture or config changes, dependency changes, skill changes, or resolved design decisions):
   - Update [`docs/KNOWLEDGE_GRAPH.md`](docs/KNOWLEDGE_GRAPH.md): keep file paths, `[EXISTS]`/`[PLANNED]` status, modules, key symbols, and dependency/dataflow edges strictly synchronized with disk reality.
   - Update [`docs/PROJECT_CONTEXT.md`](docs/PROJECT_CONTEXT.md): update current status, any changed decisions/architecture, and append a concise entry to the Modification Log.
   - Update [`docs/SKILLS.md`](docs/SKILLS.md) whenever skills are added, removed, or changed.
   - Never leave a task finished with stale context, skill, or graph entries.

3. **Truthfulness**:
   - Never mark a `[PLANNED]` file or symbol as `[EXISTS]` until it actually exists on disk.
   - Keep entries concise and high-signal so both files remain fast and cheap to load into context.

## Ponytail Mode (Active: Full)

Follow the installed `ponytail` skill (`~/.gemini/config/skills/ponytail/SKILL.md`):

- **Smallest complete change**: Solve the whole problem with the least new code. Skip unrequested features, abstractions, wrappers, configs, and "for later" boilerplate.
- **Reuse first**: Prefer existing project helpers/patterns, then stdlib/platform features, then already-installed dependencies before adding new crates.
- **Scope discipline**: Finish every caller, test, fixture, and doc/graph edge the change touches without expanding scope.
- **Quality & checks**: Keep error handling, trust-boundary validation, and hardware/OS calibration intact. New non-trivial logic leaves one small test or assert-based self-check. Known-limit shortcuts use `shortcut: <limit>, <when to upgrade>`.
- **Comments**: Comment only the non-obvious *why* in one line.
- **Reporting**: End coding/change replies with 1–2 lines noting anything skipped or unchecked and any risk the user should know.

