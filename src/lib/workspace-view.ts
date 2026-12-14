//! Pure workspace projection over the inventory, update report and local UI
//! inputs. App owns the query data and UI state; this module owns every derived
//! value those surfaces display.

import {
  computeAgentOptions,
  computeSourceOptions,
  computeStatusCounts,
  filterSkills,
  selectVisibleSkills,
  summarizeVisibleSkills,
  UNKNOWN_SOURCE,
  type InventoryFilters,
  type SortKey,
  type StatusCounts,
} from "./inventory-view";
import type { LeafKeys } from "../i18n/catalog";
import type { app } from "../i18n/locales/zh-CN/app";
import { isHttpsUrl } from "./markdown";
import type {
  AnomalySummary,
  AnomalyView,
  AppError,
  InventorySnapshot,
  ProjectEntry,
  ProjectList,
  ScopeId,
  SkillSourceLink,
  UpdateCheckReport,
  UpdateCheckState,
  UpdateViewSkill,
} from "./types";
import {
  projectCanonicalPath,
  projectForScope,
  projectScope,
} from "./scope";
import { isLockError } from "./api";
import { filterDiscoveries, type DiscoveryState } from "./discovery";
import {
  applyUpdateReport,
  computeUpdateSummary,
  selectUpdateDialog,
  summarizePersistedState,
  withUpdateAnomalies,
  type LastCheckSummary,
  type UpdateDialogView,
  type UpdateMode,
  type UpdateSummary,
} from "./update-view";

const EMPTY_ANOMALIES: AnomalySummary = {
  total: 0,
  stale: { count: 0, examples: [] },
  unmanaged: { count: 0, examples: [] },
  broken: { count: 0, examples: [] },
  modified: { count: 0, examples: [] },
  escape: { count: 0, examples: [] },
};

export interface ScopeProjectView {
  project: ProjectEntry;
  scope: ScopeId;
  active: boolean;
  unavailable: boolean;
  unavailableReason: string | null;
  updateCount: number;
  error: boolean;
}

export type ProjectLockTone = "ok" | "warning" | "negative" | "muted";

/** The `lock.*` half of the app catalog, naming one project lock state. */
export type ProjectLockLabelKey = Extract<
  LeafKeys<typeof app>,
  `lock.${string}`
>;

export interface ProjectHeaderView {
  project: ProjectEntry;
  root: string;
  canonicalPath: string;
  lockLabelKey: ProjectLockLabelKey;
  lockTone: ProjectLockTone;
  /** Epoch ms of the last scoped check attempt, or null when never checked. */
  lastCheckAt: number | null;
}

export interface WorkspaceViewInput {
  snapshot?: InventorySnapshot;
  discovery?: DiscoveryState;
  projects?: ProjectList;
  activeScope: ScopeId;
  /** Active scope inventory failure; project lock errors are scope states. */
  scopeError?: AppError | null;
  scopeCheckStates?: ReadonlyMap<ScopeId, UpdateCheckState | null>;
  inventoryLoading?: boolean;
  updateReport?: UpdateCheckReport | null;
  lastFullCheck?: UpdateCheckReport | null;
  updateCheckState?: UpdateCheckState | null;
  filters: InventoryFilters;
  sort: SortKey;
  selectedName: string | null;
  updateMode: UpdateMode | null;
  updateSkillName: string | null;
}

export interface SkillListSummary {
  skillCount: number;
  sourceCount: number;
  updateCount: number;
  anomalyCount: number;
}

export interface WorkspaceView {
  scopeProjects: ScopeProjectView[];
  activeProject: ProjectEntry | null;
  activeProjectUnavailable: boolean;
  projectHeader: ProjectHeaderView | null;
  scopeError: AppError | null;
  skills: UpdateViewSkill[];
  visibleSkills: UpdateViewSkill[];
  listSummary: SkillListSummary;
  sourceLinks: SkillSourceLink[];
  selectedSkill: UpdateViewSkill | null;
  statusCounts: ReturnType<typeof computeStatusCounts>;
  sourceOptions: ReturnType<typeof computeSourceOptions>;
  agentOptions: ReturnType<typeof computeAgentOptions>;
  anomalies: AnomalyView;
  updateSummary: UpdateSummary;
  updateDialog: UpdateDialogView | null;
  updateAllCount: number;
  totalSkills: number;
  sourceCount: number;
  candidateCount: number;
  availableDiscoveryCount: number;
  discoverySource: string;
  lastCheck: LastCheckSummary | null;
  hasManagedSkills: boolean;
}

function lockView(
  error: AppError | null,
  unavailable: boolean,
  loading: boolean | undefined,
): { labelKey: ProjectLockLabelKey; tone: ProjectLockTone } {
  if (unavailable) return { labelKey: "lock.none", tone: "muted" };
  if (error) {
    if (error.code === "project.lock_unsupported") {
      return { labelKey: "lock.unsupported", tone: "negative" };
    }
    if (isLockError(error)) {
      return error.code === "lock.corrupt"
        ? { labelKey: "lock.corrupt", tone: "negative" }
        : { labelKey: "lock.unreadable", tone: "negative" };
    }
    if (error.code === "project.root_unavailable") {
      return { labelKey: "lock.rootUnavailable", tone: "negative" };
    }
    return { labelKey: "lock.readFailed", tone: "negative" };
  }
  if (loading) return { labelKey: "lock.loading", tone: "muted" };
  return { labelKey: "lock.ok", tone: "ok" };
}

type InventoryProjection = Pick<
  WorkspaceView,
  | "skills"
  | "anomalies"
  | "updateSummary"
  | "statusCounts"
  | "sourceOptions"
  | "agentOptions"
  | "totalSkills"
  | "sourceCount"
  | "candidateCount"
  | "hasManagedSkills"
>;

function projectInventory(
  snapshot: InventorySnapshot | undefined,
  updateReport: UpdateCheckReport | null | undefined,
): InventoryProjection {
  const snapshotSkills = snapshot?.skills ?? [];
  const skills = applyUpdateReport(snapshotSkills, updateReport);
  const anomalies = withUpdateAnomalies(
    snapshot?.anomalies ?? EMPTY_ANOMALIES,
    skills,
  );
  const updateSummary = computeUpdateSummary(skills);
  const sourceOptions = computeSourceOptions(skills);
  return {
    skills,
    anomalies,
    updateSummary,
    statusCounts: computeStatusCounts(skills),
    sourceOptions,
    agentOptions: computeAgentOptions(skills, snapshot?.agents ?? []),
    totalSkills: skills.length,
    sourceCount: sourceOptions.length,
    candidateCount: updateSummary.candidates.length,
    hasManagedSkills: snapshotSkills.some(
      (skill) => skill.management === "managed",
    ),
  };
}

interface FilteredProjection {
  visibleSkills: UpdateViewSkill[];
  listSummary: SkillListSummary;
  sourceLinks: SkillSourceLink[];
  statusCounts: StatusCounts;
  updateAllSummary: UpdateSummary;
}

function projectFiltered(
  inventory: InventoryProjection,
  filters: InventoryFilters,
  sort: SortKey,
): FilteredProjection {
  const { skills, updateSummary } = inventory;
  const visibleSkills = selectVisibleSkills(skills, filters, sort);
  const listSummary = summarizeVisibleSkills(visibleSkills);
  // Status options and Update all follow the sidebar source selection.
  const allSources = filters.source === "all";
  const sourceSkills = allSources
    ? skills
    : filterSkills(skills, {
        query: "",
        source: filters.source,
        agent: "all",
        status: "all",
      });
  // One sidebar label can represent the same coordinate on different marketplaces.
  const links = new Map<string, SkillSourceLink>();
  if (!allSources && filters.source !== UNKNOWN_SOURCE) {
    for (const { sourceLink } of sourceSkills) {
      if (sourceLink && !links.has(sourceLink.url) && isHttpsUrl(sourceLink.url)) {
        links.set(sourceLink.url, sourceLink);
      }
    }
  }
  const statusCounts = allSources
    ? inventory.statusCounts
    : computeStatusCounts(sourceSkills);
  const updateAllSummary = allSources
    ? updateSummary
    : computeUpdateSummary(sourceSkills);
  return {
    visibleSkills,
    listSummary,
    sourceLinks: [...links.values()],
    statusCounts,
    updateAllSummary,
  };
}

function projectWorkspace(
  input: WorkspaceViewInput,
  inventory: InventoryProjection,
  filtered: FilteredProjection,
): WorkspaceView {
  const { skills, updateSummary, candidateCount } = inventory;
  const { visibleSkills, listSummary, statusCounts, updateAllSummary } =
    filtered;
  const discoverySource = input.filters.source.startsWith("https://")
    ? input.filters.source
    : input.filters.source.toLowerCase();
  const availableDiscoveryCount = filterDiscoveries(
    input.discovery?.skills ?? [], input.activeScope, "available", "", discoverySource,
  ).length;
  const selectedSkill =
    visibleSkills.find((skill) => skill.name === input.selectedName) ?? null;
  const lastCheck = input.updateCheckState
    ? {
        ...summarizePersistedState(input.updateCheckState),
        warnings: input.lastFullCheck?.warnings ?? [],
      }
    : null;
  const activeProject = projectForScope(input.projects, input.activeScope);
  const activeProjectUnavailable = Boolean(
    activeProject && !activeProject.available,
  );
  const scopeError =
    input.activeScope !== "global" && !activeProjectUnavailable
      ? (input.scopeError ?? null)
      : null;
  const hasLiveReport = input.updateReport != null;
  const scopeState = input.scopeCheckStates?.get(input.activeScope) ?? null;
  const scopeProjects: ScopeProjectView[] = [
    ...(input.projects?.projects ?? []),
  ]
    .sort(
      (left, right) =>
        right.lastOpenedAt - left.lastOpenedAt ||
        right.addedAt - left.addedAt ||
        left.id.localeCompare(right.id),
    )
    .map((project) => {
      const scope = projectScope(project.id);
      const active = scope === input.activeScope;
      const state = input.scopeCheckStates?.get(scope) ?? null;
      return {
        project,
        scope,
        active,
        unavailable: !project.available,
        unavailableReason: project.unavailableReason ?? null,
        updateCount:
          active && hasLiveReport ? candidateCount : (state?.candidateCount ?? 0),
        error:
          project.lockError != null ||
          state?.lastOutcome === "failed" ||
          (active && scopeError !== null),
      };
    });
  const projectHeader: ProjectHeaderView | null = activeProject
    ? (() => {
        const lock = lockView(
          scopeError,
          activeProjectUnavailable,
          input.inventoryLoading,
        );
        const lastCheck = scopeState ?? input.updateCheckState ?? null;
        return {
          project: activeProject,
          root: activeProject.root,
          canonicalPath: projectCanonicalPath(activeProject.root),
          lockLabelKey: lock.labelKey,
          lockTone: lock.tone,
          lastCheckAt: lastCheck ? lastCheck.lastAttemptAt : null,
        };
      })()
    : null;
  const updateDialog = input.updateMode
    ? selectUpdateDialog({
        mode: input.updateMode,
        skills,
        agents: input.snapshot?.agents ?? [],
        summary: input.updateMode === "all" ? updateAllSummary : updateSummary,
        singleName: input.updateSkillName,
      })
    : null;

  return {
    ...inventory,
    scopeProjects,
    activeProject,
    activeProjectUnavailable,
    projectHeader,
    scopeError,
    visibleSkills,
    listSummary,
    sourceLinks: filtered.sourceLinks,
    statusCounts,
    availableDiscoveryCount,
    discoverySource,
    selectedSkill,
    updateDialog,
    updateAllCount: updateAllSummary.candidates.length,
    lastCheck,
  };
}

export function buildWorkspaceView(input: WorkspaceViewInput): WorkspaceView {
  const inventory = projectInventory(input.snapshot, input.updateReport);
  return projectWorkspace(
    input,
    inventory,
    projectFiltered(inventory, input.filters, input.sort),
  );
}

/** Each App owns one selector; UI changes reuse the inventory and filtered lists. */
export function createWorkspaceViewSelector() {
  let snapshot: InventorySnapshot | undefined;
  let updateReport: UpdateCheckReport | null = null;
  let inventory: InventoryProjection | undefined;
  let filteredInventory: InventoryProjection | undefined;
  let query = "";
  let source = "";
  let agent = "";
  let status = "";
  let sort: SortKey | undefined;
  let filtered: FilteredProjection | undefined;

  return (input: WorkspaceViewInput): WorkspaceView => {
    const report = input.updateReport ?? null;
    if (!inventory || snapshot !== input.snapshot || updateReport !== report) {
      inventory = projectInventory(input.snapshot, report);
      snapshot = input.snapshot;
      updateReport = report;
    }
    if (
      !filtered ||
      filteredInventory !== inventory ||
      query !== input.filters.query ||
      source !== input.filters.source ||
      agent !== input.filters.agent ||
      status !== input.filters.status ||
      sort !== input.sort
    ) {
      filtered = projectFiltered(inventory, input.filters, input.sort);
      filteredInventory = inventory;
      query = input.filters.query;
      source = input.filters.source;
      agent = input.filters.agent;
      status = input.filters.status;
      sort = input.sort;
    }
    return projectWorkspace(input, inventory, filtered);
  };
}
