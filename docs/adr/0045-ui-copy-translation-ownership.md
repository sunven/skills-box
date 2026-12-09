# UI copy is translated where it is authored

Status: accepted

Skills Box shipped a Chinese interface with embedded English terms, and now also ships English. About 505 frontend strings live in ~81 files; the Rust backend owns another 1,844 lines of Chinese user-facing copy across 123 files, including 133 named error constructors. A second language forced one question: does each side translate its own copy, or does the frontend translate everything by error code?

Each side translates its own. The frontend uses react-i18next over TypeScript catalogs with compile-time key and interpolation checking. The backend uses rust-i18n: the named constructors still own message, hint and retryability exactly as ADR 0006 requires, they simply produce them in the active locale. `message`, `hint` and any `detail` the app authors are templated; a `detail` that carries upstream text — a caller's string or an error's `to_string()` — stays a plain string, because translating it would translate someone else's words. This keeps ADR 0006 intact instead of reopening it.

Chinese and English are authored natively, not translated from each other. English copy uses the glossary's canonical terms even where the Chinese label deliberately differs — 「挂载」 for Agent attachment, 「发现」 for Source discovery — and translation keys are semantic identifiers rather than copy, so neither language's wording leaks into the other's key space.

## Considered options

- **A frontend `code → message` table keyed by `ErrorCode`**: rejected. It would contradict ADR 0006, which deliberately kept copy inside the constructors; it would require pulling every interpolated parameter out of 133 constructors; and it would still leave the code-less `Result<_, String>` surfaces, `TaskEvent.message`, diff notes and CLI preview reasons needing a second mechanism.
- **Fluent on the backend**: rejected. ICU plurals are a real advantage over rust-i18n, but every context-free constructor would need bundle plumbing, and Fluent's default FSI/PDI isolation marks around arguments would break the exact-copy assertions spread across 32 test files.
- **A hand-rolled `tr()`**: rejected. Compile-time key checking is worth having, but fallback, plurals and extraction would become permanent maintenance for roughly a hundred lines saved.
- **Lingui on the frontend**: rejected. Its native transform does support Vite 8, but it ships prebuilt binaries with no WASM fallback for cross-platform CI, and its interaction with `@vitejs/plugin-react`'s OXC React Compiler is unverified.
- **One source language translated into the other**: rejected. The Chinese labels are not translations of the English terms, and forcing one direction would make one of the two languages read like a translation.

## Consequences

- Locale is a process-global in Rust, initialized from `settings.json` and switched by a command; changing it does not restart the app.
- Copy that already exists keeps the language it was produced in: an `AppError` that crossed the seam, a running mutation session's progress events, a completed task's outcome. Switching language affects only copy produced afterwards.
- Tests pin zh-CN on both sides and never switch locale, so the frontend's 1,688 Chinese assertions and the backend's 69 keep passing through the migration because output does not change. English coverage comes from catalog parity checks and direct catalog assertions instead.
- rust-i18n has no compile-time key checking and no plural support. Extraction plus a parity test covers the first; a thin plural wrapper covers the second.
- `ErrorCode` remains the only thing the frontend branches on, so ADR 0006's seam is unchanged.
- Frontend translation happens at render time, never while a view model is built. A view model that already carries translated copy goes stale when the language changes, because React Query keeps serving the cached projection until it refetches; view models therefore carry translation keys and components translate them.
- rust-i18n 4.2.4 compiles under this crate's edition 2024. Its `t!` returns `Cow<'_, str>`, so `String` fields need `.into_owned()`, and its per-call `locale = <expr>` accepts a non-literal, which is what lets every call pass the process locale instead of mutating rust-i18n's own global.

The user confirmed these decisions in the 2026-12-08 grilling.
