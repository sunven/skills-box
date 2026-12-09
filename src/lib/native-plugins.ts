import type { LeafKeys } from "../i18n/catalog";
import type { plugin } from "../i18n/locales/zh-CN/plugin";
import type { ScopeId } from "./types";
export type PluginHost = "codex" | "claude";
export type PluginAction =
  | "add_market"
  | "sync_market"
  | "remove_market"
  | "install"
  | "enable"
  | "disable"
  | "update"
  | "reinstall"
  | "uninstall";
export const pluginActionLabels = {
  add_market: "action.add_market",
  sync_market: "action.sync_market",
  remove_market: "action.remove_market",
  install: "action.install",
  enable: "action.enable",
  disable: "action.disable",
  update: "action.update",
  reinstall: "action.reinstall",
  uninstall: "action.uninstall",
} as const satisfies Record<PluginAction, LeafKeys<typeof plugin>>;
export const pluginHostLabels = {
  codex: "host.codex",
  claude: "host.claude",
} as const satisfies Record<PluginHost, LeafKeys<typeof plugin>>;
export type PluginLayer = "user" | "project" | "local";
export interface PluginContext {
  scope: ScopeId;
  layer: PluginLayer;
}
export interface ResolvedPluginContext extends PluginContext {
  projectRoot: string | null;
  projectName: string | null;
  revision: string | null;
}
export const globalPluginContext: PluginContext = {
  scope: "global",
  layer: "user",
};
export const pluginLayerKeys = {
  user: "layer.user",
  project: "layer.project",
  local: "layer.local",
} as const satisfies Record<PluginLayer, LeafKeys<typeof plugin>>;
/**
 * Split so the caller translates the layer at render time. Without a project
 * name the label is the global layer alone, matching the old single string.
 */
export function pluginContextLabelParts(context?: ResolvedPluginContext) {
  return context?.projectName
    ? { projectName: context.projectName, layerKey: pluginLayerKeys[context.layer] }
    : { projectName: null, layerKey: pluginLayerKeys.user };
}
export interface PluginRequest {
  context: PluginContext;
  host: PluginHost;
  action: PluginAction;
  target: string;
  source: string;
  sourceKind: string;
  reference: string;
  sparsePaths: string[];
}
export interface PluginCapability {
  action: PluginAction;
  blockedReason: string | null;
}
export interface NativeMarket {
  name: string;
  sourceKind: string;
  source: string;
  root: string | null;
  reference: string | null;
  sparsePaths: string[];
  readOnlyReason: string | null;
  removeBlockedReason: string | null;
  syncBlockedReason: string | null;
  catalogError: string | null;
  affectedPlugins: string[];
  declarations: string[];
  declaredInTarget: boolean;
}
export interface NativeInstallation {
  scope: string;
  version: string | null;
  path: string | null;
  projectPath: string | null;
}
export interface NativePlugin {
  id: string;
  name: string;
  marketplace: string;
  description: string | null;
  version: string | null;
  installationState: "installed" | "absent" | "unconfirmed";
  installations: NativeInstallation[];
  userEnabled: boolean | null;
  selectedEnabled: boolean | null;
  installedInTarget: boolean;
  enabledSource: string | null;
  enabledOverridden: boolean;
  actionBlocks: Partial<Record<PluginAction, string>>;
  effectiveEnabled: boolean | null;
  source: unknown;
  localRoot: string | null;
  readOnlyReason: string | null;
  installBlockedReason: string | null;
}
export interface PluginSnapshot {
  context: ResolvedPluginContext;
  host: PluginHost;
  configRoot: string;
  executable: string;
  version: string;
  capabilities: PluginCapability[];
  markets: NativeMarket[];
  plugins: NativePlugin[];
  warnings: string[];
  fingerprint: string;
  sourceKinds: string[];
}
export interface PluginPreview {
  context: ResolvedPluginContext;
  token: string;
  request: PluginRequest;
  configRoot: string;
  version: string;
  command: string;
  consequences: string[];
  affectedPlugins: string[];
  fingerprint: string;
}
export interface PluginOutcome {
  status:
    | "succeeded"
    | "conflict"
    | "partial"
    | "failed"
    | "needs_host"
    | "unconfirmed";
  message: string;
  executed: boolean;
  commandSucceeded: boolean | null;
  verification: string;
  snapshot: PluginSnapshot | null;
  preview: PluginPreview;
}
export interface PluginOperationRecord {
  phase: "writing" | "verifying" | "finished" | "interrupted";
  preview: PluginPreview;
  outcome: PluginOutcome | null;
  message: string | null;
}
export interface PluginPageState {
  snapshot: PluginSnapshot | null;
  error: string | null;
  operation: PluginOperationRecord | null;
}
export interface PluginDetails {
  readme: string | null;
  manifest: Record<string, unknown>;
  components: Record<string, string[]>;
  messages: string[];
}
export const pluginQueryKey = (
  host: PluginHost,
  context: PluginContext = globalPluginContext,
  rootRevision = "",
) =>
  ["native-plugins", host, context.scope, context.layer, rootRevision] as const;
export const pluginRequest = (
  host: PluginHost,
  action: PluginAction,
  target = "",
): PluginRequest => ({
  context: globalPluginContext,
  host,
  action,
  target,
  source: "",
  sourceKind: "local",
  reference: "",
  sparsePaths: [],
});
export const pluginOutcomeLabels = {
  succeeded: "outcome.succeeded",
  conflict: "outcome.conflict",
  partial: "outcome.partial",
  failed: "outcome.failed",
  needs_host: "outcome.needs_host",
  unconfirmed: "outcome.unconfirmed",
} as const satisfies Record<
  PluginOutcome["status"],
  LeafKeys<typeof plugin>
>;
