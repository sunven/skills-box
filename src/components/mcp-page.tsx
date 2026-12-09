import { useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { formatDateTime } from "../i18n/format";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  cancelMcpAction,
  executeMcp,
  parseMcpImport,
  prepareMcp,
  readMcp,
  runMcpAction,
} from "../lib/api";
import {
  mcpQueryKey,
  type McpOutcome,
  type McpChange,
  type McpEntry,
  type McpPreview,
  type McpRuntimeAction,
  type McpRuntimeResult,
} from "../lib/agents";
import {
  pluginLayerKeys,
  type PluginContext,
  type PluginHost,
  type PluginLayer,
} from "../lib/native-plugins";
import type { ProjectEntry, ScopeId } from "../lib/types";
import type { LeafKeys } from "../i18n/catalog";
import type { plugin } from "../i18n/locales/zh-CN/plugin";
import { useModalFocus } from "../hooks/use-modal-focus";
import { Button } from "./ui/button";
import { Input } from "./ui/input";

const errorMessage = (error: unknown) =>
  typeof error === "string"
    ? error
    : error instanceof Error
      ? error.message
      : null;
const actionKeys = {
  check: "mcp.action.check",
  login: "mcp.action.login",
  logout: "mcp.action.logout",
} as const satisfies Record<McpRuntimeAction, LeafKeys<typeof plugin>>;
const entryKey = (entry: McpEntry) =>
  JSON.stringify([entry.name, entry.layer, entry.path, entry.sourceId]);
const json = (value: unknown) => JSON.stringify(value, null, 2);
function McpDialog({
  title,
  children,
  busy,
  onClose,
}: {
  title: string;
  children: ReactNode;
  busy: boolean;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const { t } = useTranslation("plugin");
  useModalFocus({ open: true, panelRef: ref, onClose, canClose: () => !busy });
  return (
    <div className="modal-overlay">
      <div
        ref={ref}
        className="modal-panel max-w-3xl"
        role="dialog"
        aria-modal="true"
        aria-labelledby="mcp-dialog-title"
      >
        <div className="modal-head">
          <h2 id="mcp-dialog-title" className="modal-title">
            {title}
          </h2>
          <Button variant="ghost" disabled={busy} onClick={onClose}>
            {t("mcp.close")}
          </Button>
        </div>
        {children}
      </div>
    </div>
  );
}

export function McpPage({
  host,
  scope,
  project,
  disabled,
}: {
  host: PluginHost;
  scope: ScopeId;
  project?: ProjectEntry;
  disabled: boolean;
}) {
  const { t } = useTranslation("plugin");
  const client = useQueryClient();
  const [layer, setLayer] = useState<PluginLayer>(
    scope === "global" ? "user" : "project",
  );
  const context: PluginContext = { scope, layer };
  const key = mcpQueryKey(
    host,
    context,
    `${project?.root ?? ""}:${project?.checkRevision ?? ""}`,
  );
  const query = useQuery({
    queryKey: key,
    queryFn: () => readMcp(host, context),
    enabled: scope === "global" || !!project?.available,
    retry: false,
    refetchOnWindowFocus: false,
    refetchInterval: (q) =>
      q.state.data?.operation?.phase === "writing" ? 1500 : false,
  });
  const [editor, setEditor] = useState<{ entry?: McpEntry } | null>(null);
  const [importing, setImporting] = useState(false);
  const [preview, setPreview] = useState<McpPreview | null>(null);
  const [runtime, setRuntime] = useState<{
    entry: McpEntry;
    action: McpRuntimeAction;
  } | null>(null);
  const [working, setWorking] = useState(false);
  const [message, setMessage] = useState<string>();
  const [outcome, setOutcome] = useState<McpOutcome>();
  const [error, setError] = useState<string>();
  const runtimeKey = ["mcp-results", ...key];
  const results = useQuery<Record<string, McpRuntimeResult>>({
    queryKey: runtimeKey,
    queryFn: async () => ({}),
    enabled: false,
  });
  const data = query.data;
  const snapshot = data?.snapshot;
  const busy =
    disabled ||
    working ||
    (data?.operation?.phase === "writing" &&
      data.operation.inCurrentContext !== false);
  async function prepare(changes: McpChange[]) {
    if (!snapshot || busy) return;
    setWorking(true);
    setError(undefined);
    try {
      setPreview(
        await prepareMcp({
          host,
          context,
          fingerprint: snapshot.fingerprint,
          changes,
        }),
      );
      setEditor(null);
      setImporting(false);
    } catch (e) {
      setError(errorMessage(e) ?? t("mcp.error.generic"));
    } finally {
      setWorking(false);
    }
  }
  async function execute() {
    if (!preview || busy) return;
    setWorking(true);
    setError(undefined);
    try {
      const outcome = await executeMcp(preview.token);
      setMessage(outcome.message);
      setOutcome(outcome);
      setPreview(null);
    } catch (e) {
      setError(errorMessage(e) ?? t("mcp.error.generic"));
      setPreview(null);
    } finally {
      setWorking(false);
      await client.invalidateQueries({ queryKey: ["mcp"] });
    }
  }
  async function run() {
    if (!runtime || !snapshot || busy) return;
    setWorking(true);
    setError(undefined);
    try {
      const result = await runMcpAction(
        host,
        context,
        runtime.entry.name,
        snapshot.fingerprint,
        runtime.action,
      );
      client.setQueryData<Record<string, McpRuntimeResult>>(
        runtimeKey,
        (old) => ({
          ...old,
          [`${entryKey(runtime.entry)}:${runtime.action}`]: result,
        }),
      );
      setMessage(result.message);
      setRuntime(null);
    } catch (e) {
      setError(errorMessage(e) ?? t("mcp.error.generic"));
    } finally {
      setWorking(false);
      await query.refetch();
    }
  }
  function toggle(entry: McpEntry) {
    const targetLayer =
      host === "claude"
        ? "local"
        : scope !== "global" && entry.layer === "user"
          ? layer
          : entry.layer;
    void prepare([
      {
        name: entry.name,
        layer: targetLayer,
        definition: null,
        replace: true,
        enabled: !entry.enabled,
      },
    ]);
  }
  return (
    <section className="mcp-page" aria-label={t("mcp.title")}>
      <div className="agent-resource-toolbar">
        <h3>{t("mcp.title")}</h3>
        <div className="flex flex-wrap gap-2">
          {host === "claude" && scope !== "global" && (
            <label className="native-layer-control">
              {t("mcp.layerLabel")}
              <select
                aria-label={t("mcp.layerAria")}
                value={layer}
                disabled={busy}
                onChange={(e) => setLayer(e.target.value as PluginLayer)}
              >
                <option value="project">{t(pluginLayerKeys.project)}</option>
                <option value="local">{t(pluginLayerKeys.local)}</option>
              </select>
            </label>
          )}
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={() => void query.refetch()}
          >
            {t("mcp.reload")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={busy || !snapshot}
            onClick={() => setImporting(true)}
          >
            {t("mcp.pasteConfig")}
          </Button>
          <Button
            size="sm"
            disabled={busy || !snapshot}
            onClick={() => setEditor({})}
          >
            {t("mcp.addTitle")}
          </Button>
        </div>
      </div>
      {host === "claude" && scope === "global" && (
        <p className="notice">{t("mcp.claudeProjectNote")}</p>
      )}
      {data?.cliError && (
        <p className="notice">
          {data.cliError} {t("mcp.cliMissing")}
        </p>
      )}
      {snapshot?.warnings.map((w) => (
        <p className="notice" key={w}>
          {w}
        </p>
      ))}
      {query.isPending && <p role="status">{t("mcp.loading")}</p>}
      {(error || query.isError) && (
        <p role="alert" className="notice">
          {error ?? errorMessage(query.error) ?? t("mcp.error.generic")}
        </p>
      )}
      {(message || data?.operation?.message) && (
        <p role="status" className="notice">
          {message ?? data?.operation?.message}
        </p>
      )}
      {data?.operation?.inCurrentContext === false && (
        <p className="notice">
          {t("mcp.otherContext", {
            source:
              data.operation.context.projectRoot ?? t(pluginLayerKeys.user),
          })}
        </p>
      )}
      {data?.operation?.canCancel && (
        <Button
          variant="outline"
          onClick={() =>
            void cancelMcpAction(host, context).catch((e) =>
              setError(errorMessage(e) ?? t("mcp.error.generic")),
            )
          }
        >
          {t("mcp.cancelRuntime")}
        </Button>
      )}
      {outcome && (
        <div className="notice">
          {outcome.items.map((item) => (
            <p key={`${item.layer}:${item.name}`}>
              {item.name} · {t(pluginLayerKeys[item.layer])} · {item.status}
            </p>
          ))}
          <p className="mono break-all">
            {t("mcp.backupDirectory", { path: outcome.backupDirectory })}
          </p>
        </div>
      )}
      {working && <p role="status">{t("mcp.working")}</p>}
      {snapshot?.entries.map((entry) => {
        const inherited = scope !== "global" && entry.layer === "user";
        const latest = results.data?.[`${entryKey(entry)}:check`];
        const authorization = [
          results.data?.[`${entryKey(entry)}:login`],
          results.data?.[`${entryKey(entry)}:logout`],
        ]
          .filter((r) => r !== undefined)
          .sort((a, b) => b.checkedAt - a.checkedAt)[0];
        return (
          <article
            className="agent-resource mcp-resource"
            key={entryKey(entry)}
          >
            <div className="min-w-0">
              <strong>{entry.name}</strong>
              <p>
                {t(pluginLayerKeys[entry.layer])}
                {inherited ? t("mcp.sourceSuffix") : ""} · {t("mcp.configured")} ·{" "}
                {entry.enabled === null
                  ? t("mcp.enabledUnknown")
                  : entry.enabled
                    ? t("enabledState.enabled")
                    : t("enabledState.disabled")}{" "}
                ·{" "}
                {entry.effective === null
                  ? t("mcp.effectiveUnknown")
                  : entry.effective
                    ? t("mcp.effectiveSource")
                    : t("mcp.overridden")}
              </p>
              <p className="mono break-all">{entry.path}</p>
              {entry.readOnlyReason && <p>{entry.readOnlyReason}</p>}
              <p>
                {t("mcp.lastCheckPrefix")}
                {latest
                  ? t("mcp.lastCheckValue", {
                      time: formatDateTime(latest.checkedAt),
                      message: latest.message,
                      suffix:
                        latest.fingerprint !== snapshot.fingerprint
                          ? t("mcp.configChanged")
                          : "",
                    })
                  : t("mcp.neverChecked")}
              </p>
              <p>
                {t("mcp.lastAuthPrefix")}
                {authorization
                  ? t("mcp.lastAuthValue", {
                      time: formatDateTime(authorization.checkedAt),
                      message: authorization.message,
                    })
                  : t("mcp.noAuthRecord")}
              </p>
            </div>
            <div className="agent-resource-actions">
              <Button
                size="sm"
                variant="outline"
                disabled={busy || !!entry.readOnlyReason}
                title={entry.readOnlyReason ?? undefined}
                onClick={() => setEditor({ entry })}
              >
                {inherited ? t("mcp.createOverride") : t("mcp.edit")}
              </Button>
              {(host === "codex" || scope !== "global") && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={
                    busy || entry.enabled === null || !!entry.readOnlyReason
                  }
                  onClick={() => toggle(entry)}
                >
                  {t(entry.enabled ? "action.disable" : "action.enable")}
                  {host === "claude" ? t("mcp.projectSuffix") : ""}
                </Button>
              )}
              {!inherited && !entry.readOnlyReason && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={busy}
                  onClick={() =>
                    void prepare([
                      {
                        name: entry.name,
                        layer: entry.layer,
                        definition: null,
                        replace: false,
                      },
                    ])
                  }
                >
                  {entry.layer !== "user" &&
                  snapshot.entries.some(
                    (e) => e.name === entry.name && e.layer === "user",
                  )
                    ? t("mcp.removeOverride")
                    : t("mcp.removeConfig")}
                </Button>
              )}
              {(["check", "login", "logout"] as const).map((action) => (
                <Button
                  size="sm"
                  variant="ghost"
                  key={action}
                  disabled={
                    busy || !data?.cliAvailable || entry.effective === false
                  }
                  title={data?.cliError ?? undefined}
                  onClick={() => setRuntime({ entry, action })}
                >
                  {t(actionKeys[action])}
                </Button>
              ))}
            </div>
          </article>
        );
      })}
      {snapshot?.entries.length === 0 && (
        <p className="empty-state">{t("mcp.empty")}</p>
      )}
      {editor && (
        <McpDialog
          title={editor.entry ? t("mcp.editTitle") : t("mcp.addTitle")}
          busy={working}
          onClose={() => setEditor(null)}
        >
          <McpEditor
            host={host}
            entry={editor.entry}
            targetLayer={
              editor.entry && editor.entry.layer !== "user"
                ? editor.entry.layer
                : layer
            }
            busy={busy}
            onSubmit={prepare}
          />
          {error && (
            <p role="alert" className="notice">
              {error}
            </p>
          )}
        </McpDialog>
      )}
      {importing && snapshot && (
        <McpDialog
          title={t("mcp.importTitle")}
          busy={working}
          onClose={() => setImporting(false)}
        >
          <McpImport
            host={host}
            layer={layer}
            entries={snapshot.entries}
            busy={busy}
            onSubmit={prepare}
          />
          {error && (
            <p role="alert" className="notice">
              {error}
            </p>
          )}
        </McpDialog>
      )}
      {preview && (
        <McpDialog
          title={t("mcp.confirmTitle")}
          busy={working}
          onClose={() => setPreview(null)}
        >
          <div className="modal-body">
            <p>{preview.context.projectName ?? t(pluginLayerKeys.user)}</p>
            {preview.paths.map((p) => (
              <p className="mono break-all" key={p}>
                {p}
              </p>
            ))}
            {preview.changes.map((c) => (
              <section key={`${c.layer}:${c.name}`} className="mcp-diff">
                <h3>
                  {c.name} · {t(pluginLayerKeys[c.layer])}
                </h3>
                <div>
                  <pre aria-label={t("mcp.before")}>{json(c.before)}</pre>
                  <pre aria-label={t("mcp.after")}>{json(c.after)}</pre>
                </div>
                {c.enabled !== null && (
                  <p>
                    {t("mcp.setTo", {
                      state: t(c.enabled ? "enabledState.enabled" : "enabledState.disabled"),
                    })}
                  </p>
                )}
              </section>
            ))}
            {preview.consequences.map((c) => (
              <p key={c}>{c}</p>
            ))}
          </div>
          <div className="modal-foot">
            <Button disabled={busy} onClick={() => void execute()}>
              {t("mcp.confirmWrite")}
            </Button>
          </div>
        </McpDialog>
      )}
      {runtime && (
        <McpDialog
          title={`${t(actionKeys[runtime.action])} · ${runtime.entry.name}`}
          busy={working}
          onClose={() => setRuntime(null)}
        >
          <div className="modal-body">
            <p>
              {scope === "global" ? t(pluginLayerKeys.user) : project?.displayName} ·{" "}
              {runtime.entry.name}
            </p>
            <p>
              {runtime.action === "check"
                ? t("mcp.runtimeNote.check")
                : runtime.action === "logout"
                  ? t("mcp.runtimeNote.logout")
                  : t("mcp.runtimeNote.login")}
            </p>
            {error && <p role="alert">{error}</p>}
          </div>
          <div className="modal-foot">
            <Button disabled={busy} onClick={() => void run()}>
              {t(actionKeys[runtime.action])}
            </Button>
            {working && (
              <Button
                variant="outline"
                onClick={() =>
                  void cancelMcpAction(host, context).catch((e) =>
                    setError(errorMessage(e) ?? t("mcp.error.generic")),
                  )
                }
              >
                {t("mcp.cancelOperation")}
              </Button>
            )}
          </div>
        </McpDialog>
      )}
    </section>
  );
}

function McpEditor({
  host,
  entry,
  targetLayer,
  busy,
  onSubmit,
}: {
  host: PluginHost;
  entry?: McpEntry;
  targetLayer: PluginLayer;
  busy: boolean;
  onSubmit: (changes: McpChange[]) => Promise<void>;
}) {
  const { t } = useTranslation("plugin");
  const original =
    entry?.definition.command || entry?.definition.url
      ? entry.definition
      : (entry?.effectiveDefinition ?? entry?.definition ?? {});
  const [name, setName] = useState(entry?.name ?? "");
  const [transport, setTransport] = useState(
    original.url ? String(original.type ?? "http") : "stdio",
  );
  const [address, setAddress] = useState(
    String(original.command ?? original.url ?? ""),
  );
  const [args, setArgs] = useState(json(original.args ?? []));
  const [env, setEnv] = useState(json(original.env ?? {}));
  const [headers, setHeaders] = useState(
    json(original[host === "codex" ? "http_headers" : "headers"] ?? {}),
  );
  const known = new Set([
    "command",
    "url",
    "type",
    "args",
    "env",
    "http_headers",
    "headers",
  ]);
  const [extra, setExtra] = useState(
    json(
      Object.fromEntries(
        Object.entries(original).filter(([key]) => !known.has(key)),
      ),
    ),
  );
  const [reveal, setReveal] = useState(false);
  const [error, setError] = useState<string>();
  async function submit(event: React.FormEvent) {
    event.preventDefault();
    setError(undefined);
    try {
      const definition: Record<string, unknown> = JSON.parse(extra);
      if (
        !definition ||
        Array.isArray(definition) ||
        typeof definition !== "object"
      )
        throw new Error(t("mcp.advancedMustBeObject"));
      const previousTransport = original.url ? "remote" : "stdio";
      if ((transport === "stdio" ? "stdio" : "remote") !== previousTransport) {
        const incompatible =
          transport === "stdio"
            ? [
                "bearer_token_env_var",
                "env_http_headers",
                "http_headers_helper",
                "http_headers_helper_env_vars",
                "oauth",
                "oauth_resource",
                "scopes",
                "auth",
              ]
            : ["env_vars", "cwd"];
        incompatible.forEach((key) => delete definition[key]);
      }
      if (transport === "stdio") {
        definition.command = address;
        definition.args = JSON.parse(args);
        definition.env = JSON.parse(env);
      } else {
        definition.url = address;
        definition[host === "codex" ? "http_headers" : "headers"] =
          JSON.parse(headers);
      }
      if (host === "claude") definition.type = transport;
      await onSubmit([
        {
          name,
          layer: targetLayer,
          definition,
          replace: !!entry && entry.layer === targetLayer,
        },
      ]);
    } catch (e) {
      setError(errorMessage(e) ?? t("mcp.error.generic"));
    }
  }
  return (
    <form onSubmit={submit}>
      <fieldset className="modal-body mcp-form" disabled={busy}>
        <p>{t("mcp.writeTo", { layer: t(pluginLayerKeys[targetLayer]) })}</p>
        <label>
          {t("mcp.serviceName")}
          <Input
            value={name}
            readOnly={!!entry}
            required
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label>
          {t("mcp.transport")}
          <select
            value={transport}
            onChange={(e) => {
              setTransport(e.target.value);
              setAddress("");
            }}
          >
            <option value="stdio">{t("mcp.transportStdio")}</option>
            <option value="http">{t("mcp.transportHttp")}</option>
            {host === "claude" && (
              <>
                <option value="sse">{t("mcp.transportSse")}</option>
                <option value="ws">{t("mcp.transportWs")}</option>
              </>
            )}
          </select>
        </label>
        <label>
          {transport === "stdio" ? t("mcp.commandLabel") : "URL"}
          <Input
            type={reveal ? "text" : "password"}
            autoComplete="off"
            value={address}
            required
            onChange={(e) => setAddress(e.target.value)}
          />
        </label>
        <label>
          <input
            type="checkbox"
            checked={reveal}
            onChange={(e) => setReveal(e.target.checked)}
          />
          {t("mcp.revealAdvanced")}
        </label>
        {reveal && (
          <>
            {transport === "stdio" ? (
              <>
                <label>
                  {t("mcp.argsLabel")}
                  <textarea
                    value={args}
                    onChange={(e) => setArgs(e.target.value)}
                  />
                </label>
                <label>
                  {t("mcp.envLabel")}
                  <textarea
                    value={env}
                    onChange={(e) => setEnv(e.target.value)}
                  />
                </label>
              </>
            ) : (
              <label>
                {t("mcp.headersLabel")}
                <textarea
                  value={headers}
                  onChange={(e) => setHeaders(e.target.value)}
                />
              </label>
            )}
            <label>
              {t("mcp.extraLabel")}
              <textarea
                value={extra}
                onChange={(e) => setExtra(e.target.value)}
              />
            </label>
          </>
        )}
        {error && <p role="alert">{error}</p>}
      </fieldset>
      <div className="modal-foot">
        <Button type="submit" disabled={busy}>
          {t("mcp.previewChanges")}
        </Button>
      </div>
    </form>
  );
}

interface ImportRow {
  name: string;
  definition: Record<string, unknown>;
  selected: boolean;
  action: string;
  renamed: string;
}
function McpImport({
  host,
  layer,
  entries,
  busy,
  onSubmit,
}: {
  host: PluginHost;
  layer: PluginLayer;
  entries: McpEntry[];
  busy: boolean;
  onSubmit: (changes: McpChange[]) => Promise<void>;
}) {
  const { t } = useTranslation("plugin");
  const [text, setText] = useState("");
  const [rows, setRows] = useState<ImportRow[]>([]);
  const [error, setError] = useState<string>();
  const [parsing, setParsing] = useState(false);
  async function parse() {
    setParsing(true);
    setError(undefined);
    try {
      setRows(
        (await parseMcpImport(host, text)).map(([name, definition]) => ({
          name,
          definition,
          selected: true,
          action: entries.some((e) => e.name === name && e.layer === layer)
            ? "skip"
            : "add",
          renamed: name,
        })),
      );
      setText("");
    } catch (e) {
      setError(errorMessage(e) ?? t("mcp.error.generic"));
    } finally {
      setParsing(false);
    }
  }
  function change(index: number, update: Partial<ImportRow>) {
    setRows(rows.map((r, i) => (i === index ? { ...r, ...update } : r)));
  }
  return (
    <>
      <fieldset className="modal-body mcp-form" disabled={busy || parsing}>
        <p>{t("mcp.importNote")}</p>
        <p>
          {t("mcp.formatLine", {
            format:
              host === "codex" ? t("mcp.formatCodex") : t("mcp.formatClaude"),
            layer: t(pluginLayerKeys[layer]),
          })}
        </p>
        {rows.length === 0 ? (
          <>
            <label>
              {t("mcp.rawConfig")}
              <textarea
                className="mono"
                rows={10}
                value={text}
                onChange={(e) => setText(e.target.value)}
              />
            </label>
            <Button
              type="button"
              variant="outline"
              onClick={() => void parse()}
              disabled={!text.trim() || parsing}
            >
              {t("mcp.parseConfig")}
            </Button>
          </>
        ) : (
          rows.map((row, i) => (
            <div className="mcp-import-row" key={i}>
              <label>
                <input
                  type="checkbox"
                  checked={row.selected}
                  onChange={(e) => change(i, { selected: e.target.checked })}
                />
                {row.name}
              </label>
              <select
                aria-label={t("mcp.conflictAction", { name: row.name })}
                value={row.action}
                onChange={(e) => change(i, { action: e.target.value })}
              >
                {!entries.some(
                  (e) => e.name === row.name && e.layer === layer,
                ) && <option value="add">{t("mcp.importAction.add")}</option>}
                <option value="skip">{t("mcp.importAction.skip")}</option>
                <option value="rename">{t("mcp.importAction.rename")}</option>
                <option value="replace">{t("mcp.importAction.replace")}</option>
              </select>
              {row.action === "rename" && (
                <Input
                  aria-label={t("mcp.newName", { name: row.name })}
                  value={row.renamed}
                  onChange={(e) => change(i, { renamed: e.target.value })}
                />
              )}
            </div>
          ))
        )}
        {error && <p role="alert">{error}</p>}
      </fieldset>
      <div className="modal-foot">
        <Button
          disabled={
            busy ||
            parsing ||
            !rows.some((r) => r.selected && r.action !== "skip")
          }
          onClick={() =>
            void onSubmit(
              rows
                .filter((r) => r.selected && r.action !== "skip")
                .map((r) => ({
                  name: r.action === "rename" ? r.renamed : r.name,
                  layer,
                  definition: r.definition,
                  replace: r.action === "replace",
                })),
            )
          }
        >
          {t("mcp.previewImport")}
        </Button>
      </div>
    </>
  );
}
