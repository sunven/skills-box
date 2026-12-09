# Handoff: multi-language (zh-CN + en) for skills-box

**Repo:** `/Users/sunven/github/skills-box` — Tauri 2 + React 19 + Vite 8 desktop app.
**Branch:** `main`, clean working tree.
**Last commit:** `fc8b94a feat: add Chinese and English UI copy across the app` (123 files, +4071/−1475). **Not pushed.**

## Where things stand

The user asked (in Chinese) for multi-language support, with technical nouns allowed to stay
English. Work is **partially done and committed**; a large amount of copy is still untranslated.

Verified: frontend `598` tests pass, backend `cargo test --lib` `962` pass, `tsc --noEmit` clean.
**Not verified:** rendering and language switching in a real Tauri window. The user ran the app
once and reported the settings page and top bar were still Chinese; that batch was then migrated,
but **the user has not re-checked since.** Ask them to look before continuing.

## Read these first — do not re-derive them

| What | Where |
|---|---|
| Ownership decision: each side translates its own copy; ADR 0006 not reopened | `docs/adr/0045-ui-copy-translation-ownership.md` |
| Canonical terms + `_Avoid_` lists + per-term zh/en UI labels | `GLOSSARY.md` (95 terms, bilingual label blocks) |
| Backend catalogs (501 keys each) | `src-tauri/locales/{zh-CN,en}.json` |
| Backend locale global, `LocalePlugin`, `tr!`, `join_list`/`join_clauses`, parity tests | `src-tauri/src/i18n.rs` |
| Frontend catalogs (11 namespaces × 2) | `src/i18n/locales/{zh-CN,en}/*.ts` |
| Frontend init, `LeafKeys`/`Catalog` types, `formatNumber`/`formatDateTime` | `src/i18n/{index,catalog,format}.ts`, `src/i18n/i18next.d.ts` |

## What remains

**Frontend — the visible part, and it is the furthest behind. Prioritise this.**
~1700 Chinese lines across 73 files. Heaviest:

```
119 components/native-plugins-page.tsx   115 components/install-wizard.tsx
 80 components/mcp-page.tsx               79 components/detail-pane.tsx
 70 components/batch-dialog.tsx           61 components/update-dialog.tsx
 60 components/expert-pack-page.tsx       57 components/extra-agent-settings.tsx
 52 components/skill-auto-update-settings.tsx  48 components/app-data-settings.tsx
 47 components/skill-list-pane.tsx        43 components/skill-content-tab.tsx
 41 components/uninstall-dialog.tsx       37 components/mount-matrix.tsx
```

**Backend** — ~1232 Chinese lines across 110 files (task progress/completion messages, diff notes,
CLI preview `reason`, env warnings, native plugin / MCP `Result<_, String>` surfaces).
Of these, only 3 still have Chinese assertions as a safety net:
`independent_mcp/config.rs`, `marketplace/clawhub/detail.rs`, `agents/extras.rs`.

## Decisions already made (not all are in the ADR)

- **Language selection:** system language on first launch, manual override in Settings, persisted in
  `settings.json`. Resolution order: saved preference → `sys-locale` → `zh-CN`. Injected into the
  renderer via a Tauri `Plugin::initialization_script` so the first paint is correct.
- **No restart on switch.** Copy already produced keeps its language; only later copy follows.
- **Tests pin zh-CN** on both sides and never switch locale. `src/test/setup.ts` imports `../i18n`
  (components call `useTranslation` without going through `main.tsx`).
- **Frontend translation happens at render time**, never while building a view model — React Query
  would keep serving cached stale-language copy. View models carry keys; components translate.
- **Deliberately NOT translated:** skill / marketplace names and descriptions, CLI commands and
  previews, file paths, Git URLs, Agent names, `SKILL.md` content rendered by `react-markdown`.
- **Deliberately left alone:** `formatEpochDateTime` / `formatEpochMs` / `formatBytes` (deterministic,
  test-asserted, not locale-inconsistent); `toLocaleLowerCase()` used for search folding (identical
  for our two locales); `escapes.push(format!("{} · {raw}", display_name))` data lists in
  `scope_layout.rs` / `inventory/mod.rs`; `display_name: "Codex（旧目录）"` in `agents/extras.rs`
  (identity label, outside the Q3 boundary).
- **English uses glossary canonical terms** even where Chinese differs: 「挂载」→ Attach,
  「移除」→ Remove from Agents, 「清理记录」→ Clean stale records. Chinese copy is **not** changed by
  the migration; unification of competing Chinese labels is deferred.

## Traps this work has already hit — do not repeat them

1. **Placeholder syntax differs by side.** i18next uses `{{name}}`; rust-i18n uses `%{name}`.
   36 frontend catalog entries were written with `%{...}` and `tsc` did **not** catch it — only
   failing tests did. `grep -rn "%{" src/i18n/` must return 0.
2. **Script output is not trustworthy.** Batch scripts have repeatedly reported success while
   mis-inserting `use` lines, mangling `index.ts`, applying a needle to the wrong call site, or
   skipping indented matches. **After every batch: run a residual scan (Han characters AND
   full-width punctuation) plus the test suite.** Do not rely on the script's own report.
3. **Full-width punctuation without Han characters is still app copy** — `format!("{}：{error}", …)`,
   `format!("{}（{}）", …)`, `join("、")`, `join("；")`. A `[\u4e00-\u9fff]` scan misses these; there
   were 27 such lines in the backend. `i18n::join_list` / `join_clauses` exist because a separator
   passed as a `tr!` argument is not covered by the translated template.
4. **Substring collisions** in batch replacement: `"无法读取 {}："` also matched
   `"备份后无法读取 {}：{error}"`. Anchor needles with the opening quote.
5. **Literal replacement can clobber test assertions** (e.g. `assert!(…contains("更新"))` in
   `error/cli.rs`). Rewrite such functions by hand.
6. **Type-erasure breaks typed `t`.** `const x: Record<E, string> = {…}` widens values and
   i18next rejects them; use `as const satisfies Record<E, string>`.
7. **Two pre-existing flaky tests**, unrelated to i18n, fail under parallel load and pass in
   isolation: `app_update::tests::installed_restart_retry_does_not_download_or_install_again` and the
   `native_plugins::transport` login-shell probe tests. Not fixed; not caused by this work.

## Suggested next steps

1. Ask the user to relaunch the app in English and confirm the settings page, top bar, nav and scope
   switcher are fully translated. That batch (`settings-page`, `app-header`, `scope-switcher`,
   `App`, `app-titlebar`) is the only thing visually checked so far.
2. Then continue the **frontend** page batches, heaviest and most visible first
   (`detail-pane`, `install-wizard`, `batch-dialog`, `update-dialog`, `skill-list-pane`).
3. Backend remainder after that.

The backend batch recipe that worked: read all Chinese lines for a file → design semantic key names
per call site → append to both catalogs → rewrite call sites → `cargo test` + residual scan.

## Suggested skills

- **`run`** — to launch the app and actually verify rendering / language switching, which is the
  biggest open risk. Nothing has been verified in a real window.
- **`domain-modeling`** — when new terms surface that need `GLOSSARY.md` entries, or when a Chinese
  label conflict needs recording. The glossary is the termbase for English copy.
- **`grilling`** — if the user reopens scope questions (e.g. whether to unify the competing Chinese
  labels, or whether to translate the custom formatters).
- **`code-review`** — before the next large commit; this one spans 123 files.

## Environment notes

- `pnpm` 11.10, Node 26, Rust edition 2024, Tauri 2.12.5.
- New deps: `i18next` 27.2.11, `react-i18next` 18.0.3, `rust-i18n` 4.2.4, `sys-locale` 0.3.2.
- Frontend tests need `TZ=Asia/Shanghai` (already in the `test` script).
- `updater.key` / `updater.key.pub` / `updater.password` exist in the repo root and are
  `.gitignore`d — never stage them.
