# Handoff: multi-language (zh-CN + en) for skills-box

**Repo:** `/Users/sunven/github/skills-box` — Tauri 2 + React 19 + Vite 8 desktop app.
**Branch:** `main`, clean working tree.
**Last commit:** see `git log` — `fc8b94a` (first copy batch), `805d3a9` (second frontend batch),
`661a8f3` (2026-02 review fix batch; fix-base was `836c0b5`), `e805c84` (2026-12-10 final frontend
migration batch: tasks #14–#17, all remaining component copy), `aa414d3` (2026-12-10 backend batch 1:
ClawHub marketplace cluster), `8bc2dce` (backend batch 2: copy-to-project + MCP config), `059f2ed` (backend
batch 3: Claude native-plugin host), `c5f0cf2` (backend batch 4: shared/codex hosts + key guard),
`7b52a14` (batch 5: native-plugin service surface), `7414d0a` (batch 6: operations/contracts tail),
`ee37b70` (batch 7: install + stale-records tasks), `a2cb5ff` (batch 8: app-data + uninstall), `a0c96d7` (batch 9: extra agents + attachment paths), `e67ac0d` (batch 10: batch planning + source validation), `061539a`/`7f159f7`/`ec77e6f`/
`c7dffcb`/`d647146`/`cf45855`/`0e493e5`/`d4fd29c` (batches 11-18: remaining backend). `661a8f3` and `e805c84` were pushed to `origin/main` on 2026-12-10
after the user verified rendering + language switching in both zh-CN and en (`aa414d3` push status
per `git status`).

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

## Review fix batch (2026-02, this commit)

A two-axis code review (Standards + Spec) of the migration flagged 6 + 7 findings; the fix batch
resolved them as follows (commit message lists the details):

1. **en catalog GLOSSARY terms** — "installation records" → "lock entries", "hash/lock hash" →
   "fingerprint", "Shared cache" → "Shared canonical store", "target agent" → Install-target
   wording. Guarded now by `src/i18n/locales.test.ts` (runtime key parity + canonical-term and
   avoid-term assertions — Spec (a)2).
2. **View models carry keys, components translate** — `update-view`, `mount-matrix`,
   `workspace-view`, `environment-display`, `inventory-view` key-map conversions; `MutationRow`
   carries `name` (bare) + `rowKey` + `tag` + `reasonKey`, composed by `mutationRowLabel` at
   render; `batch.ts` `copyTag` default removed; `api.ts` / `mutation.cancel` /
   `update-check-lifecycle` / `use-batch-operation` / `folder-picker` fallbacks go through the
   `i18n` singleton or catalog keys at creation time.
3. **Component concatenations → catalog keys** — exit-dialog title, skill-list-pane batch button,
   interrupted-banner kind fallback, marketplace summary lines + stats, skills.sh summary,
   cli-command record labels, discovery install-status heading. Shared option maps
   (`skillsShViews`, `clawhubSorts`, `clawhubMetricKeys`, `marketplaceSortOptions`,
   `marketplaceApiKeyOptions`) now return `labelKey`s (new `marketplace` namespace).
4. **`{{count}}` misuse** — non-plural interpolations renamed to `{{num}}`; en plural forms
   (`_one`/`_other`) added where the noun is countable.
5. **Smells** — `*LABELS` → `*Keys` renames (incl. removing the `as KIND_LABELS` aliases);
   `formatEpochDateTime`/`formatEpochMs` moved into `src/i18n/format.ts` beside the locale-aware
   `formatDateTime`, with the deterministic-vs-locale contract documented.
6. **Update-all button move** (Spec b1, scope creep): **kept as-is by explicit user decision** —
   the button lives in `skill-list-pane` and follows the sidebar source; only recorded here, not
   reverted.

**Known residuals (deliberately untranslated):** frontend UI copy is fully migrated as of
`e805c84`. What still shows Chinese by decision: `src/preview/main.tsx` + `src/preview/fixtures.ts`
(recorded decision), all `src/test/*` fixture copy (tests pin zh-CN fixture data),
`src/i18n/format.ts` list separators (the zh `、` / en `, ` language-aware join itself) and
`install-wizard.tsx`'s delimiter regex (`/[\s,，、;；]+/` — input parsing, not copy). Backend copy
is untouched.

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

**Frontend — DONE as of `e805c84`.** All component/hooks copy migrated into the 13-namespace × 2
catalogs (key-map pattern for enum labels, `joinNames()` for list joins, zh values byte-identical
to pinned test assertions, en GLOSSARY-guarded via `locales.test.ts`). Only the deliberate
residuals above remain. Full suite: 62 files / 603 tests green (`TZ=Asia/Shanghai vitest run`),
`tsc --noEmit` clean.

**Backend — DONE (d4fd29c).** Production copy is fully catalog-driven; a Han+full-width scan
reports only 3 deliberate lines: `i18n.rs` list separators (`、`/`；`, the language-aware
implementation), one `baseline.rs` doc comment, and the recorded
`display_name: "Codex（旧目录）"`. Test files/regions keep their zh fixtures and assertions.
Started at ~1232 Chinese lines across 110 files (task progress/completion messages, diff
notes, CLI preview `reason`, env warnings, native plugin / MCP `Result<_, String>` surfaces).
Done in batch 1 (`aa414d3`): the ClawHub cluster — `marketplace/clawhub/{package,github,list,
search,detail}.rs`, 162 call sites, catalog groups `clawhub.package|github|catalog|search|detail`.
Done in batch 2 (`8bc2dce`): `tasks/copy_to_project.rs` (43) + `independent_mcp/config.rs` (50);
groups `task.copy.*` (+ shared `task.project_root_changed`) and `mcp.config.*`.
Done in batch 3 (`059f2ed`): `native_plugins/hosts/claude.rs` (40); groups `native.scope.*`
(reusable layer labels) + `native.claude.*`.
Done in batch 4 (`c5f0cf2`): `native_plugins/hosts/{shared,codex}.rs` (38+33); shared copy hoisted
from `native.claude.*` to neutral `native.*` keys, new `native.shared.*` / `native.codex.*`. A new
catalog test (`every_key_used_in_the_crate_exists_in_the_catalog`) now fails the build when a
`tr!` literal has no catalog entry — it caught two such keys in this batch.
Done in batches 5–6 (`7b52a14`, `7414d0a`): the rest of `native_plugins` — mod/model/inventory
(23/12/16) and operations/contracts (6/3); groups `native.action.*`, `native.page.*`,
`native.inventory.*`, `native.operations.*`, `native.contracts.*`; `Action::label()` /
`Layer::label()` now return `String`. The module is done except test-region fixtures.
Done in batch 7 (`ee37b70`): `tasks/install.rs` (36) + `tasks/stale_records.rs` (31); groups
`task.install.*`, `task.stale.*`, `management.*`.
Done in batch 8 (`a2cb5ff`): `app_data/mod.rs` (30) + `tasks/uninstall.rs` (30); groups
`app_data.*`, `task.uninstall.*`.
Done in batch 9 (`a0c96d7`): `agents/extras.rs` (27) + `attachment_target.rs` (27); groups
`agent.extra.*`, `attachment.path.*`.
Done in batch 10 (`e67ac0d`): `tasks/batch.rs` (27) + `tasks/source.rs` (21) + `tasks/conflicts.rs` (1);
groups `batch.action.*`, `task.batch.*`, `task.source.*`; `BatchAction::label()` returns String. Note: constructors
taking `&str` (`project_root_unavailable`, `task_internal`) need `&tr!(..)`; `tr!` named args must
be `ident = expr`.
Recipe per file: read all Chinese lines → design semantic keys (reuse a key when the zh literal is
identical across files) → append zh verbatim + en to both catalogs → rewrite call sites with `tr!`
→ `cargo test --lib` + Han/full-width residual scan. Tests keep Chinese assertions and Chinese
path fixtures (e.g. `references/中文 文档.md`) — zh catalog values must stay byte-identical.
Next clusters (heaviest): `tasks/batch.rs` 29, `tasks/manager.rs` 26, `tasks/update/changes.rs` 23,
`tasks/expert_packs.rs` 23, `independent_mcp/hosts/codex.rs` 23, `native_plugins/hosts/tests.rs` (test-only),
`tasks/stale_records.rs` 35, `app_data/mod.rs` 32, `tasks/uninstall.rs` 30, `agents/extras.rs` 30,
`tasks/batch.rs` 29, `attachment_target.rs` 27, `tasks/manager.rs` 26.
Of these, only 3 still have Chinese assertions as a safety net:
`independent_mcp/config.rs`, `marketplace/clawhub/detail.rs` (test region only), `agents/extras.rs`.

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
  (`pluginActionKeys`, `BATCH_ACTION_KEYS`, `actionKeys` in `mcp-page`; the `*LABELS` → `*Keys`
  rename from the review fix batch applies to `MUTATION_KIND_KEYS`, `TASK_PHASE_KEYS`,
  `installationKeys`, `pluginActionKeys`/`pluginHostKeys`/`pluginOutcomeKeys`).
  `batchTargetLabel(target, copyTag)` takes the translated copy tag, and `mutationRowLabel(row,
  copyTag)` composes batch result rows at render — `normalizeTaskResult` keeps rows untranslated
  (`name` is bare, `tag`/`reasonKey` carry structure), which also fixed `markSkillsCurrent` and
  retry matching for batch updates.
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

## Remaining backend inventory (historical — all batches below are DONE as of d4fd29c)

65 production files / 500 Chinese lines still (test-only files excluded: 31 files / 119
lines are fixtures and zh assertions — deliberate). Batch order below keeps each batch
around 45-60 lines.

**Batch 10 — tasks core (50) — DONE in e67ac0d**
```
28 tasks/batch.rs          21 tasks/source.rs         1 tasks/conflicts.rs
```
**Batch 11 — task flows (48)**
```
23 tasks/expert_packs.rs   23 tasks/update/changes.rs  2 tasks/update/commands.rs
```
**Batch 12 — independent MCP (52)**
```
23 independent_mcp/hosts/codex.rs   15 independent_mcp/service.rs
12 independent_mcp/hosts/claude.rs   2 independent_mcp/hosts/external.rs
```
**Batch 13 — update pipeline (50)**
```
16 update/archive.rs       10 update/project.rs      10 update/github.rs
 9 update/git.rs            5 update/content_hash.rs
```
**Batch 14 — marketplace (55)**
```
16 marketplace/skills_sh.rs  11 marketplace/records.rs  10 clawhub/moderation.rs
 6 marketplace/mod.rs         4 clawhub/target.rs        3 marketplace/runtime.rs
 3 marketplace/updates.rs     2 clawhub/client.rs
```
**Batch 15 — task manager + summaries (83, split)**
```
20 tasks/manager.rs        19 tasks/update.rs         17 tasks/summary.rs
12 tasks/batch_execution.rs 9 tasks/marketplace.rs      6 tasks/publication.rs
 8 tasks/manager/batch.rs   7 tasks/manager/expert_packs.rs
 1 tasks/manager/{scoped_mutation,marketplace,cli_preview}.rs
```
**Batch 16 — crate-root files (79, split)**
```
17 skill_auto_update.rs    15 read_model.rs           12 lock.rs
 8 extra_agent_guard.rs     7 project_lock.rs          4 attach.rs
 4 detail.rs                3 scope.rs                 2 projects.rs
 2 app_data/retention.rs    2 app_update/native.rs
```
**Batch 17 — tails (≤4 lines each)**
```
i18n.rs(2) update/{api.rs,content_check.rs,attempt.rs,project_checks.rs,archive/acquisition.rs}
marketplace/{runtime? done} expert_packs/{provider.rs 13, workflow.rs 8, records.rs 5, state.rs 4}
process/mod.rs(4) env/mod.rs(1) discovery/history.rs(1) agents/extras.rs(1 deliberate) baseline/backup/fsutil/update_target/skill_auto_update_runner(1 each)
```
Note: expert_packs (30) belongs with batch 17's leftovers — keep it as its own small batch.
Deliberate keeps remaining: `agents/extras.rs` display_name; all `*tests.rs` / `tests/` fixtures; the
zh assertions inside production `#[cfg(test)]` regions.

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
