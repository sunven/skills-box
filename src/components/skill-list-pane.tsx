import { SelectionCheckbox } from "./selection-checkbox";
import { useTranslation } from "react-i18next";
import { BATCH_ACTION_KEYS } from "../lib/batch";
import { openExternalUrl } from "../lib/api";
import { isNativeSkillSource } from "../lib/marketplace";
import type { BatchSelection } from "./batch-dialog";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  ArrowUpCircle,
  ExternalLink,
  Grid3x3,
  List,
  Loader2,
  Search,
  X,
} from "lucide-react";
import { AnomalyBanner } from "./anomaly-panel";
import { MountMatrix } from "./mount-matrix";
import { ProjectHeader } from "./project-header";
import { SkillRow } from "./skill-row";
import {
  SkillRowMenu,
  useRowMenu,
  type SkillMenuAction,
} from "./skill-row-menu";
import { useSkillRowActions } from "../hooks/use-skill-row-actions";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import type {
  AnomalyView,
  AppError,
  InventoryAgent,
  ProjectEntry,
  ScopeId,
  SkillSourceLink,
  UpdateViewSkill,
} from "../lib/types";
import {
  SORT_OPTIONS,
  STATUS_FILTERS,
  type AgentOption,
  type SortKey,
  type StatusCounts,
  type StatusFilter,
} from "../lib/inventory-view";
import type { ProjectHeaderView, SkillListSummary } from "../lib/workspace-view";

interface SkillListPaneProps {
  scope: ScopeId;
  checkRevision?: string;
  actionsDisabled: boolean;
  batchRunning: boolean;
  batchMutationsEnabled: boolean;
  batchSucceededIds: Set<string>;
  onBatch: (selection: BatchSelection) => void;
  checkingUpdates: boolean;
  installTargets: InventoryAgent[];
  onCheckUpdates: (names: string[]) => boolean;
  onOpenDetail: (name: string, destination: "content" | "attachments") => void;
  onUpdate: (name: string) => void;
  onUpdateAll: () => void;
  updateCandidateCount: number | null;
  onUninstall: (name: string) => void;
  totalSkills: number;
  visibleSkills: UpdateViewSkill[];
  anomalies: AnomalyView;
  summary: SkillListSummary;
  sourceLinks: SkillSourceLink[];
  availableDiscoveryCount: number;
  onOpenAvailableDiscoveries: () => void;
  query: string;
  sort: SortKey;
  status: StatusFilter;
  statusCounts: StatusCounts;
  agent: string;
  agents: AgentOption[];
  selectedName: string | null;
  isLoading: boolean;
  error: unknown;
  scopeError?: AppError | null;
  projectHeader?: ProjectHeaderView | null;
  unavailableProject?: ProjectEntry | null;
  refreshingProject?: boolean;
  onRefreshProject?: () => void;
  onInstall?: () => void;
  onRelocate?: (project: ProjectEntry) => void;
  onForget?: (project: ProjectEntry) => void;
  onQueryChange: (query: string) => void;
  onSortChange: (sort: SortKey) => void;
  onStatusChange: (status: StatusFilter) => void;
  onAgentChange: (agent: string) => void;
  onSelect: (name: string) => void;
  onClearFilters: () => void;
  onOpenAnomalies: () => void;
  onRetry: () => void;
}

export function CanvasSummary({
  skillCount,
  sourceCount,
  updateCount,
  anomalyCount,
}: SkillListSummary) {
  const { t } = useTranslation("app");
  return (
    <p className="canvas-summary">
      <span className="n">{t("list.summarySkills", { num: skillCount })}</span> ·{" "}
      <span className="n">{t("list.summarySources", { num: sourceCount })}</span> ·{" "}
      <span className={updateCount > 0 ? "update" : "n"}>
        {t("list.summaryUpdatable", { num: updateCount })}
      </span>{" "}
      ·{" "}
      <span className={anomalyCount > 0 ? "anomaly" : "n"}>
        {t("list.summaryAnomalies", { num: anomalyCount })}
      </span>
    </p>
  );
}

function SelectedSource({ platform, url }: SkillSourceLink) {
  const { t } = useTranslation("app");
  const [failed, setFailed] = useState(false);
  return (
    <div className="flex min-w-0 items-baseline gap-2">
      <span className="font-medium">{platform}</span>
      <a
        href={url}
        rel="noreferrer noopener"
        className="flex min-w-0 items-start gap-1 text-accent underline-offset-2 hover:underline"
        onClick={(event) => {
          event.preventDefault();
          setFailed(false);
          void openExternalUrl(url).catch(() => setFailed(true));
        }}
      >
        <span className="[overflow-wrap:anywhere]">{url}</span>
        <ExternalLink className="mt-0.5 shrink-0" aria-hidden="true" />
      </a>
      {failed ? (
        <span role="alert" className="text-destructive">
          {t("list.openSourceFailed")}
        </span>
      ) : null}
    </div>
  );
}

function EmptyState({
  title,
  description,
  action,
}: {
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-1 items-center justify-center p-8">
      <div className="max-w-[19rem] text-center">
        <h2 className="text-sm font-medium text-foreground">{title}</h2>
        <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">
          {description}
        </p>
        {action ? <div className="mt-3">{action}</div> : null}
      </div>
    </div>
  );
}

export function SkillListPane({
  scope,
  checkRevision,
  actionsDisabled,
  batchRunning,
  batchMutationsEnabled,
  batchSucceededIds,
  onBatch,
  checkingUpdates,
  installTargets,
  onCheckUpdates,
  onOpenDetail,
  onUpdate,
  onUpdateAll,
  updateCandidateCount,
  onUninstall,
  totalSkills,
  visibleSkills,
  anomalies,
  summary,
  sourceLinks,
  availableDiscoveryCount,
  onOpenAvailableDiscoveries,
  query,
  sort,
  status,
  statusCounts,
  agent,
  agents,
  selectedName,
  isLoading,
  error,
  scopeError,
  projectHeader,
  unavailableProject,
  refreshingProject = false,
  onRefreshProject,
  onInstall,
  onRelocate,
  onForget,
  onQueryChange,
  onSortChange,
  onStatusChange,
  onAgentChange,
  onSelect,
  onClearFilters,
  onOpenAnomalies,
  onRetry,
}: SkillListPaneProps) {
  const { t } = useTranslation("batch");
  const { t: tNav } = useTranslation("nav");
  const { t: tApp } = useTranslation("app");
  const [viewMode, setViewMode] = useState<"list" | "matrix">("list");
  const chooseView = (mode: "list" | "matrix") => {
    setViewMode(mode);
    if (mode === "matrix") setCheckedIds(new Set());
  };
  const [checkedIds, setCheckedIds] = useState<Set<string>>(() => new Set());
  const checkedSkills = useMemo(
    () => visibleSkills.filter((skill) => checkedIds.has(skill.id)),
    [visibleSkills, checkedIds],
  );
  useEffect(() => {
    if (batchRunning) return;
    const matching = new Set(visibleSkills.map((skill) => skill.id));
    setCheckedIds((current) => {
      const next = new Set(
        [...current].filter(
          (id) => matching.has(id) && !batchSucceededIds.has(id),
        ),
      );
      return next.size === current.size ? current : next;
    });
  }, [visibleSkills, batchRunning, batchSucceededIds]);
  const toggleSkill = useCallback((id: string) => {
    setCheckedIds((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);
  const toggleAll = () =>
    setCheckedIds(
      checkedSkills.length === visibleSkills.length
        ? new Set()
        : new Set(visibleSkills.map((skill) => skill.id)),
    );
  const rowActions = useSkillRowActions({
    scope,
    checkRevision,
    onCheckUpdates,
  });
  const { menuTarget, menuSkill, openMenu, closeMenu } = useRowMenu(visibleSkills);
  const handleMenuAction = (
    skill: UpdateViewSkill,
    action: SkillMenuAction,
  ) => {
    if (action === "content" || action === "attachments")
      onOpenDetail(skill.name, action);
    else if (action === "check") rowActions.checkSkill(skill);
    else onUninstall(skill.name);
  };

  return (
    <section aria-label={tApp("list.aria")} className="canvas">
      {projectHeader ? (
        <ProjectHeader
          view={projectHeader}
          refreshing={refreshingProject}
          onRefresh={onRefreshProject ?? (() => {})}
        />
      ) : null}
      <div className="toolbar">
        <div className="toolbar-search">
          <Search
            className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
            aria-label={tApp("list.searchPlaceholder")}
            disabled={batchRunning}
            placeholder={tApp("list.searchPlaceholder")}
            className="h-9 pl-9 text-[13px]"
          />
        </div>
        <div className="view-switch" role="group" aria-label={tApp("list.viewGroup")}>
          <Button
            variant="ghost"
            size="sm"
            aria-pressed={viewMode === "list"}
            data-testid="skill-view-list"
            disabled={batchRunning}
            onClick={() => chooseView("list")}
          >
            <List className="size-3.5" aria-hidden="true" />
            {tApp("list.viewList")}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            aria-pressed={viewMode === "matrix"}
            data-testid="skill-view-matrix"
            disabled={batchRunning}
            onClick={() => chooseView("matrix")}
          >
            <Grid3x3 className="size-3.5" aria-hidden="true" />
            {tApp("list.viewMatrix")}
          </Button>
        </div>
        {viewMode === "list" ? (
          <select
            aria-label={tApp("list.sortAria")}
            disabled={batchRunning}
            value={sort}
            onChange={(event) => onSortChange(event.target.value as SortKey)}
            className="toolbar-select h-9 rounded-md border border-border-strong bg-card px-2 text-[13px] text-foreground"
          >
            {SORT_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {tApp(option.labelKey)}
              </option>
            ))}
          </select>
        ) : null}
        <select
          aria-label={tApp("list.statusFilterAria")}
          disabled={batchRunning}
          value={status}
          onChange={(event) =>
            onStatusChange(event.target.value as StatusFilter)
          }
          className="toolbar-select h-9 rounded-md border border-border-strong bg-card px-2 text-[13px] text-foreground"
        >
          {STATUS_FILTERS.map((filter) => (
            <option key={filter.value} value={filter.value}>
              {filter.value === "all" ? tApp("list.allStatuses") : tApp(filter.labelKey)} (
              {statusCounts[filter.value]})
            </option>
          ))}
        </select>
        <select
          aria-label={tApp("list.agentFilterAria")}
          disabled={batchRunning}
          value={agent}
          onChange={(event) => onAgentChange(event.target.value)}
          className="toolbar-select toolbar-agent-select h-9 rounded-md border border-border-strong bg-card px-2 text-[13px] text-foreground"
        >
          <option value="all">{tApp("list.allAgents", { num: totalSkills })}</option>
          {agents.map((option) => (
            <option key={option.id} value={option.id}>
              {option.displayName}
              {option.shared
                ? tApp("list.agentSharedSuffix")
                : !option.detected
                  ? tApp("list.agentNotDetectedSuffix")
                  : ""}{" "}
              ({option.count})
            </option>
          ))}
        </select>
        <div className="toolbar-summary">
          <div className="flex min-w-0 flex-[1_1_18rem] flex-col gap-0.5 max-[520px]:basis-full">
            {sourceLinks.map((link) => (
              <SelectedSource key={link.url} {...link} />
            ))}
            <CanvasSummary {...summary} />
          </div>
          {availableDiscoveryCount > 0 ? (
            <Button
              variant="outline"
              size="sm"
              className="text-accent"
              title={tApp("list.availableHint")}
              onClick={onOpenAvailableDiscoveries}
            >
              {tApp("list.availableCount", { num: availableDiscoveryCount })}
            </Button>
          ) : null}
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={actionsDisabled || updateCandidateCount === null}
            onClick={onUpdateAll}
            title={tNav(updateCandidateCount === null ? "checkFirst" : "updateAllHint")}
          >
            <ArrowUpCircle aria-hidden="true" />
            {updateCandidateCount
              ? tNav("updateAllLabel", { num: updateCandidateCount })
              : tNav("updateAll")}
          </Button>
        </div>
      </div>

      {viewMode === "list" && checkedSkills.length > 0 ? (
        <div className="batch-toolbar" role="toolbar" aria-label={tApp("list.batchToolbarAria")}>
          <strong aria-live="polite">{tApp("list.selectedCount", { num: checkedSkills.length })}</strong>
          <div className="batch-toolbar-actions">
            {(["update", "uninstall", "attach", "detach", "copy_to_global"] as const)
              .filter((action) => action !== "copy_to_global" || scope !== "global")
              .map(
              (action) => (
                <Button
                  key={action}
                  variant="outline"
                  size="sm"
                  className={
                    action === "uninstall" ? "text-destructive" : undefined
                  }
                  disabled={
                    actionsDisabled ||
                    batchRunning ||
                    ((action === "update" || action === "uninstall") &&
                      !batchMutationsEnabled && !(action === "uninstall" && checkedSkills.every((s) => isNativeSkillSource(s.sourceType) || s.management === "unmanaged")))
                  }
                  title={
                    actionsDisabled || batchRunning
                      ? tApp("list.writeBlocked")
                      : (action === "update" || action === "uninstall") &&
                          !batchMutationsEnabled && !(action === "uninstall" && checkedSkills.every((s) => isNativeSkillSource(s.sourceType) || s.management === "unmanaged"))
                        ? tApp("list.envNeeded")
                        : undefined
                  }
                  onClick={() => onBatch({ action, skills: checkedSkills })}
                >
                  {t("batchAction", { action: t(BATCH_ACTION_KEYS[action]) })}
                </Button>
              ),
            )}
            <Button
              variant="ghost"
              size="sm"
              disabled={batchRunning}
              onClick={() => setCheckedIds(new Set())}
            >
              {tApp("list.clearSelection")}
            </Button>
          </div>
        </div>
      ) : null}

      <AnomalyBanner anomalies={anomalies} onOpen={onOpenAnomalies} />

      {rowActions.notice ? (
        <div
          role="alert"
          className="skill-action-notice notice"
          data-tone="negative"
        >
          <div>
            <p>
              {tApp("list.noticeEntry", {
                name: rowActions.notice.name,
                message: rowActions.notice.error.message,
              })}
            </p>
            {rowActions.notice.error.detail ? (
              <p>{rowActions.notice.error.detail}</p>
            ) : null}
            {rowActions.notice.error.hint ? (
              <p>{rowActions.notice.error.hint}</p>
            ) : null}
          </div>
          <button
            type="button"
            aria-label={tApp("list.dismissNotice")}
            onClick={rowActions.dismissNotice}
          >
            <X aria-hidden="true" />
          </button>
        </div>
      ) : null}

      {viewMode === "matrix" &&
      !unavailableProject &&
      !error &&
      totalSkills > 0 &&
      visibleSkills.length > 0 ? (
        <MountMatrix
          scope={scope}
          skills={visibleSkills}
          agents={installTargets}
          selectedName={selectedName}
          actionsDisabled={actionsDisabled || batchRunning}
          onSelect={onSelect}
        />
      ) : (
        <div className="list-panel">
        <div className="list-head">
          <div className="skill-grid">
            <SelectionCheckbox
              checked={
                checkedSkills.length === visibleSkills.length &&
                visibleSkills.length > 0
              }
              mixed={
                checkedSkills.length > 0 &&
                checkedSkills.length < visibleSkills.length
              }
              disabled={
                batchRunning ||
                visibleSkills.length === 0 ||
                !!error ||
                !!unavailableProject
              }
              label={tApp("list.selectAllLabel")}
              onChange={toggleAll}
            />
            <span>{tApp("list.colName")}</span>
            <span className="skill-col-source">{tApp("list.colSource")}</span>
            <span className="skill-col-mounts">{tApp("list.colMounts")}</span>
            <span>{tApp("list.colStatus")}</span>
            <span className="skill-actions-heading">{tApp("list.colActions")}</span>
          </div>
        </div>
        {unavailableProject ? (
          <EmptyState
            title={tApp("list.projectUnavailable")}
            description={
              unavailableProject.unavailableReason ??
              tApp("list.projectUnavailableDesc")
            }
            action={
              <div className="flex flex-wrap items-center justify-center gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => onRelocate?.(unavailableProject)}
                >
                  {tApp("list.relocate")}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => onForget?.(unavailableProject)}
                >
                  {tApp("list.forgetProject")}
                </Button>
              </div>
            }
          />
        ) : isLoading && totalSkills === 0 ? (
          <div
            role="status"
            className="flex flex-1 items-center justify-center gap-2 p-8 text-[13px] text-muted-foreground"
          >
            <Loader2 className="size-4 animate-spin" aria-hidden="true" />
            {tApp("list.loadingInventory")}
          </div>
        ) : error ? (
          <div className="flex flex-1 items-center justify-center p-8">
            <div className="max-w-[19rem] text-center">
              <AlertTriangle
                className="mx-auto size-5 text-destructive"
                aria-hidden="true"
              />
              <h2 className="mt-2 text-sm font-medium text-foreground">
                {projectHeader ? tApp("list.projectReadFailed") : tApp("list.inventoryReadFailed")}
              </h2>
              <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">
                {scopeError
                  ? `${scopeError.message}${scopeError.detail ? ` · ${scopeError.detail}` : ""}`
                  : tApp("list.readErrorHint")}
              </p>
              <Button
                variant="outline"
                size="sm"
                className="mt-3"
                onClick={onRetry}
              >
                {tApp("list.retryRead")}
              </Button>
            </div>
          </div>
        ) : totalSkills === 0 ? (
          <EmptyState
            title={projectHeader ? tApp("list.projectEmptyTitle") : tApp("list.emptyTitle")}
            description={
              projectHeader
                ? tApp("list.projectEmptyDesc")
                : tApp("list.emptyDesc")
            }
            action={
              projectHeader && onInstall ? (
                <Button
                  size="sm"
                  data-testid="project-empty-install"
                  onClick={onInstall}
                >
                  {tApp("list.installSkill")}
                </Button>
              ) : undefined
            }
          />
        ) : visibleSkills.length === 0 ? (
          <EmptyState
            title={tApp("list.noMatchTitle")}
            description={tApp("list.noMatchDesc")}
            action={
              <Button variant="outline" size="sm" onClick={onClearFilters}>
                {tApp("list.clearFilters")}
              </Button>
            }
          />
        ) : (
          <>
            <div className="list-scroll" data-testid="skill-list">
              {visibleSkills.map((skill) => (
                <SkillRow
                  key={skill.name}
                  skill={skill}
                  selected={skill.name === selectedName}
                  checked={checkedIds.has(skill.id)}
                  selectionDisabled={batchRunning}
                  onToggle={toggleSkill}
                  onSelect={onSelect}
                  actionsDisabled={actionsDisabled}
                  openingFolder={rowActions.openingFolders.has(skill.id)}
                  checking={
                    rowActions.checkingName === skill.name && checkingUpdates
                  }
                  menuOpen={menuSkill?.id === skill.id}
                  onOpenFolder={rowActions.openFolder}
                  onOpenMenu={openMenu}
                  onUpdate={onUpdate}
                />
              ))}
            </div>
          </>
        )}
        </div>
      )}
      {menuSkill && menuTarget ? (
        <SkillRowMenu
          key={menuSkill.id}
          skill={menuSkill}
          target={menuTarget}
          agents={installTargets}
          actionsDisabled={actionsDisabled}
          checkingUpdates={checkingUpdates}
          onAction={handleMenuAction}
          onClose={closeMenu}
        />
      ) : null}
    </section>
  );
}
