import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Plus,
  RefreshCw,
  Search,
  X,
  Package,
  ChevronRight,
} from "lucide-react";
import {
  executeNativePlugin,
  nativePluginDetails,
  prepareNativePlugin,
  readNativePlugins,
  verifyNativePluginHost,
} from "../lib/api";
import {
  pluginLayerKeys,
  pluginContextLabelParts,
  type PluginContext,
  type PluginLayer,
  type ResolvedPluginContext,
  pluginActionLabels,
  pluginHostLabels,
  pluginOutcomeLabels,
  pluginQueryKey,
  pluginRequest,
  type PluginHost,
  type PluginAction,
  type NativePlugin,
  type PluginPreview,
  type PluginRequest,
  type PluginOutcome,
  type PluginPageState,
} from "../lib/native-plugins";
import type { ScopeId, ProjectEntry } from "../lib/types";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { SkillMarkdown } from "./skill-markdown";
import { useModalFocus } from "../hooks/use-modal-focus";
const message = (error: unknown) =>
  error instanceof Error
    ? error.message
    : typeof error === "string"
      ? error
      : null;
const enabledStateKey = (v: boolean | null) =>
  v === null
    ? ("enabledState.unset" as const)
    : v
      ? ("enabledState.enabled" as const)
      : ("enabledState.disabled" as const);
type WorkingKey =
  | "working.preparing"
  | "working.executing"
  | "working.checking";

function Dialog({
  title,
  children,
  onClose,
  busy = false,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  busy?: boolean;
}) {
  const panelRef = useRef<HTMLDivElement>(null);
  const { t } = useTranslation("plugin");
  useModalFocus({ open: true, panelRef, onClose, canClose: () => !busy });
  return (
    <div
      className="modal-overlay"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <div
        className="modal-panel native-plugin-dialog max-w-2xl"
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="plugin-dialog-title"
      >
        <div className="modal-head">
          <h2 className="modal-title" id="plugin-dialog-title">
            {title}
          </h2>
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("dialog.close")}
            disabled={busy}
            onClick={onClose}
          >
            <X className="size-4" />
          </Button>
        </div>
        {children}
      </div>
    </div>
  );
}
export function NativePluginsPage({
  disabled = false,
  scope = "global",
  project,
  fixedHost,
  initialPluginId,
}: {
  disabled?: boolean;
  scope?: ScopeId;
  project?: ProjectEntry;
  fixedHost?: PluginHost;
  initialPluginId?: string;
}) {
  const [chosenHost, setHost] = useState<PluginHost>("codex");
  const host = fixedHost ?? chosenHost;
  const [selection, setSelection] = useState<{
    scope: ScopeId;
    layer: PluginLayer;
  }>({ scope, layer: "project" });
  const layer: PluginLayer =
    scope === "global"
      ? "user"
      : host === "codex"
        ? "project"
        : selection.scope === scope
          ? selection.layer
          : "project";
  const context: PluginContext = { scope, layer };
  const rootRevision = `${project?.root ?? ""}:${project?.checkRevision ?? ""}`;
  return (
    <NativeHostPage
      key={`${host}:${scope}:${layer}:${rootRevision}`}
      host={host}
      onHost={fixedHost ? undefined : setHost}
      initialPluginId={initialPluginId}
      context={context}
      rootRevision={rootRevision}
      project={project}
      onLayer={(layer) => setSelection({ scope, layer })}
      disabled={disabled}
    />
  );
}
function NativeHostPage({
  host,
  onHost,
  disabled,
  context,
  rootRevision,
  project,
  onLayer,
  initialPluginId,
}: {
  host: PluginHost;
  onHost?: (host: PluginHost) => void;
  initialPluginId?: string;
  disabled: boolean;
  context: PluginContext;
  rootRevision: string;
  project?: ProjectEntry;
  onLayer: (layer: PluginLayer) => void;
}) {
  const { t } = useTranslation("plugin");
  const contextLabel = (context?: ResolvedPluginContext) => {
    const parts = pluginContextLabelParts(context);
    return parts.projectName
      ? `${parts.projectName} · ${t(parts.layerKey)}`
      : t(parts.layerKey);
  };
  const client = useQueryClient();
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState("all");
  const [market, setMarket] = useState("all");
  const [selected, setSelected] = useState<NativePlugin | null>(null);
  const [adding, setAdding] = useState(false);
  const [preview, setPreview] = useState<PluginPreview | null>(null);
  const [result, setResult] = useState<PluginOutcome | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState<WorkingKey | null>(null);
  const key = pluginQueryKey(host, context, rootRevision);
  const projectMode = context.scope !== "global";
  const query = useQuery({
    queryKey: key,
    queryFn: () => readNativePlugins(host, context),
    retry: false,
    refetchOnWindowFocus: false,
    refetchInterval: (q) =>
      ["writing", "verifying"].includes(q.state.data?.operation?.phase ?? "")
        ? 1500
        : false,
  });
  const data = query.data?.snapshot;
  const operation = query.data?.operation;
  useEffect(() => {
    if (initialPluginId && data) setSelected(data.plugins.find((p) => p.id === initialPluginId) ?? null);
  }, [initialPluginId, data]);
  const running =
    working !== null ||
    operation?.phase === "writing" ||
    operation?.phase === "verifying";
  const busy = disabled || running;
  const blocked = (action: PluginAction) =>
    data?.capabilities.find((c) => c.action === action)?.blockedReason ??
    (data?.capabilities.some((c) => c.action === action)
      ? null
      : t("actionUnavailable"));
  const visible = (data?.plugins ?? []).filter(
    (p) =>
      (market === "all" || p.marketplace === market) &&
      (filter === "all" ||
        (filter === "installed"
          ? p.installationState !== "absent"
          : p.installationState === "absent")) &&
      `${p.name} ${p.id} ${p.description ?? ""}`
        .toLowerCase()
        .includes(search.toLowerCase()),
  );
  const selectedMarket = data?.markets.find((m) => m.name === market);
  const shownResult = result ?? operation?.outcome;
  const incomplete = data?.markets.some((m) => m.catalogError);
  async function prepare(request: PluginRequest) {
    setError(null);
    setWorking("working.preparing");
    setResult(null);
    try {
      setPreview(await prepareNativePlugin({ ...request, context }));
      setAdding(false);
      setSelected(null);
    } catch (e) {
      setError(message(e) ?? t("error.generic"));
    } finally {
      setWorking(null);
    }
  }
  async function execute() {
    if (!preview || busy) return;
    const confirmed = preview;
    setPreview(null);
    setWorking("working.executing");
    setError(null);
    try {
      const outcome = await executeNativePlugin(confirmed.token);
      setResult(outcome);
      client.setQueryData<PluginPageState>(key, {
        snapshot: outcome.snapshot,
        error: null,
        operation: {
          phase: "finished",
          preview: confirmed,
          outcome,
          message: null,
        },
      });
    } catch (e) {
      setError(message(e) ?? t("error.generic"));
    } finally {
      setWorking(null);
      await Promise.all([
        client.invalidateQueries({ queryKey: ["native-plugins"] }),
        client.invalidateQueries({ queryKey: ["native-plugin-detail"] }),
        client.invalidateQueries({ queryKey: ["agent-plugin-components"] }),
      ]);
    }
  }
  async function verify() {
    setWorking("working.checking");
    setError(null);
    try {
      await verifyNativePluginHost(host);
      await client.invalidateQueries({ queryKey: ["native-plugins"] });
    } catch (e) {
      setError(message(e) ?? t("error.generic"));
    } finally {
      setWorking(null);
    }
  }
  const actions = (p: NativePlugin) => {
    const actions: PluginAction[] =
      p.installationState === "absent"
        ? ["install"]
        : [
            ...(!p.installedInTarget && projectMode
              ? ["install" as const]
              : []),
            (p.selectedEnabled ?? p.effectiveEnabled) ? "disable" : "enable",
            ...(p.installedInTarget
              ? [
                  host === "codex"
                    ? ("reinstall" as const)
                    : ("update" as const),
                  "uninstall" as const,
                ]
              : []),
          ];
    return actions.map((action) => {
      const reason =
        blocked(action) ??
        p.actionBlocks[action] ??
        p.readOnlyReason ??
        (["install", "reinstall", "update"].includes(action)
          ? p.installBlockedReason
          : null);
      return (
        <span key={action} title={reason ?? undefined}>
          <Button
            size="sm"
            variant={
              ["install", "enable", "disable"].includes(action)
                ? "outline"
                : "ghost"
            }
            disabled={busy || !!reason}
            onClick={() => void prepare(pluginRequest(host, action, p.id))}
          >
            {t(pluginActionLabels[action])}
          </Button>
        </span>
      );
    });
  };
  return (
    <main className="native-plugin-page" aria-labelledby="native-plugin-title">
      <div className="native-plugin-heading">
        <div>
          <h1 id="native-plugin-title">{t("title")}</h1>
          <p>{t("subtitle")}</p>
        </div>
        <div className="native-host-context">
          <div
            className="native-host-switch"
            role="group"
            aria-label={t("hostGroupLabel")}
          >
            {(onHost ? ["codex", "claude"] as const : []).map((h) => (
              <Button
                key={h}
                variant={host === h ? "outline" : "ghost"}
                size="sm"
                disabled={running}
                aria-pressed={host === h}
                onClick={() => onHost?.(h)}
              >
                {t(pluginHostLabels[h])}
              </Button>
            ))}
          </div>
          {projectMode && host === "claude" ? (
            <label className="native-layer-control">
              {t("layerLabel")}
              <select
                aria-label={t("layerSelectLabel")}
                value={context.layer}
                disabled={running}
                onChange={(event) => onLayer(event.target.value as PluginLayer)}
              >
                <option value="project">{t(pluginLayerKeys.project)}</option>
                <option value="local">{t(pluginLayerKeys.local)}</option>
              </select>
            </label>
          ) : (
            <span className="native-user-scope">
              {projectMode ? t("projectReadOnlyBadge") : t("userBadge")}
            </span>
          )}
        </div>
      </div>
      {projectMode && (
        <div className="native-project-context">
          <strong>{project?.displayName ?? t("currentProject")}</strong>
          <span className="mono">{project?.root ?? t("projectUnavailable")}</span>
          <span>{t(pluginLayerKeys[context.layer])}</span>
        </div>
      )}
      <div className="native-plugin-tools">
        <p className="mono truncate" title={data?.configRoot}>
          {data
            ? `${data.configRoot} · ${data.version}`
            : `${t(pluginHostLabels[host])} · ${t(pluginLayerKeys[context.layer])}`}
        </p>
        <div className="flex flex-wrap gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={running || query.isFetching}
            onClick={() => {
              setError(null);
              void query.refetch();
            }}
          >
            <RefreshCw
              className={query.isFetching ? "animate-spin" : undefined}
            />
            {t("reload")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            title={blocked("add_market") ?? undefined}
            disabled={busy || !data || !!blocked("add_market")}
            onClick={() => setAdding(true)}
          >
            <Plus />
            {t(pluginActionLabels.add_market)}
          </Button>
        </div>
      </div>
      {query.isPending && (
        <p className="notice" role="status">
          {t("loading")}
        </p>
      )}
      {(error || query.isError || query.data?.error) && (
        <p className="notice" data-tone="negative" role="alert">
          {error ?? query.data?.error ?? message(query.error) ?? t("error.generic")}
        </p>
      )}
      {data?.warnings.map((w) => (
        <p className="notice" data-tone="warning" key={w}>
          {w}
        </p>
      ))}
      {running && (
        <p className="notice" role="status">
          {t(
            working ??
              (operation?.phase === "verifying"
                ? "working.verifying"
                : "working.running"),
          )}{" "}
          {t("runningNote")}
        </p>
      )}
      {operation?.phase === "interrupted" && (
        <p className="notice" data-tone="warning" role="alert">
          {operation.message}
        </p>
      )}
      {shownResult && !running && (
        <div
          className="notice native-plugin-result"
          role="status"
          data-tone={
            shownResult.status === "succeeded" ? "positive" : "warning"
          }
        >
          <strong>{t(pluginOutcomeLabels[shownResult.status])}</strong>
          <span>{contextLabel(shownResult.preview.context)}</span>
          <span>{shownResult.message}</span>
          <span className="text-muted-foreground">
            {t("result.line", {
              status: t(
                shownResult.commandSucceeded === null
                  ? "result.commandUnknown"
                  : shownResult.commandSucceeded
                    ? "result.commandSucceeded"
                    : "result.commandFailed",
              ),
              verification: t(
                shownResult.verification === "verified"
                  ? "result.verifyPassed"
                  : "result.verifyPending",
              ),
            })}
          </span>
        </div>
      )}
      {data?.capabilities.some((c) => c.blockedReason) && (
        <div className="notice native-compatibility">
          <div>
            <strong>{t("blocked.title")}</strong>
            <p>
              {projectMode ? t("blocked.projectNote") : t("blocked.globalNote")}
            </p>
            <ul>
              {data.capabilities
                .filter((c) => c.blockedReason)
                .map((c) => (
                  <li key={c.action}>
                    {t("blocked.item", {
                      action: t(pluginActionLabels[c.action]),
                      reason: c.blockedReason ?? "",
                    })}
                  </li>
                ))}
            </ul>
          </div>
          <Button
            size="sm"
            variant="outline"
            disabled={busy}
            onClick={() => void verify()}
          >
            {t("blocked.recheck")}
          </Button>
        </div>
      )}
      {data && (
        <div className="native-plugin-layout">
          <aside className="native-market-list" aria-label={t("markets.label")}>
            <h2>
              {t("markets.title")}
              <span className="native-plugin-count">{data.markets.length}</span>
            </h2>
            <button
              className="native-market-item"
              data-selected={market === "all"}
              aria-pressed={market === "all"}
              onClick={() => setMarket("all")}
            >
              <span>{t("markets.all")}</span>
              <span className="native-plugin-count">{data.plugins.length}</span>
            </button>
            {data.markets.map((m) => (
              <button
                key={m.name}
                className="native-market-item"
                data-selected={market === m.name}
                aria-pressed={market === m.name}
                onClick={() => setMarket(m.name)}
              >
                <span className="min-w-0">
                  <strong>{m.name}</strong>
                  <small>
                    {m.catalogError
                      ? t("markets.catalogError")
                      : m.readOnlyReason
                        ? t("markets.readOnly")
                        : m.sourceKind === "git"
                          ? t("markets.sourceGit")
                          : m.sourceKind === "local"
                            ? t("markets.sourceLocal")
                            : m.sourceKind === "url"
                              ? t("markets.sourceUrl")
                              : m.sourceKind}
                  </small>
                </span>
                <ChevronRight />
              </button>
            ))}
            {data.markets.length === 0 && (
              <p className="native-empty-note">{t("markets.empty")}</p>
            )}
            <p className="native-empty-note">{t("markets.searchNote")}</p>
          </aside>
          <section className="native-plugin-list" aria-label={t("markets.listLabel")}>
            {selectedMarket && (
              <div className="native-market-detail">
                <div>
                  <h2>{selectedMarket.name}</h2>
                  <p className="mono break-all">{selectedMarket.source}</p>
                  <p>
                    {t("marketDetail.declarations", {
                      list:
                        selectedMarket.declarations.join(t("sep.list")) ||
                        t("marketDetail.declarationFallback"),
                    })}
                  </p>
                  {selectedMarket.reference && (
                    <p>
                      {t("marketDetail.reference", {
                        value: selectedMarket.reference,
                      })}
                    </p>
                  )}
                  {selectedMarket.sparsePaths.length > 0 && (
                    <p>
                      {t("marketDetail.sparsePaths", {
                        list: selectedMarket.sparsePaths.join(t("sep.clause")),
                      })}
                    </p>
                  )}
                </div>
                <div className="flex flex-wrap gap-1">
                  {(["sync_market", "remove_market"] as const).map((action) => {
                    const reason =
                      blocked(action) ??
                      (action === "remove_market" || host === "codex"
                        ? selectedMarket.readOnlyReason
                        : null) ??
                      (action === "sync_market"
                        ? (selectedMarket.syncBlockedReason ??
                          (selectedMarket.catalogError
                            ? t("marketDetail.syncBlocked")
                            : null))
                        : selectedMarket.removeBlockedReason);
                    return (
                      <span key={action} title={reason ?? undefined}>
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={busy || !!reason}
                          onClick={() =>
                            void prepare(
                              pluginRequest(host, action, selectedMarket.name),
                            )
                          }
                        >
                          {t(pluginActionLabels[action])}
                        </Button>
                      </span>
                    );
                  })}
                </div>
                {[
                  selectedMarket.readOnlyReason,
                  selectedMarket.removeBlockedReason,
                  selectedMarket.syncBlockedReason,
                ]
                  .filter(Boolean)
                  .map((s, i) => (
                    <p key={i} className="native-market-message">
                      {s}
                    </p>
                  ))}
              </div>
            )}
            {incomplete && (
              <div
                className="notice native-catalog-warning"
                data-tone="warning"
              >
                {t("catalogIncomplete")}
                {data.markets
                  .filter((m) => m.catalogError)
                  .map((m) => (
                    <p key={m.name}>
                      {t("catalogErrorItem", {
                        name: m.name,
                        error: m.catalogError ?? "",
                      })}
                    </p>
                  ))}
              </div>
            )}
            <div className="native-plugin-filters">
              <label className="native-search">
                <Search />
                <Input
                  aria-label={t("search.label")}
                  placeholder={t("search.placeholder")}
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </label>
              <select
                aria-label={t("filter.label")}
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
              >
                <option value="all">{t("filter.all")}</option>
                <option value="installed">{t("filter.installed")}</option>
                <option value="absent">{t("filter.absent")}</option>
              </select>
              <span className="native-plugin-count">
                {t("pluginCount", { count: visible.length })}
              </span>
            </div>
            {visible.length === 0 && (
              <div className="native-plugin-empty">
                <Package />
                <h3>
                  {search || filter !== "all"
                    ? t("empty.noMatchTitle")
                    : t("empty.noneTitle")}
                </h3>
                <p>
                  {incomplete
                    ? t("empty.incompleteHint")
                    : search || filter !== "all"
                      ? t("empty.noMatchHint")
                      : t("empty.noneHint")}
                </p>
              </div>
            )}
            {visible.map((p) => (
              <article key={p.id} className="native-plugin-row">
                <div className="min-w-0">
                  <div className="native-plugin-summary">
                    <button
                      className="native-plugin-name"
                      onClick={() => setSelected(p)}
                    >
                      {p.name}
                      <ChevronRight />
                    </button>
                    <p className="native-plugin-coordinate mono">
                      <span>{p.id}</span>
                      {p.version && (
                        <span className="native-plugin-version">
                          <span className="sr-only">{t("versionLabel")}</span>
                          {p.version}
                        </span>
                      )}
                    </p>
                  </div>
                  <p className="native-plugin-description">
                    {p.description ?? t("noDescription")}
                  </p>
                  <div className="native-plugin-state">
                    <span
                      className="native-installation-state"
                      data-state={p.installationState}
                    >
                      {p.installationState === "installed"
                        ? p.installedInTarget
                          ? t("installState.installedHere")
                          : t("installState.inherited")
                        : p.installationState === "unconfirmed"
                          ? t("installState.unconfirmed")
                          : t("installState.absent")}
                    </span>
                    {p.installationState !== "absent" && (
                      <span
                        className="native-enabled-state"
                        data-enabled={
                          p.selectedEnabled === null
                            ? "unset"
                            : String(p.selectedEnabled)
                        }
                      >
                        {projectMode
                          ? t("enabledState.layer", {
                              value:
                                p.selectedEnabled === null
                                  ? t("enabledState.inherited")
                                  : t(enabledStateKey(p.selectedEnabled)),
                            })
                          : t("enabledState.user", {
                              value: t(enabledStateKey(p.selectedEnabled)),
                            })}
                      </span>
                    )}
                    {p.enabledSource && projectMode && (
                      <span>
                        {p.enabledOverridden
                          ? t("enabledSource.overridden", {
                              source: p.enabledSource,
                            })
                          : t("enabledSource.plain", {
                              source: p.enabledSource,
                            })}
                      </span>
                    )}
                    {projectMode && (
                      <span>
                        {t("hostReport", {
                          value:
                            p.effectiveEnabled === null
                              ? t("enabledState.unknown")
                              : t(enabledStateKey(p.effectiveEnabled)),
                        })}
                      </span>
                    )}
                  </div>
                  {p.readOnlyReason && (
                    <p className="native-empty-note">{p.readOnlyReason}</p>
                  )}
                  {p.installBlockedReason && (
                    <p className="native-empty-note">
                      {p.installBlockedReason}
                    </p>
                  )}
                </div>
                <div className="native-plugin-actions">{actions(p)}</div>
              </article>
            ))}
            <p className="native-plugin-footnote">
              {t("footnote", { host: t(pluginHostLabels[host]) })}
            </p>
          </section>
        </div>
      )}
      {adding && data && (
        <AddMarket
          host={host}
          formats={data.sourceKinds}
          busy={running}
          error={error}
          onClose={() => setAdding(false)}
          onPrepare={prepare}
        />
      )}
      {preview && (
        <Dialog
          title={t("confirmTitle", {
            action: t(pluginActionLabels[preview.request.action]),
          })}
          onClose={() => setPreview(null)}
          busy={busy}
        >
          <div className="modal-body native-confirm">
            <dl>
              <dt>{t("confirm.hostScope")}</dt>
              <dd>
                {t(pluginHostLabels[preview.request.host])} ·{" "}
                {contextLabel(preview.context)}
              </dd>
              {preview.context.projectRoot && (
                <>
                  <dt>{t("confirm.projectRoot")}</dt>
                  <dd className="mono">{preview.context.projectRoot}</dd>
                </>
              )}
              <dt>{t("confirm.target")}</dt>
              <dd>{preview.request.target || preview.request.source}</dd>
              <dt>{t("confirm.configRoot")}</dt>
              <dd className="mono">{preview.configRoot}</dd>
            </dl>
            <ul>
              {preview.consequences.map((c) => (
                <li key={c}>{c}</li>
              ))}
            </ul>
            {preview.affectedPlugins.length > 0 && (
              <div>
                <h3>{t("confirm.affectedPlugins")}</h3>
                <ul>
                  {preview.affectedPlugins.map((p) => (
                    <li className="mono" key={p}>
                      {p}
                    </li>
                  ))}
                </ul>
              </div>
            )}
            <details open>
              <summary>{t("confirm.commandSummary")}</summary>
              <pre>{preview.command}</pre>
            </details>
          </div>
          <div className="modal-foot justify-end">
            <Button
              variant="ghost"
              size="sm"
              disabled={busy}
              onClick={() => setPreview(null)}
            >
              {t("cancel")}
            </Button>
            <Button size="sm" disabled={busy} onClick={() => void execute()}>
              {t("confirm.execute")}
            </Button>
          </div>
        </Dialog>
      )}
      {selected && (
        <PluginDetail
          host={host}
          plugin={selected}
          context={context}
          rootRevision={rootRevision}
          onClose={() => setSelected(null)}
        />
      )}
    </main>
  );
}
function AddMarket({
  host,
  formats,
  busy,
  error,
  onClose,
  onPrepare,
}: {
  host: PluginHost;
  formats: string[];
  busy: boolean;
  error: string | null;
  onClose: () => void;
  onPrepare: (r: PluginRequest) => Promise<void>;
}) {
  const { t } = useTranslation("plugin");
  const [kind, setKind] = useState(formats[0] ?? "local");
  const [source, setSource] = useState("");
  const [reference, setReference] = useState("");
  const [sparse, setSparse] = useState("");
  return (
    <Dialog
      title={t("addMarket.title", { host: t(pluginHostLabels[host]) })}
      onClose={onClose}
      busy={busy}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void onPrepare({
            ...pluginRequest(host, "add_market"),
            source: source.trim(),
            sourceKind: kind,
            reference: kind === "git" ? reference.trim() : "",
            sparsePaths:
              kind === "git"
                ? sparse
                    .split("\n")
                    .map((s) => s.trim())
                    .filter(Boolean)
                : [],
          });
        }}
      >
        <div className="modal-body native-source-form">
          <label>
            {t("addMarket.sourceKindLabel")}
            <select
              aria-label={t("addMarket.sourceKindLabel")}
              value={kind}
              onChange={(e) => setKind(e.target.value)}
            >
              {formats.map((f) => (
                <option key={f} value={f}>
                  {f === "git"
                    ? t("addMarket.kindGit")
                    : f === "url"
                      ? t("addMarket.kindUrl")
                      : host === "claude"
                        ? t("addMarket.kindLocalClaude")
                        : t("addMarket.kindLocal")}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t("addMarket.sourceLabel")}
            <Input
              aria-label={t("addMarket.sourceAria")}
              autoFocus
              required
              value={source}
              onChange={(e) => setSource(e.target.value)}
              placeholder={
                kind === "local"
                  ? t("addMarket.placeholderLocal")
                  : kind === "url"
                    ? "https://example.com/marketplace.json"
                    : t("addMarket.placeholderGit")
              }
            />
          </label>
          {kind === "git" && (
            <>
              <label>
                {t("addMarket.referenceLabel")}
                <Input
                  aria-label={t("addMarket.referenceAria")}
                  value={reference}
                  onChange={(e) => setReference(e.target.value)}
                />
              </label>
              <label>
                {t("addMarket.sparseLabel")}
                <textarea
                  aria-label={t("addMarket.sparseAria")}
                  rows={3}
                  value={sparse}
                  onChange={(e) => setSparse(e.target.value)}
                />
              </label>
            </>
          )}
          <p>{t("addMarket.credentialNote")}</p>
          {error && (
            <p role="alert" className="text-destructive">
              {error}
            </p>
          )}
        </div>
        <div className="modal-foot justify-end">
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={onClose}
          >
            {t("cancel")}
          </Button>
          <Button type="submit" size="sm" disabled={busy || !source.trim()}>
            {busy ? t("addMarket.checking") : t("addMarket.review")}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
function PluginDetail({
  host,
  plugin,
  onClose,
  context,
  rootRevision,
}: {
  host: PluginHost;
  context: PluginContext;
  rootRevision: string;
  plugin: NativePlugin;
  onClose: () => void;
}) {
  const { t } = useTranslation("plugin");
  const query = useQuery({
    queryKey: [
      "native-plugin-detail",
      host,
      context.scope,
      context.layer,
      rootRevision,
      plugin.id,
    ],
    queryFn: () => nativePluginDetails(host, plugin.id, context),
    retry: false,
    staleTime: 0,
  });
  return (
    <Dialog title={plugin.name} onClose={onClose}>
      <div className="modal-body native-plugin-detail">
        <p className="mono break-all">{plugin.id}</p>
        <p>{plugin.description ?? t("noDescription")}</p>
        {!!plugin.source && (
          <p className="mono break-all">
            {t("detail.pluginSource", {
              source:
                typeof plugin.source === "string"
                  ? plugin.source
                  : Object.values(plugin.source)
                      .filter((v) => typeof v === "string")
                      .join(" · ") || t("notProvided"),
            })}
          </p>
        )}
        <p>
          {t("detail.enabledLine", {
            setting:
              plugin.selectedEnabled === null
                ? t("detail.inheritedUnset")
                : t(enabledStateKey(plugin.selectedEnabled)),
            host: t(pluginHostLabels[host]),
            state:
              plugin.effectiveEnabled === null
                ? t("enabledState.unknown")
                : t(enabledStateKey(plugin.effectiveEnabled)),
          })}
        </p>
        {plugin.localRoot && (
          <p className="mono break-all">
            {t("detail.localContent", { path: plugin.localRoot })}
          </p>
        )}
        {plugin.installations.map((i, n) => (
          <p key={n}>
            {i.scope} · {i.version ?? t("detail.versionUnknown")}
            {i.projectPath ? ` · ${i.projectPath}` : ""}
          </p>
        ))}
        {query.isPending && <p role="status">{t("detail.readingReadme")}</p>}
        {query.isError && (
          <p role="alert">{message(query.error) ?? t("error.generic")}</p>
        )}
        {query.data && (
          <>
            {typeof query.data.manifest.version === "string" && (
              <p>
                {t("detail.manifestVersion", {
                  version: query.data.manifest.version,
                })}
              </p>
            )}
            <h3>{t("detail.components")}</h3>
            <p>{t("detail.componentsNote")}</p>
            <dl className="native-components">
              {Object.entries(query.data.components).map(([kind, entries]) => (
                <div key={kind}>
                  <dt>{kind}</dt>
                  <dd>
                    {entries.join(t("sep.clause")) || t("detail.noneFound")}
                  </dd>
                </div>
              ))}
            </dl>
            {query.data.messages.map((m) => (
              <p className="native-empty-note" key={m}>
                {m}
              </p>
            ))}
            {query.data.readme && <SkillMarkdown content={query.data.readme} />}
          </>
        )}
      </div>
      <div className="modal-foot justify-end">
        <Button size="sm" variant="outline" onClick={onClose}>
          {t("detail.close")}
        </Button>
      </div>
    </Dialog>
  );
}
