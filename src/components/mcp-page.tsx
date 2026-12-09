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
import { useModalFocus } from "../hooks/use-modal-focus";
import { Button } from "./ui/button";
import { Input } from "./ui/input";

const errorMessage = (error: unknown) =>
  typeof error === "string"
    ? error
    : error instanceof Error
      ? error.message
      : "操作未完成，请重新读取配置。";
const actionLabels: Record<McpRuntimeAction, string> = {
  check: "检测连接",
  login: "登录授权",
  logout: "退出授权",
};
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
            关闭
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
      setError(errorMessage(e));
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
      setError(errorMessage(e));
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
      setError(errorMessage(e));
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
    <section className="mcp-page" aria-label="独立 MCP">
      <div className="agent-resource-toolbar">
        <h3>独立 MCP</h3>
        <div className="flex flex-wrap gap-2">
          {host === "claude" && scope !== "global" && (
            <label className="native-layer-control">
              新增配置层
              <select
                aria-label="新增 MCP 配置层"
                value={layer}
                disabled={busy}
                onChange={(e) => setLayer(e.target.value as PluginLayer)}
              >
                <option value="project">项目共享</option>
                <option value="local">仅自己在此项目</option>
              </select>
            </label>
          )}
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={() => void query.refetch()}
          >
            重新读取
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={busy || !snapshot}
            onClick={() => setImporting(true)}
          >
            粘贴配置
          </Button>
          <Button
            size="sm"
            disabled={busy || !snapshot}
            onClick={() => setEditor({})}
          >
            添加 MCP
          </Button>
        </div>
      </div>
      {host === "claude" && scope === "global" && (
        <p className="notice">
          Claude Code 的启停设置按项目保存，选择项目后可操作开关。
        </p>
      )}
      {data?.cliError && (
        <p className="notice">
          {data.cliError} 配置文件仍可管理，检测与授权需要安装宿主 CLI。
        </p>
      )}
      {snapshot?.warnings.map((w) => (
        <p className="notice" key={w}>
          {w}
        </p>
      ))}
      {query.isPending && <p role="status">正在读取 MCP 配置…</p>}
      {(error || query.isError) && (
        <p role="alert" className="notice">
          {error ?? errorMessage(query.error)}
        </p>
      )}
      {(message || data?.operation?.message) && (
        <p role="status" className="notice">
          {message ?? data?.operation?.message}
        </p>
      )}
      {data?.operation?.inCurrentContext === false && (
        <p className="notice">
          上次操作属于 {data.operation.context.projectRoot ?? "全局"}
          ，请核对该来源的记录。
        </p>
      )}
      {data?.operation?.canCancel && (
        <Button
          variant="outline"
          onClick={() =>
            void cancelMcpAction(host, context).catch((e) =>
              setError(errorMessage(e)),
            )
          }
        >
          取消正在执行的检测或授权
        </Button>
      )}
      {outcome && (
        <div className="notice">
          {outcome.items.map((item) => (
            <p key={`${item.layer}:${item.name}`}>
              {item.name} · {t(pluginLayerKeys[item.layer])} · {item.status}
            </p>
          ))}
          <p className="mono break-all">备份目录 {outcome.backupDirectory}</p>
        </div>
      )}
      {working && <p role="status">正在执行操作，请等待宿主返回结果…</p>}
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
                {inherited ? "来源" : ""} · 已配置 ·{" "}
                {entry.enabled === null
                  ? "启用状态未知"
                  : entry.enabled
                    ? "启用"
                    : "禁用"}{" "}
                ·{" "}
                {entry.effective === null
                  ? "生效关系未知"
                  : entry.effective
                    ? "当前配置来源"
                    : "被更高层覆盖"}
              </p>
              <p className="mono break-all">{entry.path}</p>
              {entry.readOnlyReason && <p>{entry.readOnlyReason}</p>}
              <p>
                最近检测 ·{" "}
                {latest
                  ? `${formatDateTime(latest.checkedAt)} · ${latest.message}${latest.fingerprint !== snapshot.fingerprint ? "（配置已变更，请重新检测）" : ""}`
                  : "尚未检测"}
              </p>
              <p>
                最近授权操作 ·{" "}
                {authorization
                  ? `${formatDateTime(authorization.checkedAt)} · ${authorization.message}`
                  : "尚无记录"}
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
                {inherited ? "创建项目覆盖" : "编辑"}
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
                  {entry.enabled ? "禁用" : "启用"}
                  {host === "claude" ? "此项目" : ""}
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
                    ? "移除覆盖，恢复继承"
                    : "移除配置"}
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
                  {actionLabels[action]}
                </Button>
              ))}
            </div>
          </article>
        );
      })}
      {snapshot?.entries.length === 0 && (
        <p className="empty-state">此 Agent 尚无独立 MCP 配置。</p>
      )}
      {editor && (
        <McpDialog
          title={editor.entry ? "编辑 MCP" : "添加 MCP"}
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
          title="导入原生 MCP 配置"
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
          title="确认 MCP 配置变更"
          busy={working}
          onClose={() => setPreview(null)}
        >
          <div className="modal-body">
            <p>{preview.context.projectName ?? "全局"}</p>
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
                  <pre aria-label="变更前">{json(c.before)}</pre>
                  <pre aria-label="变更后">{json(c.after)}</pre>
                </div>
                {c.enabled !== null && (
                  <p>设置为{c.enabled ? "启用" : "禁用"}</p>
                )}
              </section>
            ))}
            {preview.consequences.map((c) => (
              <p key={c}>{c}</p>
            ))}
          </div>
          <div className="modal-foot">
            <Button disabled={busy} onClick={() => void execute()}>
              确认写入
            </Button>
          </div>
        </McpDialog>
      )}
      {runtime && (
        <McpDialog
          title={`${actionLabels[runtime.action]} · ${runtime.entry.name}`}
          busy={working}
          onClose={() => setRuntime(null)}
        >
          <div className="modal-body">
            <p>
              {scope === "global" ? "全局" : project?.displayName} ·{" "}
              {runtime.entry.name}
            </p>
            <p>
              {runtime.action === "check"
                ? "检测将启动此上下文的 MCP 服务或访问远程服务，宿主可能同时初始化其他已启用的 MCP。"
                : runtime.action === "logout"
                  ? "退出授权可能影响使用同一凭据的其他配置和项目。配置定义保留。"
                  : "调用宿主授权流程，可能打开浏览器。完成后返回此处核对结果。"}
            </p>
            {error && <p role="alert">{error}</p>}
          </div>
          <div className="modal-foot">
            <Button disabled={busy} onClick={() => void run()}>
              {actionLabels[runtime.action]}
            </Button>
            {working && (
              <Button
                variant="outline"
                onClick={() =>
                  void cancelMcpAction(host, context).catch((e) =>
                    setError(errorMessage(e)),
                  )
                }
              >
                取消操作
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
        throw new Error("高级字段必须是 JSON 对象。");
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
      setError(errorMessage(e));
    }
  }
  return (
    <form onSubmit={submit}>
      <fieldset className="modal-body mcp-form" disabled={busy}>
        <p>写入 {t(pluginLayerKeys[targetLayer])}</p>
        <label>
          服务名称
          <Input
            value={name}
            readOnly={!!entry}
            required
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label>
          传输方式
          <select
            value={transport}
            onChange={(e) => {
              setTransport(e.target.value);
              setAddress("");
            }}
          >
            <option value="stdio">本地命令（stdio）</option>
            <option value="http">远程 HTTP</option>
            {host === "claude" && (
              <>
                <option value="sse">远程 SSE</option>
                <option value="ws">远程 WebSocket</option>
              </>
            )}
          </select>
        </label>
        <label>
          {transport === "stdio" ? "命令" : "URL"}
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
          显示参数、环境变量及高级配置
        </label>
        {reveal && (
          <>
            {transport === "stdio" ? (
              <>
                <label>
                  参数（JSON 数组）
                  <textarea
                    value={args}
                    onChange={(e) => setArgs(e.target.value)}
                  />
                </label>
                <label>
                  环境变量（JSON 对象）
                  <textarea
                    value={env}
                    onChange={(e) => setEnv(e.target.value)}
                  />
                </label>
              </>
            ) : (
              <label>
                请求头（JSON 对象）
                <textarea
                  value={headers}
                  onChange={(e) => setHeaders(e.target.value)}
                />
              </label>
            )}
            <label>
              其他原生字段（JSON 对象）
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
          预览变更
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
      setError(errorMessage(e));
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
        <p>仅导入命名的 MCP 条目，完整配置文件中的其他设置将跳过。</p>
        <p>
          {host === "codex"
            ? "Codex TOML · [mcp_servers.名称]"
            : 'Claude JSON · { "mcpServers": { … } }'}{" "}
          · 写入{t(pluginLayerKeys[layer])}
        </p>
        {rows.length === 0 ? (
          <>
            <label>
              原生配置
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
              解析配置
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
                aria-label={`${row.name} 冲突处理`}
                value={row.action}
                onChange={(e) => change(i, { action: e.target.value })}
              >
                {!entries.some(
                  (e) => e.name === row.name && e.layer === layer,
                ) && <option value="add">添加</option>}
                <option value="skip">跳过</option>
                <option value="rename">重命名</option>
                <option value="replace">替换</option>
              </select>
              {row.action === "rename" && (
                <Input
                  aria-label={`${row.name} 新名称`}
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
          预览导入
        </Button>
      </div>
    </>
  );
}
