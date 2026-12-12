import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { expect, it } from "vitest";
import App from "./App";
import { createQueryClient } from "./lib/query-client";
import type { UpdateCheckReport, UpdateSkillResult } from "./lib/types";
import { createFakeBackend } from "./test/fake-backend";
import { attachment, makeSkill, makeSnapshot } from "./test/inventory-fixtures";

async function findAgentRow(name: string): Promise<HTMLElement> {
  const rows = await screen.findAllByTestId("agent-skill-row");
  const found = rows.find(
    (candidate) => candidate.getAttribute("data-skill-name") === name,
  );
  if (!found) throw new Error(`missing agent skill row ${name}`);
  return found;
}

function rowNames(scope: HTMLElement): (string | null)[] {
  return within(scope)
    .queryAllByTestId("agent-skill-row")
    .map((row) => row.getAttribute("data-skill-name"));
}

function updateResult(
  name: string,
  state: UpdateSkillResult["state"],
): UpdateSkillResult {
  return {
    name,
    source: "acme/skills",
    ref: "main",
    lockHash: "a".repeat(40),
    remoteHash: "b".repeat(40),
    state,
    cached: false,
    lastSuccessAtEpochMs: 1,
    previousState: null,
    error: null,
    note: null,
  };
}

function updateReport(skills: UpdateSkillResult[]): UpdateCheckReport {
  return {
    skills,
    sources: [],
    checkedAtEpochMs: 1,
    lastSuccessAtEpochMs: 1,
    skippedSourceCount: 0,
    cachedSourceCount: 0,
    warnings: [],
  };
}

it("opens an Agent and presents its attached skills through the Agents entry", async () => {
  createFakeBackend({
    data: {
      snapshot: makeSnapshot({
        skills: [
          makeSkill({
            name: "codex-guide",
            attachments: [attachment("codex", "native")],
          }),
        ],
      }),
    },
  }).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Agents" }));
  const navigation = await screen.findByRole("navigation", { name: "Agents" });
  fireEvent.click(within(navigation).getByRole("button", { name: /Codex/ }));
  expect(await findAgentRow("codex-guide")).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: "MCP" })).toBeInTheDocument();
});

it("previews and saves a native MCP definition without running a connection check", async () => {
  const backend = createFakeBackend().install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Agents" }));
  fireEvent.click(await screen.findByRole("tab", { name: "MCP" }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "添加 MCP" })).toBeEnabled(),
  );
  fireEvent.click(screen.getByRole("button", { name: "添加 MCP" }));
  const dialog = await screen.findByRole("dialog", { name: "添加 MCP" });
  fireEvent.change(within(dialog).getByLabelText("服务名称"), {
    target: { value: "local-docs" },
  });
  fireEvent.change(within(dialog).getByLabelText("命令"), {
    target: { value: "docs-server" },
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "预览变更" }));
  fireEvent.click(await screen.findByRole("button", { name: "确认写入" }));
  expect(
    await screen.findByText("local-docs", { selector: "strong" }),
  ).toBeInTheDocument();
  expect(backend.callsOf("run_mcp_action")).toHaveLength(0);
  expect(
    backend.callsOf("prepare_mcp")[0].payload.request.changes[0],
  ).toMatchObject({
    name: "local-docs",
    layer: "user",
    definition: { command: "docs-server" },
  });
});

it("keeps inherited MCP edits in the selected project and preserves plugin ownership", async () => {
  const { discoveryProject } = await import("./test/discovery-fixtures");
  const backend = createFakeBackend({
    data: {
      projects: {
        projects: [discoveryProject],
        lastActiveScope: `project:${discoveryProject.id}`,
        warnings: [],
      },
    },
    commands: {
      read_mcp: ({ host, context }) => ({
        host,
        context: {
          ...context,
          projectRoot: discoveryProject.root,
          projectName: discoveryProject.displayName,
          revision: discoveryProject.checkRevision ?? null,
        },
        snapshot: {
          entries: [
            {
              name: "docs",
              layer: "user",
              path: "/fixture/user/config",
              definition: { url: "https://docs.invalid/mcp" },
              enabled: true,
              effective: true,
            },
          ],
          fingerprint: "one",
          warnings: [],
        },
        cliAvailable: false,
        cliError: "未找到 Codex CLI",
        operation: null,
      }),
      prepare_mcp: ({ request }) => ({
        token: "project-preview",
        context: {
          ...request.context,
          projectRoot: discoveryProject.root,
          projectName: discoveryProject.displayName,
          revision: null,
        },
        paths: [`${discoveryProject.root}/.codex/config.toml`],
        changes: [],
        consequences: [],
      }),
    },
  }).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "切换到全局" })).toHaveAttribute(
      "aria-pressed",
      "false",
    ),
  );
  fireEvent.click(screen.getByRole("button", { name: "Agents" }));
  fireEvent.click(await screen.findByRole("tab", { name: "MCP" }));
  fireEvent.click(await screen.findByRole("button", { name: "创建项目覆盖" }));
  fireEvent.click(await screen.findByRole("button", { name: "预览变更" }));
  await screen.findByRole("dialog", { name: "确认 MCP 配置变更" });
  expect(backend.callsOf("prepare_mcp")[0].payload.request).toMatchObject({
    context: { scope: `project:${discoveryProject.id}`, layer: "project" },
    changes: [{ name: "docs", layer: "project", replace: false }],
  });
  fireEvent.click(screen.getByRole("button", { name: "关闭" }));
  fireEvent.click(screen.getByRole("tab", { name: "Skills" }));
  fireEvent.click(
    (await screen.findAllByRole("button", { name: "管理所属插件" }))[0],
  );
  expect(await screen.findByRole("tab", { name: "Plugins" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  expect(
    await screen.findByRole("dialog", { name: /workspace-tools/ }),
  ).toBeInTheDocument();
});

it("keeps global pack impact and navigation bound to an inherited Skill", async () => {
  const { discoveryProject } = await import("./test/discovery-fixtures");
  const { packSnapshot } = await import("./test/expert-pack-fixtures");
  const snapshot = packSnapshot(["codex"]);
  const backend = createFakeBackend({
    data: {
      projects: {
        projects: [discoveryProject],
        lastActiveScope: `project:${discoveryProject.id}`,
        warnings: [],
      },
    },
    commands: {
      get_inventory: ({ scope }) =>
        makeSnapshot({
          skills:
            scope === "global"
              ? [
                  makeSkill({
                    name: snapshot.workflowName,
                    attachments: [attachment("codex", "native")],
                  }),
                ]
              : [],
        }),
      list_local_packs: ({ scope }) =>
        scope === "global" ? [{ snapshot, complete: false, skills: [] }] : [],
    },
  }).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "切换到全局" })).toHaveAttribute(
      "aria-pressed",
      "false",
    ),
  );
  fireEvent.click(screen.getByRole("button", { name: "Agents" }));
  fireEvent.click(
    await screen.findByRole("button", {
      name: `更多操作 ${snapshot.workflowName}`,
    }),
  );
  const menu = screen.getByRole("menu", {
    name: `${snapshot.workflowName} 的操作`,
  });
  fireEvent.click(
    within(menu).getByRole("menuitem", { name: "从所有 Agent 完整卸载" }),
  );
  expect(
    await screen.findByText("此操作会影响以下专家包的完整性："),
  ).toBeInTheDocument();
  expect(
    screen.getByText(snapshot.displayName, { selector: "p" }),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "取消" }));
  fireEvent.click(await findAgentRow(snapshot.workflowName));
  fireEvent.click(
    await screen.findByRole("button", {
      name: `专家包 · ${snapshot.displayName}`,
    }),
  );
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "切换到全局" })).toHaveAttribute(
      "aria-pressed",
      "true",
    ),
  );
  const scopeCalls = backend.callsOf("set_active_scope");
  expect(scopeCalls[scopeCalls.length - 1]?.payload).toMatchObject({
    scope: "global",
  });
});

it("shows a connection result only on the source that was checked", async () => {
  const { McpPage } = await import("./components/mcp-page");
  const { discoveryProject } = await import("./test/discovery-fixtures");
  createFakeBackend({
    commands: {
      read_mcp: ({ host, context }) => ({
        host,
        context: {
          ...context,
          projectRoot: discoveryProject.root,
          projectName: discoveryProject.displayName,
          revision: null,
        },
        snapshot: {
          fingerprint: "same",
          warnings: [],
          entries: [
            {
              name: "docs",
              layer: "user",
              path: "/global/config",
              definition: { url: "http://global.invalid" },
              enabled: true,
              effective: false,
            },
            {
              name: "docs",
              layer: "project",
              path: "/project/config",
              definition: { url: "http://project.invalid" },
              enabled: true,
              effective: true,
            },
          ],
        },
        cliAvailable: true,
        cliError: null,
        operation: null,
      }),
      run_mcp_action: () => ({
        name: "docs",
        status: "connected",
        message: "项目端点已连接",
        checkedAt: Date.now(),
        fingerprint: "same",
      }),
    },
  }).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <McpPage
        host="codex"
        scope={`project:${discoveryProject.id}`}
        project={discoveryProject}
        disabled={false}
      />
    </QueryClientProvider>,
  );
  const projectRow = (await screen.findByText("/project/config")).closest(
    "article",
  )!;
  fireEvent.click(within(projectRow).getByRole("button", { name: "检测连接" }));
  fireEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", {
      name: "检测连接",
    }),
  );
  await waitFor(() => expect(projectRow).toHaveTextContent("项目端点已连接"));
  expect(
    screen.getByText("/global/config").closest("article"),
  ).not.toHaveTextContent("项目端点已连接");
});

it("filters an agent's skills by search and update status", async () => {
  createFakeBackend({
    data: {
      snapshot: makeSnapshot({
        skills: [
          makeSkill({
            name: "alpha",
            description: "Alpha 描述",
            source: "acme/skills",
            attachments: [attachment("codex", "native")],
          }),
          makeSkill({
            name: "beta",
            description: "Beta 描述",
            source: "other/repo",
            attachments: [attachment("codex", "native")],
          }),
        ],
      }),
      updateReport: () =>
        updateReport([
          updateResult("alpha", "update"),
          updateResult("beta", "current"),
        ]),
    },
  }).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Agents" }));
  const scope = await screen.findByRole("region", { name: "全局 Skills" });
  await within(scope).findAllByTestId("agent-skill-row");
  expect(within(scope).getByText("2 个 skill")).toBeInTheDocument();

  const search = within(scope).getByRole("textbox", {
    name: "搜索 skill、来源或描述",
  });
  fireEvent.change(search, { target: { value: "other/repo" } });
  await waitFor(() =>
    expect(rowNames(scope)).toEqual(["beta"]),
  );
  expect(within(scope).getByText("1 个 skill")).toBeInTheDocument();

  fireEvent.change(search, { target: { value: "" } });
  fireEvent.click(within(scope).getByRole("button", { name: "检查更新" }));
  await within(scope).findByText("可更新");
  fireEvent.change(within(scope).getByRole("combobox", { name: "状态筛选" }), {
    target: { value: "update" },
  });
  await waitFor(() => expect(rowNames(scope)).toEqual(["alpha"]));
});
