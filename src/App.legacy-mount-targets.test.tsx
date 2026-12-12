import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import App from "./App";
import { API_COMMANDS, type ApiCommand } from "./lib/api";
import { createQueryClient } from "./lib/query-client";
import {
  createFakeBackend,
  type FakeBackend,
  type FakeBackendOptions,
  type FakeTask,
} from "./test/fake-backend";
import { healthyReport } from "./test/fixtures";
import {
  attachment,
  claudeAgent,
  codexAgent,
  geminiAgent,
  makeSkill,
  makeSnapshot,
} from "./test/inventory-fixtures";
import type {
  DetectedAgent,
  InventoryAgent,
  PreviewSummary,
  TaskEvent,
  TaskPhase,
} from "./lib/types";

const LEGACY_ID = "codex-legacy";
const LEGACY_NAME = "Codex（旧目录）";

const legacyAgent: InventoryAgent = {
  id: LEGACY_ID,
  displayName: LEGACY_NAME,
  universal: false,
  shared: false,
  globalSkillsDir: "~/.codex/skills",
  origin: "builtin",
  detected: true,
};
const agentsWithLegacy: InventoryAgent[] = [
  claudeAgent,
  geminiAgent,
  codexAgent,
  legacyAgent,
];
const legacyDetected: DetectedAgent = {
  id: LEGACY_ID,
  displayName: LEGACY_NAME,
  globalSkillsDir: "~/.codex/skills",
  universal: false,
};

function setup(options: FakeBackendOptions = {}): FakeBackend {
  const backend = createFakeBackend({
    ...options,
    data: {
      snapshot: makeSnapshot({
        agents: agentsWithLegacy,
        skills: [makeSkill({ name: "alpha", attachments: [attachment("claude-code")] })],
      }),
      ...options.data,
    },
  }).install();
  render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
  return backend;
}

async function select(name: string) {
  fireEvent.click(
    await screen.findByRole("checkbox", { name: `选择 skill ${name}` }),
  );
}

function expectNoLegacyInBatchRequests(backend: FakeBackend) {
  const calls = backend.callsOf("preview_batch");
  expect(calls.length).toBeGreaterThan(0);
  for (const call of calls) {
    expect(call.payload.request.agentIds).not.toContain(LEGACY_ID);
  }
}

describe("legacy Codex directory is not a new mount target", () => {
  it("hides the legacy target in the global attach dialog and never submits it", async () => {
    const backend = setup();
    await select("alpha");
    fireEvent.click(screen.getByRole("button", { name: "批量挂载到 Agent" }));
    const dialog = await screen.findByTestId("batch-dialog");
    expect(
      within(dialog).queryByRole("checkbox", { name: `选择 Agent ${LEGACY_NAME}` }),
    ).not.toBeInTheDocument();
    expect(
      within(dialog).getByRole("checkbox", { name: "选择 Agent Claude Code" }),
    ).toBeInTheDocument();
    await waitFor(() => expect(backend.callsOf("preview_batch").length).toBeGreaterThan(0));
    expectNoLegacyInBatchRequests(backend);
  });

  it("does not preselect the legacy target when mounting from the Codex agent page", async () => {
    const backend = setup();
    fireEvent.click(screen.getByRole("button", { name: "Agents" }));
    const navigation = await screen.findByRole("navigation", { name: "Agents" });
    fireEvent.click(within(navigation).getByRole("button", { name: /Codex/ }));
    fireEvent.click(await screen.findByRole("button", { name: "挂载已有 Skill" }));
    fireEvent.click(await screen.findByRole("button", { name: "更多操作 alpha" }));
    const menu = await screen.findByRole("menu", { name: "alpha 的操作" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: "挂载到 Codex" }));
    const dialog = await screen.findByTestId("batch-dialog");
    expect(
      within(dialog).queryByRole("checkbox", { name: `选择 Agent ${LEGACY_NAME}` }),
    ).not.toBeInTheDocument();
    await waitFor(() => expect(backend.callsOf("preview_batch").length).toBeGreaterThan(0));
    expectNoLegacyInBatchRequests(backend);
  });

  it("keeps the legacy target available for per-agent removal", async () => {
    setup({
      data: {
        snapshot: makeSnapshot({
          agents: agentsWithLegacy,
          skills: [
            makeSkill({
              name: "alpha",
              attachments: [
                attachment("claude-code"),
                attachment(LEGACY_ID, "link", `~/.codex/skills/alpha`),
              ],
            }),
          ],
        }),
      },
    });
    await select("alpha");
    fireEvent.click(screen.getByRole("button", { name: "批量卸载" }));
    fireEvent.click(screen.getByRole("radio", { name: "按 Agent 移除" }));
    const dialog = await screen.findByTestId("batch-dialog");
    expect(
      within(dialog).getByRole("checkbox", { name: `选择 Agent ${LEGACY_NAME}` }),
    ).toBeInTheDocument();
  });

  it("omits the legacy target from the install wizard agent step", async () => {
    const backend = setup({
      data: {
        environment: healthyReport({ agents: [...healthyReport().agents, legacyDetected] }),
      },
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "安装 skill" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "安装 skill" }));
    const dialog = await screen.findByTestId("install-wizard");
    fireEvent.change(within(dialog).getByLabelText("仓库来源"), {
      target: { value: "https://github.com/acme/skills" },
    });
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "预览仓库" })).toBeEnabled(),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "预览仓库" }));
    await waitFor(() =>
      expect(
        backend.tasks.some((task) => task.command === API_COMMANDS.startPreview),
      ).toBe(true),
    );
    const task = lastTask(backend, API_COMMANDS.startPreview);
    act(() => task.emit(previewCompleted({
      source: "acme/skills",
      parseFailed: false,
      noSkills: false,
      skills: [{ name: "alpha", description: "Alpha" }],
    })));
    await within(dialog).findByLabelText("选择 Claude Code");
    expect(
      within(dialog).queryByLabelText(`选择 ${LEGACY_NAME}`),
    ).not.toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "下一步" }));
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "开始安装" })).toBeEnabled(),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "开始安装" }));
    await waitFor(() => expect(backend.count(API_COMMANDS.startInstall)).toBe(1));
    const request = backend.callsOf(API_COMMANDS.startInstall)[0]!.payload
      .request as { agents: string[] };
    expect(request.agents).not.toContain(LEGACY_ID);
  });
});

function lastTask(backend: FakeBackend, command: ApiCommand): FakeTask {
  const matching = backend.tasks.filter((task) => task.command === command);
  const task = matching[matching.length - 1];
  if (!task) throw new Error(`task ${command} is not available`);
  return task;
}

function taskEvent(phase: TaskPhase, overrides: Partial<TaskEvent> = {}): TaskEvent {
  return { taskId: "task-2", phase, message: "", ...overrides };
}

function previewCompleted(summary: PreviewSummary): TaskEvent {
  return taskEvent("completed", {
    message: "预览完成",
    completed: Math.max(1, summary.skills.length),
    total: Math.max(1, summary.skills.length),
    result: {
      action: "preview",
      overall: "success",
      skills: [],
      warnings: [],
      startedAt: 0,
      finishedAtEpochMs: 1,
      preview: summary,
    },
  });
}
