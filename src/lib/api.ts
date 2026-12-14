import type { PluginContext, PluginHost, PluginRequest, PluginPreview, PluginOutcome, PluginPageState, PluginDetails } from "./native-plugins";
import type { AgentView, PluginComponents, McpPage, McpRequest, McpPreview, McpOutcome, McpRuntimeAction, McpRuntimeResult } from "./agents";
import type { PackListing, PackDetail, PackPreview, LocalPack } from "./expert-packs";
import type { SkillsShCoordinate, SkillsShListing, SkillsShSnapshot, SkillsShView } from "./skills-sh";
import type { ClawHubCoordinate, ClawHubDetail, ClawHubInstallPreview, ClawHubListing, ClawHubSearch, ClawHubSort, ClawHubVersionFiles } from "./clawhub";
import type { MarketplaceCoordinate, MarketplaceListing, MarketplaceDetail, MarketplaceCli, MarketplacePreview, MarketplaceSort, MarketplaceCategory, MarketplaceApiKeyFilter, MarketplaceFiles } from "./marketplace";
import type { BatchRequest, BatchPreview, BatchConfirmation, StaleRecord } from "./batch";
import type { CliCommandRequest, CliCommandPreview, CliCommandRecord } from "./cli-commands";
import type {
  DiscoveryId,
  DiscoveryState,
  DiscoveryProgress,
} from "./discovery";
import { Channel, invoke } from "@tauri-apps/api/core";
import i18n from "../i18n";
import type {
  ActiveMutationInfo,
  AppDataKind,
  AttachResult,
  CancelAck,
  DetachResult,
  EnvReport,
  GitHubSettingsStatus,
  GitHubAuthTestResult,
  ExtraAgent,
  ExtraAgentInput,
  InstallRequest,
  InventorySnapshot,
  ProjectEntry,
  RelocateProjectResult,
  ForgetProjectResult,
  ProjectList,
  RemoveExtraAgentResult,
  ScopeId,
  SkillDetail,
  SkillDirListing,
  SkillFileContent,
  TaskEvent,
  UpdateCheckResponse,
  UpdateCheckState,
  UpdateChangePreview,
  SkillAutoUpdateState,
  SkillAutoUpdateRunResult,
  SkillAutoUpdateEligibility,
  AppError,
} from "./types";
import { GLOBAL_SCOPE } from "./types";
import type { AppUpdateSnapshot } from "./app-update";

/** Every IPC command the frontend may invoke. */
export const API_COMMANDS = {
  nativePluginComponents: "native_plugin_components",
  listAgentViews: "list_agent_views",
  readMcp: "read_mcp",
  prepareMcp: "prepare_mcp",
  executeMcp: "execute_mcp",
  parseMcpImport: "parse_mcp_import",
  cancelMcpAction: "cancel_mcp_action",
  runMcpAction: "run_mcp_action",
  readNativePlugins: "read_native_plugins",
  prepareNativePlugin: "prepare_native_plugin",
  executeNativePlugin: "execute_native_plugin",
  nativePluginDetails: "native_plugin_details",
  verifyNativePluginHost: "verify_native_plugin_host",
  listSkillsSh: "list_skills_sh",
  getSkillsShSnapshot: "get_skills_sh_snapshot",
  listClawhubSkills: "list_clawhub_skills",
  searchClawhubSkills: "search_clawhub_skills",
  getClawhubSkillDetail: "get_clawhub_skill_detail",
  listClawhubVersionFiles: "list_clawhub_version_files",
  readClawhubVersionFile: "read_clawhub_version_file",
  prepareClawhubInstall: "prepare_clawhub_install",
  startClawhubInstall: "start_clawhub_install",
  listExpertPacks: "list_expert_packs",
  getExpertPack: "get_expert_pack",
  listLocalPacks: "list_local_packs",
  preparePackInstall: "prepare_pack_install",
  startPackInstall: "start_pack_install",
  forgetExpertPack: "forget_expert_pack",
  listMarketplaceSkills: "list_marketplace_skills",
  listMarketplaceCategories: "list_marketplace_categories",
  getMarketplaceSkill: "get_marketplace_skill",
  listMarketplaceFiles: "list_marketplace_files",
  readMarketplaceFile: "read_marketplace_file",
  getMarketplaceCli: "get_marketplace_cli",
  prepareMarketplaceInstall: "prepare_marketplace_install",
  startMarketplaceInstall: "start_marketplace_install",
  getAppUpdateState: "get_app_update_state",
  checkAppUpdate: "check_app_update",
  startAppUpdate: "start_app_update",
  getDiscoveryState: "get_discovery_state",
  startDiscoveryScan: "start_discovery_scan",
  acknowledgeDiscoveries: "acknowledge_discoveries",
  setDiscoveryIgnored: "set_discovery_ignored",
  invalidateDiscoverySource: "invalidate_discovery_source",
  getEnvironment: "get_environment",
  getCliCommands: "get_cli_commands",
  previewCliCommands: "preview_cli_commands",
  getGitHubSettings: "get_github_settings",
  saveGitHubToken: "save_github_token",
  clearGitHubToken: "clear_github_token",
  testGitHubAuth: "test_github_auth",
  listProjects: "list_projects",
  addProject: "add_project",
  relocateProject: "relocate_project",
  forgetProject: "forget_project",
  setActiveScope: "set_active_scope",
  getInventory: "get_inventory",
  getSkillDetail: "get_skill_detail",
  openSkillFolder: "open_skill_folder",
  listSkillDir: "list_skill_dir",
  readSkillFile: "read_skill_file",
  openSkillFile: "open_skill_file",
  openExternalUrl: "open_external_url",
  startPreview: "start_preview",
  cancelTask: "cancel_task",
  getActiveMutation: "get_active_mutation",
  dismissInterruptedMutation: "dismiss_interrupted_mutation",
  quitApp: "quit_app",
  startInstall: "start_install",
  checkUpdates: "check_updates",
  getUpdateCheckState: "get_update_check_state",
  getUpdateCheckStates: "get_update_check_states",
  startUpdate: "start_update",
  previewUpdateChanges: "preview_update_changes",
  getSkillAutoUpdateState: "get_skill_auto_update_state",
  setSkillAutoUpdate: "set_skill_auto_update",
  getSkillAutoUpdateEligibility: "get_skill_auto_update_eligibility",
  startSkillAutoUpdate: "start_skill_auto_update",
  listStaleRecords: "list_stale_records",
  previewBatch: "preview_batch",
  refreshBatchPreview: "refresh_batch_preview",
  startBatch: "start_batch",
  detachAgent: "detach_agent",
  attachAgent: "attach_agent",
  addExtraAgent: "add_extra_agent",
  updateExtraAgent: "update_extra_agent",
  removeExtraAgent: "remove_extra_agent",
  startUninstall: "start_uninstall",
  revealAppData: "reveal_app_data",
  getAppData: "get_app_data",
  saveDataPreferences: "save_data_preferences",
  getLocale: "get_locale",
  setLocale: "set_locale",
  previewAppDataCleanup: "preview_app_data_cleanup",
  cleanAppData: "clean_app_data",
  revealBackup: "reveal_backup",
} as const;

export type ApiCommand = (typeof API_COMMANDS)[keyof typeof API_COMMANDS];

export const listAgentViews = () => invoke<AgentView[]>(API_COMMANDS.listAgentViews);
export const readMcp = (host: PluginHost, context: PluginContext) => invoke<McpPage>(API_COMMANDS.readMcp, { host, context });
export const prepareMcp = (request: McpRequest) => invoke<McpPreview>(API_COMMANDS.prepareMcp, { request });
export const executeMcp = (token: string) => invoke<McpOutcome>(API_COMMANDS.executeMcp, { token });
export const parseMcpImport = (host: PluginHost, text: string) => invoke<[string, Record<string, unknown>][]>(API_COMMANDS.parseMcpImport, { host, text });
export const runMcpAction = (host: PluginHost, context: PluginContext, name: string, fingerprint: string, action: McpRuntimeAction) => invoke<McpRuntimeResult>(API_COMMANDS.runMcpAction, { host, context, name, fingerprint, action });

/**
 * The single IPC gateway. Components never call `invoke` directly; keeping the
 * command surface here makes the frontend/Rust contract auditable.
 */
export function getEnvironment(refresh = false): Promise<EnvReport> {
  return invoke<EnvReport>(API_COMMANDS.getEnvironment, { refresh });
}

export function getCliCommands(): Promise<CliCommandRecord[]> {
  return invoke<CliCommandRecord[]>(API_COMMANDS.getCliCommands);
}

export function getAppUpdateState(): Promise<AppUpdateSnapshot> {
  return invoke<AppUpdateSnapshot>(API_COMMANDS.getAppUpdateState);
}

export function checkAppUpdate(): Promise<AppUpdateSnapshot> {
  return invoke<AppUpdateSnapshot>(API_COMMANDS.checkAppUpdate);
}

export function startAppUpdate(): Promise<AppUpdateSnapshot> {
  return invoke<AppUpdateSnapshot>(API_COMMANDS.startAppUpdate);
}
export function previewCliCommands(scope: ScopeId, request: CliCommandRequest): Promise<CliCommandPreview> {
  return invoke<CliCommandPreview>(API_COMMANDS.previewCliCommands, { scope, request });
}

export function getGitHubSettings(): Promise<GitHubSettingsStatus> {
  return invoke<GitHubSettingsStatus>(API_COMMANDS.getGitHubSettings);
}

export function saveGitHubToken(token: string): Promise<GitHubSettingsStatus> {
  return invoke<GitHubSettingsStatus>(API_COMMANDS.saveGitHubToken, { token });
}

export function clearGitHubToken(): Promise<GitHubSettingsStatus> {
  return invoke<GitHubSettingsStatus>(API_COMMANDS.clearGitHubToken);
}

export function testGitHubAuth(): Promise<GitHubAuthTestResult> {
  return invoke<GitHubAuthTestResult>(API_COMMANDS.testGitHubAuth);
}

/** App-registered projects plus the restored active scope. */
export function listProjects(): Promise<ProjectList> {
  return invoke<ProjectList>(API_COMMANDS.listProjects);
}

/** Register a project root and activate it. Nothing is created on disk. */
export function addProject(root: string): Promise<ProjectEntry> {
  return invoke<ProjectEntry>(API_COMMANDS.addProject, { root });
}

/** Point an existing project at a new root, keeping its id. */
export function relocateProject(
  id: string,
  root: string,
): Promise<RelocateProjectResult> {
  return invoke<RelocateProjectResult>(API_COMMANDS.relocateProject, {
    id,
    root,
  });
}

/** Remove the registry entry and its check state; never deletes files. */
export function forgetProject(id: string): Promise<ForgetProjectResult> {
  return invoke<ForgetProjectResult>(API_COMMANDS.forgetProject, { id });
}

/** Persist the active scope (and refresh the project's lastOpenedAt). */
export function setActiveScope(scope: ScopeId): Promise<void> {
  return invoke<void>(API_COMMANDS.setActiveScope, { scope });
}

export function getInventory(
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<InventorySnapshot> {
  return invoke<InventorySnapshot>(API_COMMANDS.getInventory, { scope });
}

/** Detail is fetched on demand; the frontend only sends the inventory id. */
export function getSkillDetail(
  skillId: string,
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<SkillDetail> {
  return invoke<SkillDetail>(API_COMMANDS.getSkillDetail, { skillId, scope });
}

/** Rust resolves and guards the folder; no path crosses the IPC boundary. */
export function openSkillFolder(
  skillId: string,
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<void> {
  return invoke<void>(API_COMMANDS.openSkillFolder, { skillId, scope });
}

/** Lazy directory listing; `path` is relative to the server-resolved skill root. */
export function listSkillDir(
  skillId: string,
  path = "",
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<SkillDirListing> {
  return invoke<SkillDirListing>(API_COMMANDS.listSkillDir, {
    skillId,
    path,
    scope,
  });
}

/** Read one skill file; oversized and binary files are values, not errors. */
export function readSkillFile(
  skillId: string,
  path: string,
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<SkillFileContent> {
  return invoke<SkillFileContent>(API_COMMANDS.readSkillFile, {
    skillId,
    path,
    scope,
  });
}

/** Open one file inside the skill with the system default application. */
export function openSkillFile(
  skillId: string,
  path: string,
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<void> {
  return invoke<void>(API_COMMANDS.openSkillFile, { skillId, path, scope });
}

/**
 * External links are https-only. Rust re-validates the scheme and host, and no
 * opener permission is exposed to the frontend: the only URL path is this
 * typed command.
 */
export function openExternalUrl(url: string): Promise<void> {
  if (!/^https:\/\//i.test(url)) {
    return Promise.reject(
      new Error(i18n.t("httpsOnly", { ns: "app" })),
    );
  }
  return invoke<void>(API_COMMANDS.openExternalUrl, { url });
}

function invokeTask(
  command: ApiCommand,
  args: Record<string, unknown>,
  onEvent: (event: TaskEvent) => void,
): Promise<string> {
  const channel = new Channel<TaskEvent>();
  channel.onmessage = onEvent;
  return invoke<string>(command, { ...args, onEvent: channel });
}

/**
 * Start a read-only preview task. Events are ordered per task through a
 * dedicated channel; invalid sources reject before a task exists.
 */
export function startPreview(
  source: string,
  onEvent: (event: TaskEvent) => void,
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<string> {
  return invokeTask(API_COMMANDS.startPreview, { source, scope }, onEvent);
}

export function cancelTask(taskId: string): Promise<CancelAck> {
  return invoke<CancelAck>(API_COMMANDS.cancelTask, { taskId });
}

/** The single in-flight mutation; `null` means closing the window is safe. */
export function getActiveMutation(): Promise<ActiveMutationInfo | null> {
  return invoke<ActiveMutationInfo | null>(API_COMMANDS.getActiveMutation);
}

/** Acknowledge the startup interruption warning; snapshots are retained. */
export function dismissInterruptedMutation(): Promise<void> {
  return invoke<void>(API_COMMANDS.dismissInterruptedMutation);
}

/**
 * Confirmed exit: Rust keeps the interruption marker, kills the CLI process
 * group even in the sealed write phase, waits briefly, then exits.
 */
export function quitApp(): Promise<void> {
  return invoke<void>(API_COMMANDS.quitApp);
}

/**
 * Start a serialized install mutation. Rust re-validates the source, skills,
 * and agent ids, rejects conflicts, snapshots the lock, and appends `-a
 * universal`; the frontend never supplies argv, paths, or env.
 */
export function startInstall(
  request: InstallRequest,
  onEvent: (event: TaskEvent) => void,
  scope: ScopeId,
  commandPreviewId?: string,
): Promise<string> {
  return invokeTask(
    API_COMMANDS.startInstall,
    { request, commandPreviewId, scope },
    onEvent,
  );
}

/**
 * Read-only update check. Rust reads the lock and GitHub trees directly; the
 * skills CLI is never spawned for checking. Runs automatically at launch and
 * every six hours while the app is open, and by explicit user actions.
 */
export function checkUpdates(
  skillIds?: string[],
  scope: ScopeId = GLOBAL_SCOPE,
  checkRevision?: string,
): Promise<UpdateCheckResponse> {
  return invoke<UpdateCheckResponse>(API_COMMANDS.checkUpdates, {
    skillIds: skillIds ?? null,
    scope,
    ...(checkRevision === undefined ? {} : { checkRevision }),
  });
}

/** Persisted summary of the last full check, for the pre-check header state. */
export function getUpdateCheckState(
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<UpdateCheckState | null> {
  return invoke<UpdateCheckState | null>(API_COMMANDS.getUpdateCheckState, {
    scope,
  });
}

/** Every scope's persisted summary, in one file read. */
export function getUpdateCheckStates(): Promise<
  Record<string, UpdateCheckState>
> {
  return invoke<Record<string, UpdateCheckState>>(
    API_COMMANDS.getUpdateCheckStates,
  );
}

/**
 * Start a serialized update task. The frontend only sends update-candidate
 * skill ids; Rust re-validates, backs up, rebuilds `skills add`, verifies and
 * refreshes the baseline. No `skills update` / `skills check` is ever spawned.
 */
export function startUpdate(
  skillIds: string[],
  onEvent: (event: TaskEvent) => void,
  scope: ScopeId,
  commandPreviewId?: string,
  changePreviewId?: string,
): Promise<string> {
  return invokeTask(
    API_COMMANDS.startUpdate,
    { skillIds, commandPreviewId, changePreviewId, scope },
    onEvent,
  );
}

/**
 * Prepare the confirmed target content for the single-Skill update entry and
 * return a local→target diff. Never writes to the installed skill.
 */
export function previewUpdateChanges(
  scope: ScopeId,
  skillId: string,
  commandPreviewId: string,
): Promise<UpdateChangePreview> {
  return invoke<UpdateChangePreview>(API_COMMANDS.previewUpdateChanges, {
    scope,
    skillId,
    commandPreviewId,
  });
}

/** Enabled Skill auto-update policies and the last run summary. */
export function getSkillAutoUpdateState(
  scope: ScopeId = GLOBAL_SCOPE,
): Promise<SkillAutoUpdateState> {
  return invoke<SkillAutoUpdateState>(API_COMMANDS.getSkillAutoUpdateState, {
    scope,
  });
}

/** Enable or disable one Skill's auto-update policy. */
export function setSkillAutoUpdate(
  scope: ScopeId,
  skillId: string,
  enabled: boolean,
): Promise<SkillAutoUpdateState> {
  return invoke<SkillAutoUpdateState>(API_COMMANDS.setSkillAutoUpdate, {
    scope,
    skillId,
    enabled,
  });
}

/** Permanent eligibility and current policy state for the detail toggle. */
export function getSkillAutoUpdateEligibility(
  scope: ScopeId,
  skillId: string,
): Promise<SkillAutoUpdateEligibility> {
  return invoke<SkillAutoUpdateEligibility>(
    API_COMMANDS.getSkillAutoUpdateEligibility,
    { scope, skillId },
  );
}

/**
 * Run the unattended update pass for the given automatic-check candidates.
 * The backend executes one strict pinned update at a time and records the
 * summary; `null` means the pass was deferred before any write.
 */
export function startSkillAutoUpdate(
  scope: ScopeId,
  skillIds: string[],
): Promise<SkillAutoUpdateRunResult | null> {
  return invoke<SkillAutoUpdateRunResult | null>(
    API_COMMANDS.startSkillAutoUpdate,
    { scope, skillIds },
  );
}

/**
 * Detach one agent's attachment natively (no CLI). Rust re-validates the
 * managed/canonical condition, rejects universal/native/broken rows, scans
 * copy dependencies by realpath and backs up copy attachments before deletion.
 */
export function detachAgent(
  skillId: string,
  agentId: string,
  scope: ScopeId,
): Promise<DetachResult> {
  return invoke<DetachResult>(API_COMMANDS.detachAgent, {
    skillId,
    agentId,
    scope,
  });
}

/**
 * Attach one more agent to an already-installed managed skill. Rust re-checks
 * the managed/canonical condition, rejects universal/broken/occupied targets
 * and creates a symlink into the agent's skills directory. No CLI is spawned.
 */
export function attachAgent(
  skillId: string,
  agentId: string,
  scope: ScopeId,
): Promise<AttachResult> {
  return invoke<AttachResult>(API_COMMANDS.attachAgent, {
    skillId,
    agentId,
    scope,
  });
}

/** Persist a user-defined extra agent in the app-data `agents.json`. */
export function addExtraAgent(agent: ExtraAgentInput): Promise<ExtraAgent> {
  return invoke<ExtraAgent>(API_COMMANDS.addExtraAgent, { agent });
}

/**
 * Change or clear one extra agent's project skills directory. The backend
 * rejects the change while registered projects may still hold mounts.
 */
export function updateExtraAgent(
  agentId: string,
  projectSkillsDir: string | null,
): Promise<ExtraAgent> {
  return invoke<ExtraAgent>(API_COMMANDS.updateExtraAgent, {
    agentId,
    projectSkillsDir,
  });
}

/** Detach its skills first, then remove one user-defined extra agent. */
export function removeExtraAgent(
  agentId: string,
): Promise<RemoveExtraAgentResult> {
  return invoke<RemoveExtraAgentResult>(API_COMMANDS.removeExtraAgent, {
    agentId,
  });
}

/**
 * Start a serialized uninstall. Rust re-validates that the skill is managed or
 * copy-only, rejects cross-agent copy dependencies, backs up first, runs
 * `skills remove -g -s <name> -y` (never `-a` / `--all`) and verifies that the
 * canonical folder, every attachment and the lock key are gone.
 */
export function startUninstall(
  skillId: string,
  onEvent: (event: TaskEvent) => void,
  scope: ScopeId,
  commandPreviewId?: string,
): Promise<string> {
  return invokeTask(
    API_COMMANDS.startUninstall,
    { skillId, commandPreviewId, scope },
    onEvent,
  );
}

/** Open a fixed app-data directory; the frontend never supplies a path. */
export function revealAppData(kind: AppDataKind): Promise<void> {
  return invoke<void>(API_COMMANDS.revealAppData, { kind });
}

export function getAppData(): Promise<import("./types").AppDataReport> {
  return invoke(API_COMMANDS.getAppData);
}
export function saveDataPreferences(preferences: import("./types").DataPreferences): Promise<import("./types").DataPreferences> {
  return invoke(API_COMMANDS.saveDataPreferences, { preferences });
}

export function getLocale(): Promise<import("./types").LocaleState> {
  return invoke(API_COMMANDS.getLocale);
}

/** `null` returns the app to following the system language. */
export function setLocale(preference: import("./types").SupportedLocale | null): Promise<import("./types").LocaleState> {
  return invoke(API_COMMANDS.setLocale, { preference });
}
export function previewAppDataCleanup(selection: import("./types").AppDataSelection): Promise<import("./types").AppDataPreview> {
  return invoke(API_COMMANDS.previewAppDataCleanup, { selection });
}
export function cleanAppData(previewId: string): Promise<import("./types").AppDataCleanupResult> {
  return invoke(API_COMMANDS.cleanAppData, { previewId });
}
export function revealBackup(id: string): Promise<void> {
  return invoke(API_COMMANDS.revealBackup, { id });
}

/** Extract a human-readable message from an unknown rejection without inventing a fallback. */
export function errorMessage(error: unknown): string | null {
  if (!error) return null;
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && typeof (error as { message?: unknown }).message === "string") {
    return (error as { message: string }).message;
  }
  return null;
}

/** Normalize a rejected Tauri command into the shared `AppError` shape. */
export function asAppError(error: unknown): AppError | null {
  if (!error) return null;
  if (error instanceof Error) {
    return { message: error.message, retryable: false };
  }
  if (typeof error === "string") {
    return { message: error, retryable: false };
  }
  if (typeof error === "object") {
    const candidate = error as {
      code?: unknown;
      message?: unknown;
      detail?: unknown;
      hint?: unknown;
      retryAfterSeconds?: unknown;
      retryable?: unknown;
    };
    if (typeof candidate.message === "string") {
      return {
        code: typeof candidate.code === "string" ? candidate.code : undefined,
        message: candidate.message,
        detail:
          typeof candidate.detail === "string" ? candidate.detail : undefined,
        hint: typeof candidate.hint === "string" ? candidate.hint : undefined,
        retryAfterSeconds:
          typeof candidate.retryAfterSeconds === "number"
            ? candidate.retryAfterSeconds
            : undefined,
        retryable:
          typeof candidate.retryable === "boolean"
            ? candidate.retryable
            : false,
      };
    }
  }
  return { message: i18n.t("unknownError", { ns: "app" }), retryable: false };
}

/** A client-side fallback with no invented backend code. */
export function fallbackError(message: string): AppError {
  return { message, retryable: false };
}

/** The lock-family errors drive the full-screen lock recovery path. */
export function isLockError(error: AppError | null | undefined): boolean {
  return error?.code?.startsWith("lock.") ?? false;
}

export function getDiscoveryState(): Promise<DiscoveryState> {
  return invoke<DiscoveryState>(API_COMMANDS.getDiscoveryState);
}
export function startDiscoveryScan(manual = false): Promise<DiscoveryProgress> {
  return invoke<DiscoveryProgress>(API_COMMANDS.startDiscoveryScan, { manual });
}
export function acknowledgeDiscoveries(ids?: DiscoveryId[]): Promise<void> {
  return invoke<void>(API_COMMANDS.acknowledgeDiscoveries, {
    ids: ids ?? null,
  });
}
export function setDiscoveryIgnored(
  id: DiscoveryId,
  ignored: boolean,
): Promise<void> {
  return invoke<void>(API_COMMANDS.setDiscoveryIgnored, { id, ignored });
}
export function invalidateDiscoverySource(source: string): Promise<void> {
  return invoke<void>(API_COMMANDS.invalidateDiscoverySource, { source });
}

export function previewBatch(
  scope: ScopeId,
  request: BatchRequest,
): Promise<BatchPreview> {
  return invoke<BatchPreview>(API_COMMANDS.previewBatch, { scope, request });
}

export function refreshBatchPreview(previewId: string): Promise<BatchPreview> {
  return invoke<BatchPreview>(API_COMMANDS.refreshBatchPreview, { previewId });
}

export function startBatch(
  scope: ScopeId,
  confirmation: BatchConfirmation,
  onEvent: (event: TaskEvent) => void,
): Promise<string> {
  return invokeTask(API_COMMANDS.startBatch, { scope, confirmation }, onEvent);
}

export function listStaleRecords(scope: ScopeId): Promise<StaleRecord[]> {
  return invoke<StaleRecord[]>(API_COMMANDS.listStaleRecords, { scope });
}

export function listMarketplaceCategories(): Promise<MarketplaceCategory[]> { return invoke(API_COMMANDS.listMarketplaceCategories); }
export function listSkillsSh(keyword: string, view: SkillsShView, page: number): Promise<SkillsShListing> {
  return invoke(API_COMMANDS.listSkillsSh, { keyword, view, page });
}
export function getSkillsShSnapshot(coordinate: SkillsShCoordinate): Promise<SkillsShSnapshot> {
  return invoke(API_COMMANDS.getSkillsShSnapshot, { coordinate });
}
export function listClawhubSkills(sort: ClawHubSort, cursor: string | null): Promise<ClawHubListing> {
  return invoke(API_COMMANDS.listClawhubSkills, { sort, cursor });
}
export function searchClawhubSkills(query: string): Promise<ClawHubSearch> {
  return invoke(API_COMMANDS.searchClawhubSkills, { query });
}
export function getClawhubSkillDetail(coordinate: ClawHubCoordinate): Promise<ClawHubDetail> {
  return invoke(API_COMMANDS.getClawhubSkillDetail, { coordinate });
}
export function listClawhubVersionFiles(coordinate: ClawHubCoordinate, version: string): Promise<ClawHubVersionFiles> {
  return invoke(API_COMMANDS.listClawhubVersionFiles, { coordinate, version });
}
export function readClawhubVersionFile(coordinate: ClawHubCoordinate, version: string, path: string): Promise<SkillFileContent> {
  return invoke(API_COMMANDS.readClawhubVersionFile, { coordinate, version, path });
}
export function prepareClawhubInstall(scope: ScopeId, coordinate: ClawHubCoordinate, agents: string[]): Promise<ClawHubInstallPreview> {
  return invoke(API_COMMANDS.prepareClawhubInstall, { scope, coordinate, agents });
}
export function startClawhubInstall(scope: ScopeId, previewId: string, onEvent: (event: TaskEvent) => void): Promise<string> {
  return invokeTask(API_COMMANDS.startClawhubInstall, { scope, previewId }, onEvent);
}
export function listMarketplaceSkills(keyword: string, page: number, sort: MarketplaceSort, category: string, apiKey: MarketplaceApiKeyFilter): Promise<MarketplaceListing> { return invoke(API_COMMANDS.listMarketplaceSkills, { keyword, page, sort, category, apiKey }); }
export function getMarketplaceSkill(coordinate: MarketplaceCoordinate): Promise<MarketplaceDetail> { return invoke(API_COMMANDS.getMarketplaceSkill, { coordinate }); }
export function listMarketplaceFiles(coordinate: MarketplaceCoordinate, version: string): Promise<MarketplaceFiles> {
  return invoke(API_COMMANDS.listMarketplaceFiles, { coordinate, version });
}
export function readMarketplaceFile(coordinate: MarketplaceCoordinate, version: string, path: string): Promise<SkillFileContent> {
  return invoke(API_COMMANDS.readMarketplaceFile, { coordinate, version, path });
}
export function getMarketplaceCli(): Promise<MarketplaceCli> { return invoke(API_COMMANDS.getMarketplaceCli); }
export function prepareMarketplaceInstall(scope: ScopeId, coordinate: MarketplaceCoordinate, agents: string[]): Promise<MarketplacePreview> { return invoke(API_COMMANDS.prepareMarketplaceInstall, { scope, coordinate, agents }); }
export function startMarketplaceInstall(scope: ScopeId, previewId: string, onEvent: (event: TaskEvent) => void): Promise<string> {
  return invokeTask(API_COMMANDS.startMarketplaceInstall, { scope, previewId }, onEvent);
}

export function listExpertPacks(keyword: string, page: number): Promise<PackListing> { return invoke(API_COMMANDS.listExpertPacks, { keyword, page }); }
export function getExpertPack(slug: string): Promise<PackDetail> { return invoke(API_COMMANDS.getExpertPack, { slug }); }
export function listLocalPacks(scope: ScopeId): Promise<LocalPack[]> { return invoke(API_COMMANDS.listLocalPacks, { scope }); }
export function preparePackInstall(scope: ScopeId, slug: string, agents: string[]): Promise<PackPreview> { return invoke(API_COMMANDS.preparePackInstall, { scope, slug, agents }); }
export function forgetExpertPack(scope: ScopeId, slug: string): Promise<void> { return invoke(API_COMMANDS.forgetExpertPack, { scope, slug }); }
export function startPackInstall(scope: ScopeId, previewId: string, onEvent: (event: TaskEvent) => void): Promise<string> {
  return invokeTask(API_COMMANDS.startPackInstall, { scope, previewId }, onEvent);
}

export function readNativePlugins(host: PluginHost, context?: PluginContext): Promise<PluginPageState> { return invoke(API_COMMANDS.readNativePlugins, { host, context }); }
export function prepareNativePlugin(request: PluginRequest): Promise<PluginPreview> { return invoke(API_COMMANDS.prepareNativePlugin, { request }); }
export function executeNativePlugin(token: string): Promise<PluginOutcome> { return invoke(API_COMMANDS.executeNativePlugin, { token }); }
export function nativePluginDetails(host: PluginHost, id: string, context?: PluginContext): Promise<PluginDetails> { return invoke(API_COMMANDS.nativePluginDetails, { host, id, context }); }
export function verifyNativePluginHost(host: PluginHost): Promise<PluginPageState> { return invoke(API_COMMANDS.verifyNativePluginHost, { host }); }

export const nativePluginComponents = (host: PluginHost, context: PluginContext) => invoke<PluginComponents[]>(API_COMMANDS.nativePluginComponents, { host, context });

export const cancelMcpAction = (host: PluginHost, context: PluginContext) => invoke<void>(API_COMMANDS.cancelMcpAction, { host, context });
