# Handoff: multi-language (zh-CN + en) for skills-box

**Repo:** `/Users/sunven/github/skills-box` — Tauri 2 + React 19 + Vite 8 desktop app.
**Branch:** `main`, clean working tree.
**Last commit:** see `git log` — `fc8b94a` (first copy batch) plus a second frontend batch
(`native-plugins-page`, `install-wizard`, `mcp-page`, `detail-pane`, `batch-dialog`). Push status
per `git status`.

## Where things stand

The user asked (in Chinese) for multi-language support, with technical nouns allowed to stay
English. Two frontend batches are **done and committed**; a large amount of copy is still
untranslated (heaviest leftovers: `update-dialog`, `expert-pack-page`, `extra-agent-settings`,
`skill-auto-update-settings`, `app-data-settings`, `skill-list-pane`, …).

Verified after each batch: frontend `598` tests pass, `tsc --noEmit` clean, residual scan
(Han + full-width punctuation) clean on every migrated file, `grep -rn "%{" src/i18n/` = 0.
**Not verified:** rendering and language switching in a real Tauri window. The user ran the app
once (first batch) and reported the settings page and top bar were still Chinese; that batch was
then migrated, but **no one has re-checked since.** Ask them to look before continuing.

## Read these first — do not re-derive them

| What | Where |
|---|---|
| Ownership decision: each side translates its own copy; ADR 0006 not reopened | `docs/adr/0045-ui-copy-translation-ownership.md` |
| Canonical terms + `_Avoid_` lists + per-term zh/en UI labels | `GLOSSARY.md` (95 terms, bilingual label blocks) |
| Backend catalogs (501 keys each) | `src-tauri/locales/{zh-CN,en}.json` |
| Backend locale global, `LocalePlugin`, `tr!`, `join_list`/`join_clauses`, parity tests | `src-tauri/src/i18n.rs` |
| Frontend catalogs (13 namespaces × 2; `install` + `detail` added in batch 2) | `src/i18n/locales/{zh-CN,en}/*.ts` |
| Frontend init, `LeafKeys`/`Catalog` types, `formatNumber`/`formatDateTime` | `src/i18n/{index,catalog,format}.ts`, `src/i18n/i18next.d.ts` |

## What remains

**Frontend — the visible part. Prioritise this.** ~1443 Chinese lines across 82 files (incl. test
helpers like `src/test/fake-backend.ts:77` and `src/preview/main.tsx:39`, which need decisions).
Done in batch 2: `native-plugins-page`, `install-wizard`, `mcp-page`, `detail-pane`, `batch-dialog`.
Heaviest remaining:

```
 61 components/update-dialog.tsx            60 components/expert-pack-page.tsx
 57 components/extra-agent-settings.tsx     52 components/skill-auto-update-settings.tsx
 48 components/app-data-settings.tsx        47 components/skill-list-pane.tsx
 43 components/skill-content-tab.tsx        41 components/uninstall-dialog.tsx
 37 components/mount-matrix.tsx             34 components/project-dialogs.tsx
 32 components/discovery-page.tsx           32 components/clawhub-page.tsx
 31 components/marketplace-page.tsx         31 components/expert-pack-install-dialog.tsx
 30 components/marketplace-content-browser/clawhub.tsx
 30 components/anomaly-panel.tsx            29 components/update-changes.tsx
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
  the migration; unification of competing Chinese labels is deferred. Example: `install` ns has
  `management.managed` zh「已安装」→ en "Managed" and `management.installed` zh「已安装」→
  en "Installed" (the recorded collision) — two keys, same zh value.
- **New namespaces (batch 2):** `install` (install wizard; other install dialogs may adopt it) and
  `detail` (detail pane chrome/meta). `mcp-page` copy went under `plugin.mcp.*` because the page
  already hooks `useTranslation("plugin")` for `pluginLayerKeys`. `detail-pane` hooks both
  `detail` and `update` (`tUpdate` for `UPDATE_STATE_KEYS` / `localModification.*`).
- **Shared label maps stay in `lib/` and return keys**, translated at render
  (`pluginActionLabels`, `BATCH_ACTION_LABELS`, new `actionKeys` in `mcp-page`).
  `batchTargetLabel(target, copyTag)` now takes the translated copy tag; `mutation.ts`
  (`normalizeTaskResult`) still passes the Chinese default — a known残留 for the mutation-surface
  batch (view models must carry keys, not translated strings).
- **i18next reserved option names:** never use `context` (or `count` for non-plural strings) as an
  interpolation parameter name — `{{context}}` was rejected by the typed `t` and would trigger
  context-variant lookup at runtime. Renamed to `{{source}}`.
- **Module-level helpers** (`message`, `errorMessage`, `managementKey`, `conflictKey`,
  `enabledStateKey`, `localModificationKey`) return raw text or key literals; components translate
  at render with `?? t("….generic")` fallbacks. Working/seed-issue state stores keys, not copy.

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
8. **JSX line-wrap joins lines with one space** — when a Chinese sentence spans two source lines
   (`…全部 Agent\n挂载，…`), the catalog string must contain the single joined space, not a newline.
   Conversely, prefixes rendered outside a ternary (`最近检测 ·{" "}{value}`) must stay a separate
   `…Prefix` key or the empty branch loses the prefix.

## Suggested next steps

1. Ask the user to relaunch the app in **both** languages and confirm rendering + language
   switching (settings page, top bar, nav, plugin page, install wizard, detail drawer). Nothing
   has been verified in a real window; this is the biggest open risk.
2. Then continue the **frontend** batches, heaviest first: `update-dialog` (+ `update-changes`),
   `expert-pack-page`, `extra-agent-settings`, `skill-auto-update-settings`, `app-data-settings`.
3. Decide what to do with `src/test/fake-backend.ts` and `src/preview/main.tsx` copy (test fixtures
   / preview harness — likely stay Chinese, but record the decision).
4. Backend remainder after that.

The backend batch recipe that worked: read all Chinese lines for a file → design semantic key names
per call site → append to both catalogs → rewrite call sites → `cargo test` + residual scan.
Frontend batch recipe (batch 2): pick namespace → write zh (verbatim) + en (glossary terms)
catalogs with `as const` / `as const satisfies Catalog<typeof zhCN.X>` → rewrite call sites to
`t()` at render → `tsc --noEmit` + targeted tests + full `vitest run` + residual scan (Han +
full-width punctuation) per file.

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
