import { useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { FolderOpen, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import { asAppError, cleanAppData, fallbackError, getAppData, previewAppDataCleanup, revealAppData, revealBackup, saveDataPreferences } from "../lib/api";
import type { AppDataCategory, AppDataCleanupResult, AppDataPreview, AppDataSelection, DataPreferences, AppError } from "../lib/types";
import { formatEpochDateTime } from "../i18n/format";
import { formatBytes } from "../lib/skill-content";
import { useProjectsQuery } from "../hooks/use-projects";
import { useModalFocus } from "../hooks/use-modal-focus";
import { Button } from "./ui/button";
import { SelectionCheckbox } from "./selection-checkbox";
import type { LeafKeys } from "../i18n/catalog";
import type { settings } from "../i18n/locales/zh-CN/settings";

export const appDataQueryKey = ["app-data"] as const;
const emptySelection = (): AppDataSelection => ({ backupIds: [], allBackups: false, logs: false, cache: false });

type SettingsLeafKey = LeafKeys<typeof settings>;
type CategoryKey = Extract<SettingsLeafKey, `appData.category.${string}`>;
type ActionKey = Extract<SettingsLeafKey, `appData.action.${string}`>;

const categoryKeys: Record<AppDataCategory, CategoryKey> = {
  backups: "appData.category.backups",
  logs: "appData.category.logs",
  cache: "appData.category.cache",
  preserved: "appData.category.preserved",
  other: "appData.category.other",
};
const actionKeys: Record<string, ActionKey> = {
  install: "appData.action.install",
  update: "appData.action.update",
  uninstall: "appData.action.uninstall",
  detach: "appData.action.detach",
  clean_records: "appData.action.clean_records",
  restore: "appData.action.restore",
};
type DataActionError = { value: AppError; cleanupSelection?: AppDataSelection };

export function AppDataSettings({ active, critical }: { active: boolean; critical: boolean }) {
  const { t } = useTranslation("settings");
  const queryClient = useQueryClient();
  const query = useQuery({ queryKey: appDataQueryKey, queryFn: getAppData, enabled: active, staleTime: 0 });
  const projects = useProjectsQuery();
  const [selected, setSelected] = useState<string[]>([]);
  const [categories, setCategories] = useState({ cache: true, logs: false, backups: false });
  const [pending, setPending] = useState<"save" | "preview" | "clean" | null>(null);
  const [error, setError] = useState<DataActionError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [preview, setPreview] = useState<AppDataPreview | null>(null);
  const [lastSelection, setLastSelection] = useState<AppDataSelection | null>(null);
  const [result, setResult] = useState<AppDataCleanupResult | null>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const busy = pending !== null || critical;
  useModalFocus({ open: active && preview !== null, panelRef, initialFocusRef: cancelRef, onClose: () => setPreview(null), canClose: () => pending !== "clean" });
  const data = query.data;
  const selectableBackupIds = data?.backups.filter((backup) => !backup.protectedReason).map((backup) => backup.id) ?? [];
  const selectedIds = new Set(selected);
  const selectedBackupIds = selectableBackupIds.filter((id) => selectedIds.has(id));
  const allBackupsSelected = selectableBackupIds.length > 0 && selectedBackupIds.length === selectableBackupIds.length;
  const displayedError = error?.value ?? (query.isError ? asAppError(query.error) ?? fallbackError(t("appData.fallbackRead")) : null);
  const retrySelection = error?.cleanupSelection;
  const usage = (category: AppDataCategory) => data?.categories.find((item) => item.category === category);
  const failures = result?.items.filter((item) => item.error) ?? [];

  async function save(key: keyof DataPreferences, value: boolean) {
    if (!data || busy) return;
    setPending("save"); setError(null); setNotice(null);
    try {
      const preferences = await saveDataPreferences({ ...data.preferences, [key]: value });
      queryClient.setQueryData(appDataQueryKey, { ...data, preferences });
      setNotice(t("appData.saved"));
    } catch (e) { setError({ value: asAppError(e) ?? fallbackError(t("appData.fallbackSave")) }); }
    finally { setPending(null); }
  }
  async function prepare(selection: AppDataSelection) {
    if (busy) return;
    setLastSelection(selection); setPending("preview"); setError(null); setNotice(null); setResult(null);
    try { setPreview(await previewAppDataCleanup(selection)); }
    catch (e) { setError({ value: asAppError(e) ?? fallbackError(t("appData.fallbackPreview")), cleanupSelection: selection }); }
    finally { setPending(null); }
  }
  async function clean() {
    if (!preview || busy) return;
    setPending("clean"); setError(null);
    try {
      const outcome = await cleanAppData(preview.id);
      setResult(outcome); setPreview(null);
      const deleted = new Set(outcome.items.filter((i) => !i.error).map((i) => i.id));
      setSelected((previous) => previous.filter((id) => !deleted.has(id)));
      setLastSelection({ ...emptySelection(), itemIds: outcome.items.filter((item) => item.error).map((item) => item.id) });
      await query.refetch();
    } catch (e) {
      const failure = asAppError(e) ?? fallbackError(t("appData.fallbackClean"));
      setError({
        value: failure.code === "task.busy" ? { ...failure, message: t("appData.taskBusy") } : failure,
        cleanupSelection: lastSelection ?? undefined,
      });
      setPreview(null);
    } finally { setPending(null); }
  }
  async function open(action: () => Promise<void>) {
    setError(null);
    try { await action(); } catch (e) { setError({ value: asAppError(e) ?? fallbackError(t("appData.fallbackOpen")) }); }
  }
  const scopeLabel = (scope: string | null) => {
    if (!scope || scope === "global") return t("appData.global");
    const project = projects.data?.projects.find((entry) => `project:${entry.id}` === scope);
    return project?.displayName ?? `${projects.isSuccess ? t("appData.removedProject") : t("appData.project")} · ${scope.replace("project:", "").slice(0, 8)}`;
  };
  const actionLabel = (action: string | null | undefined) => {
    if (!action) return t("appData.unknownAction");
    const key = actionKeys[action];
    return key ? t(key) : action;
  };

  return <>
    <div className="data-section-heading">
      <div><h2 id="app-data-title">{t("appData.title")}</h2><p className="text-muted-foreground mt-1">{t("appData.subtitle")}</p></div>
      <Button variant="outline" size="sm" disabled={busy || query.isFetching} onClick={() => void query.refetch()}><RefreshCw aria-hidden="true" />{query.isFetching ? t("appData.refreshing") : t("appData.refresh")}</Button>
    </div>
    {displayedError ? <div className="notice data-notice-actions" data-tone="negative" role="alert">
      <div className="min-w-0 data-path"><p>{displayedError.message}</p>{displayedError.hint ? <p className="mt-1">{displayedError.hint}</p> : null}</div>
      {retrySelection ? <Button className="shrink-0" variant="outline" disabled={busy} onClick={() => void prepare(retrySelection)}>{t("appData.repreview")}</Button> : null}
    </div> : null}
    {notice ? <p className="notice" role="status">{notice}</p> : null}
    {result ? <div className="notice" role="status" data-tone={failures.length ? "negative" : "positive"}>
      <p>{t("appData.cleaned", { num: result.items.length - failures.length, size: formatBytes(result.freedBytes) })}{failures.length ? t("appData.failedSuffix", { num: failures.length }) : ""}</p>
      {failures.map((item) => <p key={item.id} className="data-path mt-2">{t("appData.itemError", { label: item.label, error: item.error ?? "" })}</p>)}
      {failures.length && lastSelection ? <Button variant="outline" className="mt-2" disabled={busy} onClick={() => void prepare(lastSelection)}>{t("appData.repreviewFailed")}</Button> : null}
    </div> : null}
    {!data ? <p role="status" className="text-muted-foreground">{query.isPending ? t("appData.statsPending") : t("appData.statsUnavailable")}</p> : <>
      <div className="data-overview">
        <div><span>{t("appData.totalUsage")}</span><strong className="num">{formatBytes(data.totalBytes)}</strong></div>
        <div><span>{t("appData.cleanableUsage")}</span><strong className="num">{formatBytes(data.cleanableBytes)}</strong></div>
      </div>
      <div className="text-[12px] text-muted-foreground"><p className="data-path">{data.directory}</p><p className="mt-1">{t("appData.statsNote")}</p><p className="mt-1">{t("appData.lastScan", { time: formatEpochDateTime(data.scannedAtEpochMs) })}</p></div>
      {data.warnings.length ? <div className="notice" role="status"><p>{t("appData.warningsNote")}</p>{data.warnings.map((warning, index) => <p className="data-path mt-1" key={index}>{warning}</p>)}</div> : null}
      <section className="data-section" aria-labelledby="data-backups-title">
        <div className="data-section-heading"><h3 id="data-backups-title">{t("appData.category.backups")} <span className="num text-muted-foreground">{formatBytes(usage("backups")?.bytes ?? 0)}</span></h3><Button variant="ghost" size="sm" onClick={() => void open(() => revealAppData("backups"))}><FolderOpen aria-hidden="true" />{t("appData.openBackups")}</Button></div>
        <label className="data-toggle"><input type="checkbox" role="switch" checked={data.preferences.retainBackups} disabled={busy} onChange={(e) => void save("retainBackups", e.target.checked)} /><span>{t("appData.retainBackups")}</span></label>
        <p className="text-[12px] text-muted-foreground">{t("appData.retainBackupsNote")}</p>
        <div className="flex flex-wrap items-center gap-3">
          <label className="data-toggle">
            <SelectionCheckbox
              label={t("appData.selectAllBackups")}
              checked={allBackupsSelected}
              mixed={selectedBackupIds.length > 0 && !allBackupsSelected}
              disabled={busy || !selectableBackupIds.length}
              onChange={() => setSelected(allBackupsSelected ? [] : selectableBackupIds)}
            />
            <span>{t("appData.selectAllBackups")}</span>
          </label>
          <Button variant="outline" size="sm" disabled={busy || !selectedBackupIds.length} onClick={() => void prepare({ ...emptySelection(), backupIds: selectedBackupIds })}>{selectedBackupIds.length ? t("appData.deleteSelectedCount", { num: selectedBackupIds.length }) : t("appData.deleteSelected")}</Button>
          <Button variant="ghost" size="sm" disabled={busy || !selectableBackupIds.length} onClick={() => void prepare({ ...emptySelection(), allBackups: true })}>{t("appData.clearBackups")}</Button>
        </div>
        {data.backups.length ? <ul className="data-backup-list" aria-label={t("appData.backupsListAria")}>{data.backups.map((backup) => <li key={backup.id}>
          <input type="checkbox" aria-label={t("appData.selectBackupAria", { name: backup.name })} checked={!backup.protectedReason && selectedIds.has(backup.id)} disabled={busy || Boolean(backup.protectedReason)} onChange={(e) => setSelected((previous) => e.target.checked ? [...previous, backup.id] : previous.filter((id) => id !== backup.id))} />
          <div className="min-w-0 flex-1"><p className="font-medium data-path">{backup.action === "install" ? t("appData.backupTitleInstall", { name: backup.name }) : backup.name}</p><p className="text-[12px] text-muted-foreground">{actionLabel(backup.action)} · {scopeLabel(backup.scope)} · {backup.createdAtEpochMs ? formatEpochDateTime(backup.createdAtEpochMs) : t("appData.timeUnknown")}</p>{backup.protectedReason ? <p className="data-protected"><ShieldCheck className="size-3" aria-hidden="true" />{t("appData.protected", { reason: backup.protectedReason })}</p> : null}</div>
          <span className="num text-[12px]">{formatBytes(backup.bytes)}</span><Button variant="ghost" size="icon" aria-label={t("appData.openBackupAria", { name: backup.name })} onClick={() => void open(() => revealBackup(backup.id))}><FolderOpen aria-hidden="true" /></Button>
        </li>)}</ul> : <p className="text-muted-foreground">{t("appData.noBackups")}</p>}
      </section>
      <section className="data-section" aria-labelledby="data-logs-title">
        <div className="data-section-heading"><h3 id="data-logs-title">{t("appData.category.logs")} <span className="num text-muted-foreground">{formatBytes(usage("logs")?.bytes ?? 0)}</span></h3><Button variant="ghost" size="sm" onClick={() => void open(() => revealAppData("logs"))}><FolderOpen aria-hidden="true" />{t("appData.openLogs")}</Button></div>
        <label className="data-toggle"><input type="checkbox" role="switch" checked={data.preferences.operationLogging} disabled={busy} onChange={(e) => void save("operationLogging",e.target.checked)} /><span>{t("appData.operationLogging")}</span></label>
        <p className="text-[12px] text-muted-foreground">{t("appData.logsNote")}</p>
        <Button className="justify-self-start" variant="outline" size="sm" disabled={busy || !(usage("logs")?.cleanableBytes)} onClick={() => void prepare({ ...emptySelection(), logs: true })}>{t("appData.clearLogs")}</Button>
      </section>
      <section className="data-section" aria-labelledby="data-cache-title">
        <div className="data-section-heading"><h3 id="data-cache-title">{t("appData.category.cache")} <span className="num text-muted-foreground">{formatBytes(usage("cache")?.bytes ?? 0)}</span></h3><Button variant="outline" size="sm" disabled={busy || !(usage("cache")?.cleanableBytes)} onClick={() => void prepare({ ...emptySelection(), cache: true })}>{t("appData.clearCache")}</Button></div>
        <p className="text-[12px] text-muted-foreground">{t("appData.cacheNote")}</p>
      </section>
      <section className="data-section" aria-labelledby="data-preserved-title">
        <div className="data-section-heading"><h3 id="data-preserved-title">{t("appData.category.preserved")}</h3><span className="num">{formatBytes(usage("preserved")?.bytes ?? 0)}</span></div>
        <p className="text-[12px] text-muted-foreground">{t("appData.preservedNote")}</p>
        {(usage("other")?.count ?? 0) > 0 ? <p className="text-[12px] text-muted-foreground">{t("appData.otherFiles", { size: formatBytes(usage("other")?.bytes ?? 0) })}</p> : null}
      </section>
      <section className="data-section" aria-labelledby="data-cleanup-title">
        <h3 id="data-cleanup-title">{t("appData.cleanupTitle")}</h3>
        <div className="flex flex-wrap gap-5">{(["cache", "logs", "backups"] as const).map((category) => <label key={category} className="data-toggle"><input type="checkbox" checked={categories[category]} disabled={busy} onChange={(e) => setCategories((previous) => ({ ...previous, [category]: e.target.checked }))} /><span>{t(categoryKeys[category])}</span></label>)}</div>
        <p className="text-[12px] text-muted-foreground">{t("appData.cleanupNote")}</p>
        <Button className="justify-self-start" disabled={busy || !Object.values(categories).some(Boolean)} onClick={() => void prepare({ ...emptySelection(), cache: categories.cache, logs: categories.logs, allBackups: categories.backups })}><Trash2 aria-hidden="true" />{pending === "preview" ? t("appData.calculating") : t("appData.previewCleanup")}</Button>
      </section>
    </>}
    {active && preview ? <div className="modal-overlay"><div ref={panelRef} className="modal-panel max-w-lg" role="dialog" aria-modal="true" aria-labelledby="data-cleanup-confirm-title">
      <div className="modal-head"><div><h2 id="data-cleanup-confirm-title" className="modal-title">{t("appData.confirmTitle")}</h2><p className="modal-sub">{t("appData.confirmSub", { num: preview.items.length, size: formatBytes(preview.totalBytes) })}</p></div></div>
      <div className="modal-body"><p>{preview.items.some((item) => item.category === "backups") ? t("appData.warnBackups") : ""}{preview.items.some((item) => item.category === "logs") ? t("appData.warnLogs") : ""}{preview.items.some((item) => item.category === "cache") ? t("appData.warnCache") : ""}</p><ul className="data-cleanup-list mt-4">{preview.items.map((item) => <li key={item.id}><span className="data-path">{item.label}</span><span className="num">{formatBytes(item.bytes)}</span></li>)}</ul></div>
      <div className="modal-foot"><Button ref={cancelRef} variant="outline" disabled={pending === "clean"} onClick={() => setPreview(null)}>{t("appData.cancel")}</Button><Button variant="destructive" disabled={busy} onClick={() => void clean()}>{pending === "clean" ? t("appData.cleaning") : t("appData.confirmClean")}</Button></div>
    </div></div> : null}
  </>;
}
