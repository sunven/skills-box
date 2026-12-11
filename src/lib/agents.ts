import type {
  PluginHost,
  PluginLayer,
  PluginContext,
  ResolvedPluginContext,
} from "./native-plugins";
import type { BatchAction } from "./batch";

/**
 * Builtin compatibility entry for skills in the pre-canonical Codex directory
 * (~/.codex/skills). Modern Codex reads ~/.agents/skills, so new mounts must
 * not target this directory. It stays in the inventory and in removal flows so
 * existing links remain visible, detachable and covered by uninstall cleanup.
 */
export const LEGACY_COMPAT_AGENT_ID = "codex-legacy";

/** Actions that create new mounts. Removal actions keep the legacy target. */
export function hidesLegacyMountTargets(action: BatchAction): boolean {
  return (
    action === "attach" ||
    action === "restore" ||
    action === "copy_to_project" ||
    action === "copy_to_global"
  );
}

export function withoutLegacyTargets<T extends { id: string }>(
  targets: readonly T[],
): T[] {
  return targets.filter((target) => target.id !== LEGACY_COMPAT_AGENT_ID);
}

export function withoutLegacyIds(ids: readonly string[]): string[] {
  return ids.filter((id) => id !== LEGACY_COMPAT_AGENT_ID);
}

export interface AgentView {
  id: string;
  displayName: string;
  attachmentIds: string[];
  detected: boolean;
  nativeHost: PluginHost | null;
}
export interface McpEntry {
  sourceId?: string;
  name: string;
  layer: PluginLayer;
  path: string;
  definition: Record<string, unknown>;
  enabled: boolean | null;
  effective: boolean | null;
  effectiveDefinition?: Record<string, unknown> | null;
  readOnlyReason?: string | null;
}
export interface McpSnapshot {
  entries: McpEntry[];
  fingerprint: string;
  warnings: string[];
}
export interface McpPage {
  host: PluginHost;
  context: ResolvedPluginContext;
  snapshot: McpSnapshot;
  cliAvailable: boolean;
  cliError: string | null;
  operation: {
    phase: string;
    message: string;
    context: ResolvedPluginContext;
    canCancel?: boolean;
    inCurrentContext?: boolean;
  } | null;
}
export interface McpChange {
  name: string;
  layer: PluginLayer;
  definition: Record<string, unknown> | null;
  replace: boolean;
  enabled?: boolean | null;
}
export interface McpRequest {
  host: PluginHost;
  context: PluginContext;
  fingerprint: string;
  changes: McpChange[];
}
export interface McpPreview {
  token: string;
  context: ResolvedPluginContext;
  changes: {
    name: string;
    layer: PluginLayer;
    before: unknown;
    after: unknown;
    enabled: boolean | null;
  }[];
  paths: string[];
  consequences: string[];
}
export interface McpOutcome {
  status: string;
  message: string;
  snapshot: McpSnapshot | null;
  items: { name: string; layer: PluginLayer; status: string }[];
  backupDirectory: string;
}
export type McpRuntimeAction = "check" | "login" | "logout";
export interface McpRuntimeResult {
  name: string;
  status: string;
  message: string;
  checkedAt: number;
  fingerprint: string;
}
export const mcpQueryKey = (
  host: PluginHost,
  context: PluginContext,
  root = "",
) => ["mcp", host, context.scope, context.layer, root] as const;

export interface PluginComponents {
  pluginId: string;
  name: string;
  components: Record<string, string[]>;
  messages: string[];
  enabled: boolean | null;
  installations: import("./native-plugins").NativeInstallation[];
}
