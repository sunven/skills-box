import { AlertTriangle, ArchiveRestore } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import { joinNames } from "../i18n/format";
import { MUTATION_KIND_KEYS } from "../lib/mutation";
import type { LeafKeys } from "../i18n/catalog";
import type { mutation } from "../i18n/locales/zh-CN/mutation";
import type { InterruptedReport, LockHealth, ScopeId } from "../lib/types";
import { GLOBAL_SCOPE } from "../lib/types";

type InterruptedLeafKey = Extract<
  LeafKeys<typeof mutation>,
  `interrupted.${string}`
>;

const LOCK_KEYS = {
  ok: "interrupted.lockOk",
  missing: "interrupted.lockMissing",
  corrupt: "interrupted.lockCorrupt",
  unsupported: "interrupted.lockUnsupported",
  unreadable: "interrupted.lockUnreadable",
} as const satisfies Record<LockHealth["status"], InterruptedLeafKey>;

interface InterruptedBannerProps {
  report: InterruptedReport | null | undefined;
  /** Only the scope that owns the interrupted mutation sees the warning. */
  scope: ScopeId;
  onDismiss: () => void;
  onRevealBackups: () => void;
}

/**
 * Startup warning when a mutation marker survived (crash or confirmed exit
 * during a write). It reports the lock health and which snapshots still exist;
 * it never mutates the skill store.
 */
export function InterruptedBanner({
  report,
  scope,
  onDismiss,
  onRevealBackups,
}: InterruptedBannerProps) {
  const { t } = useTranslation("mutation");
  if (!report) return null;
  // Markers written before scopes existed belong to the global scope.
  if ((report.scope ?? GLOBAL_SCOPE) !== scope) return null;

  const kind = report.kind ? t(MUTATION_KIND_KEYS[report.kind]) : t("kind.generic");
  const missing = report.snapshotsMissing.length;
  return (
    <div
      role="alert"
      data-testid="interrupted-banner"
      className="border-b border-warning/30 bg-warning-soft px-6 py-3 text-warning"
    >
      <div className="flex items-start gap-3">
        <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        <div className="min-w-0 flex-1">
          <p className="text-[13px] font-medium">{t("interrupted.bannerTitle")}</p>
          {report.markerCorrupt ? (
            <p className="mt-0.5 text-[13px] leading-relaxed">
              {t("interrupted.markerCorrupt", {
                error: report.markerError ?? t("interrupted.unknownError"),
              })}
            </p>
          ) : (
            <p className="mt-0.5 text-[13px] leading-relaxed">
              {t("interrupted.summaryLine", {
                kind,
                skills: joinNames(report.skills) || "—",
                count: report.snapshotsPresent.length,
              })}
              {missing > 0
                ? t("interrupted.missingSuffix", { count: missing })
                : ""}
            </p>
          )}
          <p className="mt-0.5 text-[13px] leading-relaxed">
            {t(LOCK_KEYS[report.lock.status])}
            {report.lock.version
              ? t("interrupted.versionSuffix", { version: report.lock.version })
              : ""}
            {missing > 0
              ? t("interrupted.backupsMissing")
              : t("interrupted.noRollback")}
          </p>
          <div className="mt-2 flex flex-wrap gap-2">
            <Button variant="outline" size="sm" onClick={onRevealBackups}>
              <ArchiveRestore aria-hidden="true" />
              {t("result.openBackups")}
            </Button>
            <Button variant="ghost" size="sm" onClick={onDismiss}>
              {t("interrupted.dismiss")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
