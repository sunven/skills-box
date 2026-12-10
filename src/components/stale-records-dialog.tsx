import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQuery } from "@tanstack/react-query";
import { Loader2, X } from "lucide-react";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import { asAppError, listStaleRecords } from "../lib/api";
import { staleRecordsQueryKey } from "../lib/batch";
import type { ScopeId } from "../lib/types";
import type { BatchSelection } from "./batch-dialog";

export function StaleRecordsDialog({ scope, scopeLabel, disabled, onClose, onSelect }: {
  scope: ScopeId; scopeLabel?: string; disabled: boolean; onClose: () => void; onSelect: (selection: BatchSelection) => void;
}) {
  const { t } = useTranslation("batch");
  const query = useQuery({ queryKey: staleRecordsQueryKey(scope), queryFn: () => listStaleRecords(scope), staleTime: 0 });
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const records = query.data ?? [];
  const chosen = records.filter((r) => selected.has(r.id));
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  useModalFocus({ open: true, panelRef, initialFocusRef: closeRef, onClose });
  const select = (action: "clean_records" | "restore") => onSelect({ action, skills: chosen });
  const label = scopeLabel ?? (scope === "global" ? t("global") : t("project"));
  return <div className="modal-overlay" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
    <div ref={panelRef} role="dialog" aria-modal="true" aria-labelledby="stale-records-title" className="modal-panel max-w-2xl" data-testid="stale-records-dialog">
      <div className="modal-head"><div>
        <h2 id="stale-records-title" className="modal-title">{t("staleRecords.title")}</h2>
        <p className="modal-sub">
          {t("staleRecords.sub", {
            label,
            records: records.length,
            chosen: chosen.length,
          })}
        </p>
      </div><Button ref={closeRef} variant="ghost" size="icon" className="size-7" aria-label={t("staleRecords.closeAria")} onClick={onClose}><X className="size-4" aria-hidden="true" /></Button></div>
      <div className="modal-body">
        <p className="notice mb-3">{t("staleRecords.intro")}</p>
        {query.isPending ? <p role="status" className="flex gap-2 text-sm"><Loader2 className="size-4 animate-spin" aria-hidden="true" />{t("staleRecords.loading")}</p>
          : query.isError ? <div role="alert"><p>{asAppError(query.error)?.message ?? t("staleRecords.readError")}</p><Button variant="outline" size="sm" onClick={() => void query.refetch()}>{t("staleRecords.reload")}</Button></div>
          : records.length ? <>
            <label className="batch-confirm mb-3"><input type="checkbox" aria-label={t("staleRecords.selectAllAria")} checked={chosen.length === records.length} disabled={disabled}
              onChange={(e) => setSelected(e.target.checked ? new Set(records.map((r) => r.id)) : new Set())} />{t("staleRecords.selectAll", { num: records.length })}</label>
            <ul className="batch-preview-list">{records.map((r) => <li key={r.id} data-testid="stale-record">
              <label className="flex items-start gap-3"><input type="checkbox" className="mt-1" aria-label={t("staleRecords.selectRecordAria", { name: r.name })} checked={selected.has(r.id)} disabled={disabled}
                onChange={() => setSelected((current) => { const next = new Set(current); if (next.has(r.id)) next.delete(r.id); else next.add(r.id); return next; })} />
                <span className="min-w-0"><strong className="break-all">{r.name}</strong><span className="block text-muted-foreground break-all">{r.source || t("staleRecords.sourceMissing")} · {r.reference ?? t("restore.defaultBranch")}</span>
                  {r.cleanReason ? <span className="block text-warning">{t("staleRecords.cleanBlocked", { reason: r.cleanReason })}</span> : null}
                  {r.restoreReason ? <span className="block text-warning">{t("staleRecords.restoreBlocked", { reason: r.restoreReason })}</span> : null}</span>
              </label></li>)}</ul>
          </> : <p role="status">{t("staleRecords.empty")}</p>}
      </div>
      <div className="modal-foot batch-foot"><span className="modal-foot-note">{t("staleRecords.foot", { num: chosen.length })}</span><div className="flex flex-wrap gap-2">
        <Button variant="outline" size="sm" disabled={disabled || !chosen.some((r) => !r.cleanReason)} onClick={() => select("clean_records")}>{t("action.clean_records")}</Button>
        <Button size="sm" disabled={disabled || !chosen.some((r) => !r.restoreReason)} onClick={() => select("restore")}>{t("action.restore")}</Button>
      </div></div>
    </div>
  </div>;
}
