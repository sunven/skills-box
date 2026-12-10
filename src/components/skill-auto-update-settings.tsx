import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { skillAutoUpdateStateQueryKey, useSkillAutoUpdateStateQuery } from "../hooks/use-skill-auto-update";
import {
  asAppError,
  fallbackError,
  setSkillAutoUpdate,
} from "../lib/api";
import { GLOBAL_SCOPE, type AppError, type SkillAutoUpdatePolicyView } from "../lib/types";
import { formatEpochDateTime, joinNames } from "../i18n/format";
import type { LeafKeys } from "../i18n/catalog";
import type { settings } from "../i18n/locales/zh-CN/settings";

type SettingsLeafKey = LeafKeys<typeof settings>;
type ReasonKey = Extract<SettingsLeafKey, `skillAutoUpdate.reason.${string}`>;
type OutcomeKey = Extract<SettingsLeafKey, `skillAutoUpdate.outcome.${string}`>;
type EntryKey = Extract<SettingsLeafKey, `skillAutoUpdate.entry.${string}`>;

const STATUS_KEYS = {
  active: "skillAutoUpdate.status.active",
  blocked: "skillAutoUpdate.status.blocked",
  unresolved: "skillAutoUpdate.status.unresolved",
  ambiguous: "skillAutoUpdate.status.ambiguous",
} as const satisfies Record<SkillAutoUpdatePolicyView["status"], SettingsLeafKey>;

const REASON_KEYS: Record<string, ReasonKey> = {
  no_update: "skillAutoUpdate.reason.noUpdate",
  local_modified: "skillAutoUpdate.reason.localModified",
  local_unknown: "skillAutoUpdate.reason.localUnknown",
  copy_attachment: "skillAutoUpdate.reason.copyAttachment",
  broken_attachment: "skillAutoUpdate.reason.brokenAttachment",
  path_missing: "skillAutoUpdate.reason.pathMissing",
  check_error: "skillAutoUpdate.reason.checkError",
  unsupported_source: "skillAutoUpdate.reason.unsupportedSource",
  policy_unresolved: "skillAutoUpdate.reason.policyUnresolved",
  policy_disabled: "skillAutoUpdate.reason.policyDisabled",
  ambiguous_identity: "skillAutoUpdate.reason.ambiguousIdentity",
  preview_failed: "skillAutoUpdate.reason.previewFailed",
  preview_expired: "skillAutoUpdate.reason.previewExpired",
  preview_drift: "skillAutoUpdate.reason.previewDrift",
  task_busy: "skillAutoUpdate.reason.taskBusy",
  app_update_handoff: "skillAutoUpdate.reason.appUpdateHandoff",
  cancelled: "skillAutoUpdate.reason.cancelled",
  detail_unavailable: "skillAutoUpdate.reason.detailUnavailable",
  start_failed: "skillAutoUpdate.reason.startFailed",
  execution_failed: "skillAutoUpdate.reason.executionFailed",
  missing_result: "skillAutoUpdate.reason.missingResult",
  no_terminal_event: "skillAutoUpdate.reason.noTerminalEvent",
  unmanaged: "skillAutoUpdate.reason.unmanaged",
  copy_only: "skillAutoUpdate.reason.copyOnly",
  canonical_missing: "skillAutoUpdate.reason.canonicalMissing",
};

const OUTCOME_KEYS: Record<string, OutcomeKey> = {
  ok: "skillAutoUpdate.outcome.ok",
  partial: "skillAutoUpdate.outcome.partial",
  failed: "skillAutoUpdate.outcome.failed",
};

const ENTRY_KEYS: Record<string, EntryKey> = {
  updated: "skillAutoUpdate.entry.updated",
  skipped: "skillAutoUpdate.entry.skipped",
  failed: "skillAutoUpdate.entry.failed",
};

export function SkillAutoUpdateSettings() {
  const { t } = useTranslation("settings");
  const queryClient = useQueryClient();
  const state = useSkillAutoUpdateStateQuery(GLOBAL_SCOPE);
  const [pending, setPending] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  const reasonLabel = (reason: string | undefined): string => {
    if (!reason) return "—";
    const key = REASON_KEYS[reason];
    return key ? t(key) : reason;
  };

  const outcomeLabel = (outcome: string): string => {
    const key = OUTCOME_KEYS[outcome];
    return key ? t(key) : outcome;
  };

  const entryLabel = (state: string): string => {
    const key = ENTRY_KEYS[state];
    return key ? t(key) : state;
  };

  const remove = async (policy: SkillAutoUpdatePolicyView) => {
    if (pending) return;
    setPending(policy.skillName);
    setError(null);
    try {
      await setSkillAutoUpdate(GLOBAL_SCOPE, policy.skillName, false);
      await queryClient.invalidateQueries({
        queryKey: skillAutoUpdateStateQueryKey(GLOBAL_SCOPE),
      });
    } catch (failure) {
      setError(asAppError(failure) ?? fallbackError(t("skillAutoUpdate.fallbackDisable")));
    } finally {
      setPending(null);
    }
  };

  if (state.isPending) {
    return <p className="text-muted-foreground" role="status">{t("skillAutoUpdate.reading")}</p>;
  }
  if (state.isError) {
    const readError = asAppError(state.error) ?? fallbackError(t("skillAutoUpdate.fallbackRead"));
    return (
      <div className="notice" data-tone="negative" role="alert">
        <p>{readError.message}</p>
        {readError.hint ? <p className="mt-1">{readError.hint}</p> : null}
      </div>
    );
  }
  const data = state.data;
  if (data?.suspended) {
    return (
      <div className="notice" data-tone="negative" role="alert">
        <p>{t("skillAutoUpdate.suspended")}</p>
        <p className="mono mt-1 break-all">{data.suspended.path}</p>
        <p className="mt-1">{data.suspended.error}</p>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <p className="text-muted-foreground">
        {t("skillAutoUpdate.description")}
      </p>

      {error ? (
        <div className="notice" data-tone="negative" role="alert">
          <p>{error.message}</p>
          {error.detail ? <p className="mt-1">{error.detail}</p> : null}
        </div>
      ) : null}

      {data && data.policies.length === 0 ? (
        <p className="notice">{t("skillAutoUpdate.empty")}</p>
      ) : (
        <ul className="space-y-2" data-testid="skill-auto-update-policies">
          {data?.policies.map((policy) => (
            <li key={`${policy.sourceType}:${policy.sourceCoordinate}:${policy.itemCoordinate}`} className="panel-well">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0">
                  <p className="font-medium">{policy.skillName}</p>
                  <p className="mono text-[11px] text-muted-foreground break-all">
                    {policy.sourceType} · {policy.source}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <span className="status-chip" data-tone={policy.status === "active" ? "accent" : "muted"}>
                    {t(STATUS_KEYS[policy.status])}
                  </span>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={pending !== null}
                    aria-busy={pending === policy.skillName}
                    onClick={() => void remove(policy)}
                  >
                    {t("skillAutoUpdate.disable")}
                  </Button>
                </div>
              </div>
              {policy.blockers.length > 0 ? (
                <p className="mt-1 text-[12px] text-muted-foreground">
                  {t("skillAutoUpdate.blockers", {
                    list: joinNames(policy.blockers.map(reasonLabel)),
                  })}
                </p>
              ) : null}
              {policy.consecutiveFailures > 0 ? (
                <p className="mt-1 text-[12px] text-muted-foreground">
                  {t("skillAutoUpdate.failures", { num: policy.consecutiveFailures })}
                </p>
              ) : null}
            </li>
          ))}
        </ul>
      )}

      {data?.lastDeferred ? (
        <div className="notice" data-tone="warning">
          {t("skillAutoUpdate.lastDeferred", {
            reason: reasonLabel(data.lastDeferred.reason),
            time: formatEpochDateTime(data.lastDeferred.atEpochMs),
          })}
        </div>
      ) : null}

      <section aria-labelledby="skill-auto-update-run-title">
        <h3 id="skill-auto-update-run-title" className="font-medium">{t("skillAutoUpdate.lastRunTitle")}</h3>
        {data?.lastRun ? (
          <div className="mt-2">
            <p className="text-[12px] text-muted-foreground">
              {formatEpochDateTime(data.lastRun.startedAtEpochMs)} ·{" "}
              {outcomeLabel(data.lastRun.outcome)}
            </p>
            {data.lastRun.entries.length === 0 ? (
              <p className="notice mt-2">{t("skillAutoUpdate.runEmpty")}</p>
            ) : (
              <ul className="mt-2 space-y-2" data-testid="skill-auto-update-last-run">
                {data.lastRun.entries.map((entry) => (
                  <li key={`${entry.skillId}:${entry.state}:${entry.reason ?? ""}`} className="panel-well">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium">{entry.skillName}</span>
                      <span className="status-chip" data-tone={entry.state === "updated" ? "accent" : entry.state === "failed" ? "negative" : "muted"}>
                        {entryLabel(entry.state)}
                      </span>
                    </div>
                    <p className="mt-1 text-[12px] text-muted-foreground">
                      {t("skillAutoUpdate.entryReason", { reason: reasonLabel(entry.reason) })}
                    </p>
                    {entry.target ? (
                      <p className="mt-1 text-[12px] text-muted-foreground break-all">
                        {t("skillAutoUpdate.entryTarget", {
                          kind: entry.target.kind,
                          value: entry.target.value,
                        })}
                      </p>
                    ) : null}
                    {entry.command ? (
                      <p className="mono mt-1 text-[11px] break-all">{entry.command}</p>
                    ) : null}
                    {entry.backupPath ? (
                      <p className="mono mt-1 text-[11px] break-all">
                        {t("skillAutoUpdate.entryBackup", { path: entry.backupPath })}
                      </p>
                    ) : null}
                    {entry.logPath ? (
                      <p className="mono mt-1 text-[11px] break-all">
                        {t("skillAutoUpdate.entryLog", { path: entry.logPath })}
                      </p>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </div>
        ) : (
          <p className="notice mt-2">{t("skillAutoUpdate.noRuns")}</p>
        )}
      </section>
    </div>
  );
}
