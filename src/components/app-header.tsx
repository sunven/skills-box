import { ArrowUpCircle, Download, RefreshCw, SlidersHorizontal } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "./ui/button";
import type { AppError, UpdateCheckReport } from "../lib/types";
import { formatEpochDateTime, type LastCheckSummary } from "../lib/update-view";

interface AppHeaderProps {
  inert?: boolean;
  settingsOpen: boolean;
  discoveryOpen: boolean;
  marketplaceOpen?: boolean;
  pluginsOpen?: boolean;
  agentsOpen?: boolean;
  onOpenAgents?: () => void;
  onOpenPlugins?: () => void;
  onOpenMarketplace?: () => void;
  discoveryCount: number;
  onOpenDiscovery: () => void;
  onReturnToSkills: () => void;
  mutationsEnabled: boolean;
  onInstall: () => void;
  updateReport?: UpdateCheckReport | null;
  lastCheck?: LastCheckSummary | null;
  updateError?: AppError | null;
  checkingUpdates: boolean;
  updatesEnabled: boolean;
  onCheckUpdates: () => void;
  onUpdateAll: () => void;
  updateCandidateCount: number;
  filtersOpen: boolean;
  onToggleFilters: () => void;
  scopeSwitcher?: ReactNode;
}

function BrandMark() {
  return (
    <svg
      viewBox="0 0 20 20"
      className="size-[18px]"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M2.8 6.4 10 2.8l7.2 3.6v7.2L10 17.2l-7.2-3.6V6.4Z" />
      <path d="M2.8 6.4 10 10l7.2-3.6M10 10v7.2" />
    </svg>
  );
}

export function AppHeader({
  inert = false,
  settingsOpen,
  discoveryOpen,
  marketplaceOpen = false,
  pluginsOpen = false,
  agentsOpen = false,
  onOpenAgents,
  onOpenPlugins,
  onOpenMarketplace,
  discoveryCount,
  onOpenDiscovery,
  onReturnToSkills,
  mutationsEnabled,
  onInstall,
  updateReport,
  lastCheck,
  updateError,
  checkingUpdates,
  updatesEnabled,
  onCheckUpdates,
  onUpdateAll,
  updateCandidateCount,
  filtersOpen,
  onToggleFilters,
  scopeSwitcher,
}: AppHeaderProps) {
  const { t } = useTranslation("nav");
  const skillsOpen = !settingsOpen && !discoveryOpen && !marketplaceOpen && !pluginsOpen && !agentsOpen;
  const failedSources = lastCheck?.failedSourceCount ?? 0;
  const outcomeSuffix =
    lastCheck?.outcome === "failed"
      ? t("suffix.failed")
      : lastCheck?.outcome === "partial"
        ? failedSources > 0
          ? t("suffix.partial")
          : t("suffix.unchecked")
        : "";
  const lastCheckLabel = lastCheck
    ? t("lastCheck", { time: formatEpochDateTime(lastCheck.lastAttemptAt), suffix: outcomeSuffix })
    : t("neverChecked");
  const lastCheckTooltip = [
    lastCheck?.lastSuccessAt != null
      ? t("lastSuccess", { time: formatEpochDateTime(lastCheck.lastSuccessAt) })
      : t("noSuccess"),
    failedSources > 0 ? t("failedSources", { count: failedSources }) : null,
    lastCheck?.cachedSourceCount
      ? t("cachedSources", { count: lastCheck.cachedSourceCount })
      : null,
    lastCheck?.skippedSourceCount
      ? t("skippedSources", { count: lastCheck.skippedSourceCount })
      : null,
    ...(lastCheck?.warnings ?? []),
    updateError?.message ?? null,
    t("autoCheckNote"),
  ]
    .filter(Boolean)
    .join("\n");

  return (
    <header className="topbar" inert={inert}>
      <div className="topbar-start">
        {skillsOpen ? <Button
          variant="ghost"
          size="icon"
          className="rail-toggle"
          aria-label={t("openFilter")}
          aria-expanded={filtersOpen}
          onClick={onToggleFilters}
        >
          <SlidersHorizontal />
        </Button> : null}
        <span className="brand-mark">
          <BrandMark />
        </span>
        {scopeSwitcher}
      </div>

      <nav className="topbar-nav" aria-label={t("ariaLabel")}>
        <button type="button" className="topbar-tab" aria-pressed={agentsOpen} onClick={onOpenAgents}>Agents</button>
        <button type="button" className="topbar-tab" aria-pressed={skillsOpen} onClick={onReturnToSkills}>{t("skills")}</button>
        <button type="button" className="topbar-tab" aria-pressed={pluginsOpen} onClick={onOpenPlugins}>{t("plugins")}</button>
        <button type="button" className="topbar-tab" aria-pressed={marketplaceOpen} onClick={onOpenMarketplace}>{t("marketplace")}</button>
        <button type="button" className="topbar-tab" onClick={onOpenDiscovery} aria-label={t("discoveryLabel", { count: discoveryCount })} aria-pressed={discoveryOpen}>{t("discovery")}{discoveryCount > 0 ? <span className="discovery-count" data-testid="discovery-badge">{discoveryCount}</span> : null}</button>
      </nav>

      <div className="topbar-actions">
        {skillsOpen ? <>
        <span
          data-testid="last-update-check"
          data-error={!checkingUpdates && updateError ? "true" : undefined}
          title={lastCheckTooltip}
          className="topbar-stamp"
        >
          {checkingUpdates
            ? t("checking")
            : updateError
              ? t("checkFailed", { message: updateError.message })
              : lastCheckLabel}
        </span>
        <Button
          variant="ghost"
          size="sm"
          disabled={!updatesEnabled || checkingUpdates}
          aria-busy={checkingUpdates}
          onClick={onCheckUpdates}
          aria-label={t("checkUpdates")}
          title={t("checkUpdatesTitle")}
        >
          <RefreshCw
            className={checkingUpdates ? "size-4 animate-spin" : "size-4"}
            aria-hidden="true"
          />
          <span className="btn-label">{t("checkUpdates")}</span>
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={!updateReport}
          onClick={onUpdateAll}
          aria-label={t("updateAllLabel", { count: updateCandidateCount })}
          title={
            updateReport
              ? t("updateAllHint")
              : t("checkFirst")
          }
        >
          <ArrowUpCircle className="size-4" aria-hidden="true" />
          <span className="btn-label">
            {t("updateAll")}
            {updateCandidateCount > 0 ? ` (${updateCandidateCount})` : ""}
          </span>
        </Button>
        <Button
          size="sm"
          disabled={!mutationsEnabled}
          onClick={onInstall}
          title={
            mutationsEnabled
              ? t("installSkill")
              : t("envNotReady")
          }
        >
          <Download className="size-4" aria-hidden="true" />
          {t("installSkill")}
        </Button>
        </> : null}
      </div>
    </header>
  );
}
