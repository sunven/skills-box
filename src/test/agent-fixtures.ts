import type { FakeHandlers } from "./fake-backend";
import type { InventorySnapshot, ProjectEntry, ScopeId } from "../lib/types";
import type { McpPage, McpRequest } from "../lib/agents";
import type { PluginContext, PluginHost } from "../lib/native-plugins";

export function agentFake(
  inventory: (scope: ScopeId) => InventorySnapshot,
  projects: () => ProjectEntry[],
): Pick<
  FakeHandlers,
  | "list_agent_views"
  | "read_mcp"
  | "prepare_mcp"
  | "execute_mcp"
  | "parse_mcp_import"
  | "run_mcp_action"
  | "cancel_mcp_action"
> {
  const pages = new Map<string, McpPage>();
  const previews = new Map<string, McpRequest>();
  const disabledNames = new Map<string, boolean>();
  function page(host: PluginHost, context: PluginContext): McpPage {
    const key = `${host}:${context.scope}`;
    if (!pages.has(key)) {
      const project = projects().find(
        (p) => `project:${p.id}` === context.scope,
      );
      pages.set(key, {
        host,
        context: {
          ...context,
          projectRoot: project?.root ?? null,
          projectName: project?.displayName ?? null,
          revision: project?.checkRevision ?? null,
        },
        snapshot: { entries: [], fingerprint: "initial", warnings: [] },
        cliAvailable: true,
        cliError: null,
        operation: null,
      });
    }
    const current = structuredClone(pages.get(key)!);
    if (context.scope !== "global") {
      const global = page(host, { scope: "global", layer: "user" });
      current.snapshot.entries = [
        ...global.snapshot.entries,
        ...current.snapshot.entries.filter((e) => e.layer !== "user"),
      ];
      current.snapshot.fingerprint = `${global.snapshot.fingerprint}:${current.snapshot.fingerprint}`;
    }
    for (const entry of current.snapshot.entries) {
      entry.effective =
        [...current.snapshot.entries]
          .reverse()
          .find((e) => e.name === entry.name) === entry;
      if (host === "claude")
        entry.enabled = !disabledNames.get(`${key}:${entry.name}`);
    }
    return current;
  }
  return {
    list_agent_views: () =>
      inventory("global")
        .agents.filter((a) => a.id !== "codex-legacy")
        .map((a) => ({
          id: a.id,
          displayName: a.displayName,
          attachmentIds: a.id === "codex" ? ["codex", "codex-legacy"] : [a.id],
          detected: a.detected,
          nativeHost:
            a.id === "codex"
              ? "codex"
              : a.id === "claude-code"
                ? "claude"
                : null,
        })),
    read_mcp: ({ host, context }) => page(host, context),
    prepare_mcp: ({ request }) => {
      const current = page(request.host, request.context);
      if (request.fingerprint !== current.snapshot.fingerprint)
        throw "配置已变化，请重新读取。";
      const token = crypto.randomUUID();
      previews.set(token, request);
      return {
        token,
        context: current.context,
        paths: [`/fixture/${request.host}/config`],
        consequences: ["删除配置保留凭据。"],
        changes: request.changes.map((c) => ({
          name: c.name,
          layer: c.layer,
          before:
            current.snapshot.entries.find(
              (e) => e.name === c.name && e.layer === c.layer,
            )?.definition ?? null,
          after: c.definition,
          enabled: c.enabled ?? null,
        })),
      };
    },
    execute_mcp: ({ token }) => {
      const request = previews.get(token);
      if (!request) throw "预览已失效。";
      previews.delete(token);
      const current = page(request.host, request.context);
      for (const change of request.changes) {
        if (change.enabled !== undefined && change.enabled !== null) {
          if (request.host === "claude")
            disabledNames.set(
              `${request.host}:${request.context.scope}:${change.name}`,
              !change.enabled,
            );
          else {
            const existing = current.snapshot.entries.find(
              (e) => e.name === change.name && e.layer === change.layer,
            );
            if (existing) {
              existing.enabled = change.enabled;
              existing.definition.enabled = change.enabled;
            } else
              current.snapshot.entries.push({
                name: change.name,
                layer: change.layer,
                path: "/fixture/config",
                definition: { enabled: change.enabled },
                enabled: change.enabled,
                effective: true,
              });
          }
          continue;
        }
        current.snapshot.entries = current.snapshot.entries.filter(
          (e) => e.name !== change.name || e.layer !== change.layer,
        );
        if (change.definition)
          current.snapshot.entries.push({
            name: change.name,
            layer: change.layer,
            path: `/fixture/${request.host}/config`,
            definition: change.definition,
            enabled: true,
            effective: true,
          });
      }
      current.snapshot.fingerprint = token;
      const stored = structuredClone(current);
      if (request.context.scope !== "global")
        stored.snapshot.entries = stored.snapshot.entries.filter(
          (e) => e.layer !== "user",
        );
      pages.set(`${request.host}:${request.context.scope}`, stored);
      return {
        status: "succeeded",
        message: "配置已保存并核对。",
        snapshot: current.snapshot,
        items: request.changes.map((c) => ({
          name: c.name,
          layer: c.layer,
          status: "已完成并核对",
        })),
        backupDirectory: "/fixture/backups",
      };
    },
    parse_mcp_import: ({ host, text }) => {
      if (host === "claude") return Object.entries(JSON.parse(text).mcpServers);
      // The preview only accepts this fixture shape. Native TOML parsing is covered by Rust tests.
      return [
        ...text.matchAll(
          /\[mcp_servers\.([\w-]+)\]\s*command\s*=\s*"([^"]+)"/g,
        ),
      ].map((m) => [m[1], { command: m[2] }]);
    },
    cancel_mcp_action: () => {},
    run_mcp_action: ({ name, fingerprint }) => ({
      name,
      fingerprint,
      status: "checked",
      message: "已连接",
      checkedAt: Date.now(),
    }),
  };
}
