import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listAgentViews, nativePluginComponents } from "../lib/api";
import { useInventoryQuery } from "../hooks/use-inventory";
import type { AgentView, PluginComponents } from "../lib/agents";
import type { ScopeId, ProjectEntry } from "../lib/types";
import { AgentLogo } from "./agent-logo";
import { Button } from "./ui/button";
import { NativePluginsPage } from "./native-plugins-page";
import { AgentSkills } from "./agent-skills";
import { McpPage } from "./mcp-page";

export function PluginComponentRows({
  components,
  kind,
  onPlugin,
}: {
  components: PluginComponents[];
  kind: "Skills" | "MCP";
  onPlugin: (id: string) => void;
}) {
  return (
    <>
      {components.flatMap((plugin) =>
        plugin.messages.map((message) => (
          <p
            className="notice"
            role="status"
            key={`${plugin.pluginId}:${message}`}
          >
            {plugin.name} · {message}
          </p>
        )),
      )}
      {components.flatMap((plugin) =>
        (plugin.components[kind] ?? []).map((name) => (
          <article
            className="agent-resource"
            key={`${plugin.pluginId}:${name}`}
          >
            <div>
              <strong>{name}</strong>
              <p>
                Plugin · {plugin.name} ·{" "}
                {plugin.enabled === null
                  ? "启用状态未知"
                  : plugin.enabled
                    ? "已启用"
                    : "已禁用"}
              </p>
              <p>
                {plugin.installations
                  .map((i) => `${i.scope} ${i.projectPath ?? ""}`)
                  .join(" · ")}
              </p>
            </div>
            <Button
              variant="outline"
              size="sm"
              onClick={() => onPlugin(plugin.pluginId)}
            >
              管理所属插件
            </Button>
          </article>
        )),
      )}
    </>
  );
}

export function AgentsPage({
  scope,
  project,
  projects,
  disabled,
}: {
  scope: ScopeId;
  project?: ProjectEntry;
  projects: ProjectEntry[];
  disabled: boolean;
}) {
  const client = useQueryClient();
  const agents = useQuery({
    queryKey: ["agent-views"],
    queryFn: listAgentViews,
  });
  const inventory = useInventoryQuery(
    scope,
    scope === "global" || project?.available,
  );
  const [showAll, setShowAll] = useState(false);
  const [selectedId, setSelectedId] = useState("codex");
  const visible = (agents.data ?? []).filter(
    (a) =>
      showAll ||
      a.detected ||
      inventory.data?.skills.some((s) =>
        s.attachments.some((attachment) =>
          a.attachmentIds.includes(attachment.agentId),
        ),
      ),
  );
  const selected = visible.find((a) => a.id === selectedId) ?? visible[0];
  return (
    <main className="agents-page">
      <aside className="agents-sidebar">
        <div className="agent-list-head">
          <h1>Agents</h1>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              void client.invalidateQueries({ queryKey: ["agent-views"] });
              void client.invalidateQueries({ queryKey: ["inventory"] });
            }}
          >
            刷新
          </Button>
        </div>
        <label className="agent-show-all">
          <input
            type="checkbox"
            checked={showAll}
            onChange={(e) => setShowAll(e.target.checked)}
          />
          显示全部
        </label>
        {agents.isError && <p role="alert">Agent 列表读取失败</p>}
        {agents.isPending && <p role="status">正在读取 Agents…</p>}
        <nav aria-label="Agents">
          {visible.map((agent) => (
            <button
              key={agent.id}
              className="agent-choice"
              aria-pressed={agent.id === selected?.id}
              onClick={() => setSelectedId(agent.id)}
            >
              <AgentLogo agentId={agent.id} agentName={agent.displayName} />
              <span>{agent.displayName}</span>
            </button>
          ))}
        </nav>
        {!agents.isPending && visible.length === 0 && (
          <p className="empty-state">尚未检测到 Agent，可选择显示全部。</p>
        )}
      </aside>
      {selected && (
        <AgentResources
          key={`${selected.id}:${scope}:${project?.root}:${project?.checkRevision}`}
          agent={selected}
          scope={scope}
          project={project}
          projects={projects}
          disabled={disabled || (scope !== "global" && !project?.available)}
        />
      )}
    </main>
  );
}

function AgentResources({
  agent,
  scope,
  project,
  projects,
  disabled,
}: {
  agent: AgentView;
  scope: ScopeId;
  project?: ProjectEntry;
  projects: ProjectEntry[];
  disabled: boolean;
}) {
  const [tab, setTab] = useState("Skills");
  const [pluginId, setPluginId] = useState<string>();
  const context = {
    scope,
    layer: scope === "global" ? ("user" as const) : ("project" as const),
  };
  const components = useQuery({
    queryKey: [
      "agent-plugin-components",
      agent.nativeHost,
      scope,
      project?.root,
      project?.checkRevision,
    ],
    queryFn: () => nativePluginComponents(agent.nativeHost!, context),
    enabled: !!agent.nativeHost && (scope === "global" || project?.available),
    retry: false,
  });
  const onPlugin = (id: string) => {
    setPluginId(id);
    setTab("Plugins");
  };
  return (
    <section className="agent-content">
      <div className="agent-heading">
        <AgentLogo agentId={agent.id} agentName={agent.displayName} />
        <div>
          <h2>{agent.displayName}</h2>
          <p>
            {scope === "global" ? "全局" : project?.displayName} ·{" "}
            {scope === "global" ? "用户配置" : "项目配置与全局来源"}
          </p>
        </div>
      </div>
      <div
        role="tablist"
        aria-label={`${agent.displayName} 管理内容`}
        className="agent-tabs"
      >
        {["Skills", "MCP", "Plugins"].map((t) => (
          <button
            type="button"
            key={t}
            role="tab"
            aria-selected={tab === t}
            onClick={() => setTab(t)}
          >
            {t}
          </button>
        ))}
      </div>
      <div role="tabpanel" aria-label={tab} className="agent-tab-content">
        {tab !== "Plugins" && components.isError && (
          <p className="notice" role="status">
            插件组件读取失败，前往 Plugins 核对宿主依赖与配置。
          </p>
        )}
        {tab === "Skills" && (
          <>
            <AgentSkills
              agent={agent}
              scope={scope}
              project={project}
              projects={projects}
              disabled={disabled}
            />
            <PluginComponentRows
              components={components.data ?? []}
              kind="Skills"
              onPlugin={onPlugin}
            />
          </>
        )}
        {tab === "MCP" &&
          (agent.nativeHost ? (
            <>
              <McpPage
                host={agent.nativeHost}
                scope={scope}
                project={project}
                disabled={disabled}
              />
              <PluginComponentRows
                components={components.data ?? []}
                kind="MCP"
                onPlugin={onPlugin}
              />
            </>
          ) : (
            <p className="empty-state">
              尚未适配 {agent.displayName} 的独立 MCP 管理。
            </p>
          ))}
        {tab === "Plugins" &&
          (agent.nativeHost ? (
            <NativePluginsPage
              scope={scope}
              project={project}
              fixedHost={agent.nativeHost}
              initialPluginId={pluginId}
              disabled={disabled}
            />
          ) : (
            <p className="empty-state">
              尚未适配 {agent.displayName} 的 Plugin 管理。
            </p>
          ))}
      </div>
    </section>
  );
}
