import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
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
  const { t } = useTranslation("app");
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
                  ? t("agentsPage.enabledUnknown")
                  : plugin.enabled
                    ? t("agentsPage.enabledOn")
                    : t("agentsPage.enabledOff")}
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
              {t("agentsPage.managePlugin")}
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
  onCopyToGlobal,
}: {
  scope: ScopeId;
  project?: ProjectEntry;
  projects: ProjectEntry[];
  disabled: boolean;
  onCopyToGlobal: (skillId: string) => void;
}) {
  const { t } = useTranslation("app");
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
  const attachedAgentIds = useMemo(() => {
    const ids = new Set<string>();
    for (const skill of inventory.data?.skills ?? []) {
      for (const attachment of skill.attachments) {
        ids.add(attachment.agentId);
      }
    }
    return ids;
  }, [inventory.data?.skills]);
  const visible = useMemo(
    () =>
      (agents.data ?? []).filter(
        (a) =>
          showAll ||
          a.detected ||
          a.attachmentIds.some((id) => attachedAgentIds.has(id)),
      ),
    [agents.data, showAll, attachedAgentIds],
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
            {t("agentsPage.refresh")}
          </Button>
        </div>
        <label className="agent-show-all">
          <input
            type="checkbox"
            checked={showAll}
            onChange={(e) => setShowAll(e.target.checked)}
          />
          {t("agentsPage.showAll")}
        </label>
        {agents.isError && <p role="alert">{t("agentsPage.listError")}</p>}
        {agents.isPending ? (
          <p role="status">{t("agentsPage.loading")}</p>
        ) : (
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
        )}
        {!agents.isPending && visible.length === 0 && (
          <p className="empty-state">{t("agentsPage.empty")}</p>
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
          onCopyToGlobal={onCopyToGlobal}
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
  onCopyToGlobal,
}: {
  agent: AgentView;
  scope: ScopeId;
  project?: ProjectEntry;
  projects: ProjectEntry[];
  disabled: boolean;
  onCopyToGlobal: (skillId: string) => void;
}) {
  const { t } = useTranslation("app");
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
      <div className="agent-profile-header">
        <div className="agent-heading">
          <AgentLogo agentId={agent.id} agentName={agent.displayName} />
          <div>
            <h2>{agent.displayName}</h2>
            <p>
              {scope === "global" ? t("globalScope") : project?.displayName} ·{" "}
              {scope === "global"
                ? t("agentsPage.layerUser")
                : t("agentsPage.layerProject")}
            </p>
          </div>
        </div>
        <div
          role="tablist"
          aria-label={t("agentsPage.tabsAria", { name: agent.displayName })}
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
      </div>
      <div role="tabpanel" aria-label={tab} className="agent-tab-content">
        {tab !== "Plugins" && components.isError && (
          <p className="notice" role="status">
            {t("agentsPage.componentsError")}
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
              onCopyToGlobal={onCopyToGlobal}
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
              {t("agentsPage.noMcp", { name: agent.displayName })}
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
              {t("agentsPage.noPlugins", { name: agent.displayName })}
            </p>
          ))}
      </div>
    </section>
  );
}
