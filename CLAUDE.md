# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Overview

Skills Box is a cross-platform (macOS and Windows) Tauri v2 desktop application (React 19 + TypeScript + Tailwind v4 frontend, Rust 2024 backend) for managing Agent Skills, independent MCP configurations, and native Plugins across global and registered project scopes for coding agents.

- **Platform abstractions**:
  - `src-tauri/src/fsutil.rs` abstracts OS-specific filesystem primitives: `canonicalize` (`dunce::canonicalize` on Windows to strip `\\?\`), `create_dir_link` (Unix symlink; Windows `symlink_dir` with `/`→`\` normalization and automatic fallback to unprivileged NTFS junction on `ERROR_PRIVILEGE_NOT_HELD` 1314), `remove_symlink`, `open_no_follow_read`/`append`, `file_id` (`(dev, ino)` on Unix, `GetFileInformationByHandle` on Windows), and `rename_directory_new` (`renamex_np`/`renameat2`/`MoveFileExW`).
  - `src-tauri/src/paths.rs` resolves `~/Library/Application Support/com.sunven.skills-box` on macOS and `%APPDATA%\com.sunven.skills-box` on Windows.
  - `src-tauri/src/process/tokio_executor.rs` uses Unix process groups on macOS/Linux and Win32 Job Objects (`win_job.rs`, `CREATE_NO_WINDOW`) on Windows.
  - `tauri-plugin-updater` is enabled on both macOS and Windows; `.github/workflows/release.yml` builds `aarch64-apple-darwin` (`dmg,app`) and `x86_64-pc-windows-msvc` (`nsis`) and assembles a multi-platform `latest.json` via `scripts/updater-manifest.mjs --build`.
- **Domain vocabulary & decisions**: Before changing domain behavior, read `GLOSSARY.md` (use canonical terms and avoid listed synonyms) and relevant ADRs in `docs/adr/`. If a change contradicts an existing ADR, surface the conflict explicitly rather than silently overriding it. Local specs and issue tickets live under `.scratch/` (see `AGENTS.md` and `docs/agents/`).

## Common Commands

### Setup & Development

```bash
pnpm install
pnpm tauri dev          # Vite on fixed port 1420 + Tauri desktop shell
pnpm dev                # Frontend dev server only; fake-backend preview at /preview.html
pnpm build              # TypeScript strict check (`tsc`) + Vite production bundle (no separate linter)
```

Debug-only environment overrides (ignored in release builds):
- `SKILLS_BOX_ROOT` — redirects the app-data root (never `HOME`) for local sandboxes.
- `SKILLS_BOX_NODE` — overrides the `node` binary path used by `EnvResolver`.

### Tests

Frontend (Vitest + React Testing Library + `@tauri-apps/api/mocks`; runs with `TZ=Asia/Shanghai` and pins locale to `zh-CN`):

```bash
pnpm test                                       # Full frontend suite
pnpm test:watch                                 # Watch mode
pnpm vitest run src/App.scope.test.tsx          # Single test file
pnpm vitest run -t "test name pattern"          # Filter by test name
pnpm test:release                               # Release script unit tests (node --test scripts/*.node-test.mjs)
```

Backend (run from `src-tauri/`; backend tests also pin `zh-CN`):

```bash
cd src-tauri && cargo test                      # Full Rust suite (CI uses `cargo test --locked`)
cd src-tauri && cargo test <name_substring>     # Single unit or integration test by name
cd src-tauri && cargo test --test <file_stem>   # Specific integration test target (e.g. security_audit, independent_mcp)
cd src-tauri && cargo test --test generic_git_sources -- --ignored --nocapture  # Networked real-CLI test
```

### Signed Builds & Releases

See `docs/releasing.md` for full signing-key rules:

```bash
pnpm updater:keygen                                         # Create/configure external updater key pair
pnpm build:signed --bundles app                             # Local signed macOS build
pnpm build:signed --target aarch64-apple-darwin --bundles app,dmg
pnpm release [X.Y.Z]                                        # Bump versions, update CHANGELOG.md, tag vX.Y.Z, prompt to push
```

## Architecture

### Backend (`src-tauri/src/`)

`AppState` (`src-tauri/src/lib.rs`) wires all services and registers every Tauri command in `invoke_handler`.

- **Native reads, CLI mutations (ADR-0001, ADR-0004, ADR-0022)**:
  - `ReadModel` (`read_model.rs`) reads lock v3 files (`~/.agents/.skill-lock.json` and project-local locks) and the filesystem directly so inventory, detail, and content browsing work without Node. It caches directory/lock catalog topology (invalidated by filesystem fingerprint) while reading `SKILL.md` and local-modification baselines fresh per request. Update status is intentionally absent from Rust read models and overlaid on the frontend.
  - Managed and copy-only Skill installs, updates, and uninstalls invoke `npx -y skills@latest` through `TokioExecutor` (`process/tokio_executor.rs`) — no shell, `env_clear()` + minimal allowlist, `stdin(null)`, and a dedicated process group so cancel/timeout terminates the entire `npx → npm → git` tree. Unmanaged uninstall, attach/detach, extra-agent management, and ClawHub zip installs execute natively in Rust.
  - `ObservedExecutor` (`cli/commands.rs`) wraps `ProcessExecutor` to record and emit (`cli-command` event) actual subprocess invocations for UI display.
- **Single-writer serialization & mutation protocol (ADR-0003, ADR-0016, ADR-0021)**:
  - `TaskManager` (`tasks/manager.rs`) holds the single-writer permit, task registry, interrupted-mutation marker (`runtime/interrupted-mutation.json`), and graceful shutdown/exit veto (`CloseRequested` / `ExitRequested` in `lib.rs`). A single-instance plugin prevents concurrent app processes from racing on lock writes.
  - CLI-backed mutations run through `MutationSession` + `MutationAction` (`tasks/session.rs`), enforcing: runtime resolution → preflight backup snapshot → cancellation seal → CLI execution → `ExecError` mapping → post-mutation filesystem verification (CLI exit code alone is never trusted) → baseline & diagnostic log updates.
- **Scopes & Subsystems**:
  - **Scopes (`scope.rs`, `projects.rs`, `scope_layout.rs`)**: Global scope (`~/.agents/skills`) plus registered Projects (`projects.json`), sharing one project context across Skills, Independent MCP, and Native Plugins.
  - **Skill acquisition & updates**: Public HTTPS Git sources + GitHub shorthand, upstream Source discovery (`discovery/`), update checks (`update/`, `skill_auto_update.rs`), Marketplaces (`marketplace/` for SkillHub, skills.sh, and ClawHub), and Expert packs (`expert_packs/`).
  - **Native Plugins (`native_plugins/`, ADR-0037–0040)** and **Independent MCP (`independent_mcp/`, ADR-0042)**: Treat Codex and Claude Code's native configuration files/CLIs as the sole source of truth rather than duplicating state in Skills Box's skill lock. Both follow a `read → prepare (preview) → execute` command flow and serialize writes with `TaskManager`.
  - **App Updates (`app_update/`) & App Data (`app_data/`)**: macOS-only signed updater that holds the write/exit gate across restart; app data (settings, backups, rotating diagnostic logs, caches, baselines) lives under `AppPaths` (`paths.rs`).

### Frontend (`src/`)

- **Explicit IPC contract & shared fake backend (ADR-0010)**:
  - `src/lib/api.ts` exports `API_COMMANDS` and typed wrappers for all Tauri `invoke` / `Channel` calls.
  - `src/test/fake-backend.ts` implements a typed `FakeHandlers` map keyed by every `ApiCommand`, powering both all Vitest `App.*.test.tsx` suites and the standalone `preview.html` harness. **Whenever you add or rename a Tauri command**, you must update `src-tauri/src/lib.rs`, `API_COMMANDS` in `src/lib/api.ts`, and `src/test/fake-backend.ts` (otherwise TypeScript and `src/test/fake-backend.test.ts` fail).
- **Pure workspace projections (ADR-0007)**:
  - Derived UI state (update overlays, filtering, counts, anomalies, dialog eligibility, detail merging) lives in pure selectors — `buildWorkspaceView` (`src/lib/workspace-view.ts`), `selectUpdateDialog` (`src/lib/update-view.ts`), and `selectDetailView` (`src/lib/detail-view.ts`) — called from a single `useMemo` in `src/App.tsx`. React Query (`@tanstack/react-query`) owns server state caching.
- **Unified mutation surface (ADR-0008)**:
  - `useMutation` (`src/lib/mutation.ts`) normalizes both streaming CLI tasks (`taskEventDriver`) and one-shot native commands (`promiseDriver`) into one `MutationState`, driving shared UI in `src/components/mutation/` and centralized cache invalidation/update-report patching in `src/lib/mutation-refresh.ts`.

### Error Taxonomy & i18n (ADR-0006, ADR-0045)

- **Errors**: Rust uses a typed `ErrorCode` enum (`src-tauri/src/error/code.rs`) with a private `AppError::new`; always construct backend errors through semantic constructors in `src-tauri/src/error/constructors.rs` (which own message, hint, and `retryable`). Frontend code branches on `ErrorCode` (e.g. `isLockError`), not translated messages.
- **i18n**: Copy is translated where authored (`zh-CN` and `en` authored natively, not machine-translated from each other):
  - Frontend uses `react-i18next` with typed TypeScript catalogs under `src/i18n/locales/{zh-CN,en}/`. Translate at **render time** — view models and cached projections must carry translation keys, not translated strings, so live locale switching does not display stale cached text.
  - Backend uses `rust-i18n` (`src-tauri/locales/{zh-CN,en}.json`) reading the process-global locale in `src-tauri/src/i18n.rs` (initialized from `settings.json` and injected into the WebView via `window.__SKILLS_BOX_LOCALE__`).

### Security Boundaries (`docs/security.md`)

- `src-tauri/capabilities/default.json` grants the renderer only `core:default`, `core:window:allow-start-dragging`, and `dialog:allow-open`. Never add `fs`, `shell`, or `opener` permissions to frontend capabilities.
- All filesystem access, skill content reads (capped and symlink-containment checked), folder reveals, and external `https://` URL opens are validated and executed in Rust (`security.rs`).
- Saved GitHub tokens (`settings.json`, Unix `0600`) are used only by Rust's `GitHubApiClient` and are never returned to the renderer or forwarded to CLI/Git subprocesses.
