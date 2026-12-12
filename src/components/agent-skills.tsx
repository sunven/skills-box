import { useCallback, useDeferredValue, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import {
  ArrowUpCircle,
  Copy,
  Link2,
  RefreshCw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { useInventoryQuery } from "../hooks/use-inventory";
import { useEnvironmentQuery } from "../hooks/use-environment";
import { useCheckUpdates, useUpdateReportQuery } from "../hooks/use-updates";
import { useSkillRowActions } from "../hooks/use-skill-row-actions";
import {
  applyUpdateReport,
  computeUpdateSummary,
  selectUpdateDialog,
} from "../lib/update-view";
import {
  SORT_OPTIONS,
  STATUS_FILTERS,
  computeStatusCounts,
  filterSkills,
  sortSkills,
  type SortKey,
  type StatusFilter,
} from "../lib/inventory-view";
import type { AgentView } from "../lib/agents";
import { hidesLegacyMountTargets, withoutLegacyIds } from "../lib/agents";
import type { ScopeId, ProjectEntry, UpdateViewSkill } from "../lib/types";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { AgentSkillRow } from "./agent-skill-row";
import { BatchDialog, type BatchSelection } from "./batch-dialog";
import { InstallWizard } from "./install-wizard";
import { DetailPane } from "./detail-pane";
import { UpdateDialog } from "./update-dialog";
import { UninstallDialog } from "./uninstall-dialog";
import { ExpertPackProvider } from "./expert-pack-context";
import { CanvasSummary } from "./skill-list-pane";
import {
  RowMenu,
  type RowMenuItem,
  type SkillMenuTarget,
} from "./skill-row-menu";

interface Props {
  agent: AgentView;
  scope: ScopeId;
  project?: ProjectEntry;
  projects: ProjectEntry[];
  disabled: boolean;
  onCopyToGlobal: (skillId: string) => void;
}
export function AgentSkills(props: Props) {
  return (
    <>
      {props.scope !== "global" && <SkillScope {...props} />}
      <ExpertPackProvider scope="global">
        <SkillScope
          {...props}
          scope="global"
          inherited={props.scope !== "global"}
        />
      </ExpertPackProvider>
    </>
  );
}
function SkillScope({
  agent,
  scope,
  project,
  projects,
  disabled,
  onCopyToGlobal,
  inherited = false,
}: Props & { inherited?: boolean }) {
  const { t } = useTranslation("app");
  const { t: tUpdate } = useTranslation("update");
  const client = useQueryClient();
  const inventory = useInventoryQuery(
    scope,
    scope === "global" || !!project?.available,
  );
  const environment = useEnvironmentQuery();
  const report = useUpdateReportQuery(scope);
  const check = useCheckUpdates(
    scope,
    scope === "global" ? undefined : project?.checkRevision,
  );
  const [showAvailable, setShowAvailable] = useState(false);
  const [install, setInstall] = useState(false);
  const [batch, setBatch] = useState<BatchSelection | null>(null);
  const [detailId, setDetailId] = useState<string>();
  const [updateId, setUpdateId] = useState<string>();
  const [uninstall, setUninstall] = useState<UpdateViewSkill | null>(null);
  const [running, setRunning] = useState(false);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>("recent");
  const [status, setStatus] = useState<StatusFilter>("all");
  const [menuTarget, setMenuTarget] = useState<SkillMenuTarget | null>(null);
  const deferredQuery = useDeferredValue(query);
  const rowActions = useSkillRowActions({
    scope,
    checkRevision: scope === "global" ? undefined : project?.checkRevision,
    onCheckUpdates: check.mutate,
  });
  const skills = applyUpdateReport(
    inventory.data?.skills ?? [],
    report.data ?? undefined,
  );
  const belongs = (skill: UpdateViewSkill) =>
    skill.attachments.some((a) => agent.attachmentIds.includes(a.agentId));
  const base = skills.filter((s) => showAvailable || belongs(s));
  const visible = sortSkills(
    filterSkills(base, {
      query: deferredQuery,
      source: "all",
      agent: "all",
      status,
    }),
    sort,
  );
  const statusCounts = computeStatusCounts(base);
  const visibleCounts = computeStatusCounts(visible);
  const summary = {
    skillCount: visible.length,
    sourceCount: new Set(visible.map((skill) => skill.source)).size,
    updateCount: visibleCounts.update,
    anomalyCount: visibleCounts.anomaly,
  };
  const detail = skills.find((s) => s.id === detailId);
  const agents = inventory.data?.installTargets ?? inventory.data?.agents ?? [];
  // Idempotent guard at the call site; dialogs also filter internally. Removal
  // actions keep the legacy id so existing links remain selected by default.
  const initialAgentIds = (action?: BatchSelection["action"]) =>
    action && !hidesLegacyMountTargets(action)
      ? agent.attachmentIds
      : withoutLegacyIds(agent.attachmentIds);
  const scopeLabel =
    scope === "global"
      ? t("globalScope")
      : t("projectScope", { name: project?.displayName ?? "" });
  const blocked = disabled || running || inventory.isError;
  const updateLabel = inherited
    ? t("agentSkills.updateGlobal")
    : t("agentSkills.update");
  const menuId = `agent-skill-menu-${scope}`;
  const menuSkill = menuTarget
    ? visible.find((skill) => skill.id === menuTarget.skillId)
    : undefined;
  useEffect(() => {
    if (menuTarget && (!menuSkill || !menuTarget.anchor.isConnected))
      setMenuTarget(null);
  }, [menuTarget, menuSkill]);
  const openMenu = useCallback(
    (skill: UpdateViewSkill, anchor: HTMLButtonElement) => {
      setMenuTarget((current) =>
        current?.skillId === skill.id ? null : { skillId: skill.id, anchor },
      );
    },
    [],
  );
  const closeMenu = useCallback(
    (restoreFocus = false) => {
      if (restoreFocus && menuTarget?.anchor.isConnected)
        menuTarget.anchor.focus({ preventScroll: true });
      setMenuTarget(null);
    },
    [menuTarget],
  );
  const openDetail = useCallback((skill: UpdateViewSkill) => {
    setDetailId(skill.id);
  }, []);
  const openUpdate = useCallback((name: string) => {
    setUpdateId(name);
  }, []);
  const isShared = (skill: UpdateViewSkill) =>
    skill.attachments.some(
      (a) =>
        agent.attachmentIds.includes(a.agentId) &&
        a.mode === "native" &&
        agents.some((entry) => entry.id === a.agentId && entry.shared),
    );
  function batchAction(
    action: BatchSelection["action"],
    skill: UpdateViewSkill,
  ) {
    setBatch({ action, skills: [skill] });
  }
  function remove(skill: UpdateViewSkill) {
    if (isShared(skill)) setUninstall(skill);
    else batchAction("uninstall_agents", skill);
  }
  function menuItems(skill: UpdateViewSkill): RowMenuItem[] {
    const attached = belongs(skill);
    const scopeReason = blocked ? tUpdate("menu.scopeReason") : null;
    const managementReason =
      skill.management === "managed"
        ? null
        : skill.management === "copy_only"
          ? tUpdate("menu.copyOnlyReason")
          : tUpdate("menu.unmanagedReason");
    const items: RowMenuItem[] = [
      {
        id: "check",
        label: tUpdate("menu.check"),
        icon: RefreshCw,
        reason:
          scopeReason ??
          managementReason ??
          (skill.sourceType === "skillhub-pack"
            ? tUpdate("menu.packReason")
            : null) ??
          (rowActions.checkingName === skill.name && check.isPending
            ? tUpdate("menu.checkingReason")
            : null),
      },
    ];
    if (!attached)
      items.push({
        id: "attach",
        label: t("agentSkills.attachTo", { name: agent.displayName }),
        icon: Link2,
        reason: scopeReason,
      });
    if (inherited && attached)
      items.push({
        id: "copy",
        label: t("agentSkills.copyToProject"),
        icon: Copy,
        reason: scopeReason,
      });
    if (skill.management === "managed")
      items.push({
        id: "update",
        label: updateLabel,
        icon: ArrowUpCircle,
        reason: scopeReason,
      });
    if (attached)
      items.push({
        id: "remove",
        label: isShared(skill)
          ? t("agentSkills.uninstallAll")
          : t("agentSkills.removeFrom", { name: agent.displayName }),
        icon: Trash2,
        danger: true,
        reason: scopeReason,
      });
    return items;
  }
  function selectMenuItem(skill: UpdateViewSkill, id: string) {
    if (id === "check") rowActions.checkSkill(skill);
    else if (id === "attach") batchAction("attach", skill);
    else if (id === "copy") batchAction("copy_to_project", skill);
    else if (id === "update") setUpdateId(skill.name);
    else if (id === "remove") remove(skill);
  }
  return (
    <section
      className="agent-skill-scope"
      aria-label={t("agentSkills.scopeAria", { label: scopeLabel })}
    >
      <div className="agent-resource-toolbar">
        <h3>
          {scopeLabel}
          {inherited ? t("agentSkills.headingSource") : t("agentSkills.headingSkills")}
        </h3>
        <div className="flex flex-wrap gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={blocked || check.isPending}
            onClick={() => check.mutate()}
          >
            {check.isPending ? t("agentSkills.checkBusy") : t("agentSkills.check")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={blocked}
            onClick={() => setShowAvailable(!showAvailable)}
          >
            {showAvailable
              ? t("agentSkills.toggleAvailable")
              : t("agentSkills.toggleAttached")}
          </Button>
          <Button
            size="sm"
            disabled={blocked || !environment.data?.cli.available}
            onClick={() => setInstall(true)}
          >
            {inherited ? t("agentSkills.installGlobal") : t("agentSkills.install")}
          </Button>
        </div>
      </div>
      {inherited && (
        <p className="notice">{t("agentSkills.inheritedNote")}</p>
      )}
      {inventory.isError && (
        <p role="alert">
          {t("agentSkills.readError", { label: scopeLabel })}
          <Button variant="ghost" onClick={() => void inventory.refetch()}>
            {t("agentSkills.retry")}
          </Button>
        </p>
      )}
      {inventory.isPending && <p role="status">{t("agentSkills.loading")}</p>}
      {check.error && <p role="alert">{check.error.message}</p>}
      <div className="toolbar">
        <div className="toolbar-search">
          <Search
            className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            aria-label={t("list.searchPlaceholder")}
            disabled={running}
            placeholder={t("list.searchPlaceholder")}
            className="h-9 pl-9 text-[13px]"
          />
        </div>
        <select
          aria-label={t("list.sortAria")}
          disabled={running}
          value={sort}
          onChange={(event) => setSort(event.target.value as SortKey)}
          className="toolbar-select h-9 rounded-md border border-border-strong bg-card px-2 text-[13px] text-foreground"
        >
          {SORT_OPTIONS.map((option) => (
            <option key={option.value} value={option.value}>
              {t(option.labelKey)}
            </option>
          ))}
        </select>
        <select
          aria-label={t("list.statusFilterAria")}
          disabled={running}
          value={status}
          onChange={(event) => setStatus(event.target.value as StatusFilter)}
          className="toolbar-select h-9 rounded-md border border-border-strong bg-card px-2 text-[13px] text-foreground"
        >
          {STATUS_FILTERS.map((filter) => (
            <option key={filter.value} value={filter.value}>
              {filter.value === "all"
                ? t("list.allStatuses")
                : t(filter.labelKey)}{" "}
              ({statusCounts[filter.value]})
            </option>
          ))}
        </select>
        <div className="toolbar-summary">
          <CanvasSummary {...summary} />
        </div>
      </div>
      {rowActions.notice ? (
        <div
          role="alert"
          className="skill-action-notice notice"
          data-tone="negative"
        >
          <div>
            <p>
              {t("list.noticeEntry", {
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
            aria-label={t("list.dismissNotice")}
            onClick={rowActions.dismissNotice}
          >
            <X aria-hidden="true" />
          </button>
        </div>
      ) : null}
      <div className="list-panel">
        <div className="list-head">
          <div className="skill-grid">
            <span>{t("list.colName")}</span>
            <span className="skill-col-source">{t("list.colSource")}</span>
            <span className="skill-col-mounts">{t("list.colMounts")}</span>
            <span>{t("list.colStatus")}</span>
            <span className="skill-actions-heading">{t("list.colActions")}</span>
          </div>
        </div>
        {visible.map((skill) => (
          <AgentSkillRow
            key={skill.id}
            skill={skill}
            selected={skill.id === detailId}
            shared={isShared(skill)}
            attachmentIds={agent.attachmentIds}
            actionsDisabled={blocked}
            openingFolder={rowActions.openingFolders.has(skill.id)}
            checking={rowActions.checkingName === skill.name && check.isPending}
            menuOpen={menuSkill?.id === skill.id}
            menuId={menuId}
            updateLabel={updateLabel}
            onOpenDetail={openDetail}
            onOpenFolder={rowActions.openFolder}
            onOpenMenu={openMenu}
            onUpdate={openUpdate}
          />
        ))}
        {!inventory.isPending && base.length === 0 && (
          <p className="empty-state">
            {t("agentSkills.empty", { name: agent.displayName })}
          </p>
        )}
        {base.length > 0 && visible.length === 0 && (
          <div className="flex flex-1 items-center justify-center p-8">
            <div className="max-w-[19rem] text-center">
              <h2 className="text-sm font-medium text-foreground">
                {t("list.noMatchTitle")}
              </h2>
              <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">
                {t("list.noMatchDesc")}
              </p>
              <Button
                variant="outline"
                size="sm"
                className="mt-3"
                onClick={() => {
                  setQuery("");
                  setStatus("all");
                }}
              >
                {t("list.clearFilters")}
              </Button>
            </div>
          </div>
        )}
      </div>
      {detail && (
        <div className="agent-skill-detail">
          <DetailPane
            scope={scope}
            skill={detail}
            agents={agents}
            actionsDisabled={blocked}
            onClose={() => setDetailId(undefined)}
            onCheckUpdates={(ids) => check.mutate(ids)}
            checkingUpdates={check.isPending}
            onUpdate={() => setUpdateId(detail.name)}
            onUninstall={() => remove(detail)}
            onCopyToGlobal={onCopyToGlobal}
          />
        </div>
      )}
      {batch && (
        <BatchDialog
          selection={batch}
          scope={scope}
          scopeLabel={scopeLabel}
          agents={agents}
          projects={projects}
          initialAgentIds={initialAgentIds(batch?.action)}
          initialProjectRoot={inherited ? project?.root : undefined}
          disabled={disabled}
          onRunningChange={setRunning}
          onCompleted={() => {
            void client.invalidateQueries({ queryKey: ["inventory"] });
          }}
          onClose={() => setBatch(null)}
        />
      )}
      {updateId && (
        <UpdateDialog
          open
          scope={scope}
          view={selectUpdateDialog({
            mode: "single",
            skills,
            agents,
            summary: computeUpdateSummary(skills),
            singleName: updateId,
          })}
          onClose={() => setUpdateId(undefined)}
        />
      )}
      <UninstallDialog
        open={!!uninstall}
        scope={scope}
        scopeLabel={scopeLabel}
        skill={uninstall}
        onClose={() => setUninstall(null)}
      />
      <InstallWizard
        open={install}
        scope={scope}
        project={scope === "global" ? null : project}
        projects={projects}
        inventorySkills={inventory.data?.skills ?? []}
        agents={agents}
        installTargets={agents}
        initialAgentIds={initialAgentIds()}
        onClose={() => setInstall(false)}
      />
      {menuSkill && menuTarget ? (
        <RowMenu
          key={menuSkill.id}
          id={menuId}
          items={menuItems(menuSkill)}
          ariaLabel={tUpdate("menu.aria", { name: menuSkill.name })}
          target={menuTarget}
          onSelect={(id) => selectMenuItem(menuSkill, id)}
          onClose={closeMenu}
        />
      ) : null}
    </section>
  );
}
