# Missing-source skill cleanup is Uninstall in the current Scope

Status: accepted

A Missing-source skill — one whose recorded skill path no longer exists in its still-reachable Source — remains locally valid but can never update, and ADR-0023 already permits uninstalling it. For the one-click cleanup users asked for, we decided cleanup means Uninstall and nothing else: the anomaly dialog's 源路径缺失 card hands every Missing-source skill in the current Scope to the existing batch Uninstall flow, with its server-versioned preview, delete confirmation and Backup snapshots. No new backend command and no native Lock writer are introduced, and the shared batch dialog is reused as-is, including its Remove-from-Agents toggle.

Clearing the broken Source record while keeping skill files was rejected because it would invent a managed-without-source state with no update identity; muting the anomaly was rejected because it leaves dead skills installed. Local modifications do not block cleanup — the standard uninstall preview surfaces them and backups still apply — and no extra re-check for recovered source paths is added, since the preview's replan and revision rules already cover drift between preview and execution.
