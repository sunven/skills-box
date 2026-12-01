import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import App from "./App";
import { createQueryClient } from "./lib/query-client";
import { updateReportQueryKey } from "./lib/update-view";
import { createFakeBackend, type FakeBackendOptions } from "./test/fake-backend";
import { attachment, makeSkill, makeSnapshot } from "./test/inventory-fixtures";
import type { UpdateCheckReport } from "./lib/types";

function result(
  name: string,
  state: "path_missing" | "current",
): UpdateCheckReport["skills"][number] {
  return {
    name,
    source: "acme/skills",
    ref: "main",
    lockHash: "a".repeat(40),
    remoteHash: state === "current" ? "b".repeat(40) : null,
    state,
    cached: false,
    lastSuccessAtEpochMs: Date.now(),
    previousState: null,
    error: null,
    note:
      state === "path_missing"
        ? "来源中已找不到记录的 skillPath，可能已被删除或移动。"
        : null,
  };
}

const report: UpdateCheckReport = {
  skills: [
    result("alpha", "path_missing"),
    result("beta", "path_missing"),
    result("gamma", "current"),
  ],
  sources: [],
  checkedAtEpochMs: Date.now(),
  lastSuccessAtEpochMs: Date.now(),
  skippedSourceCount: 0,
  cachedSourceCount: 0,
  warnings: [],
};

function setup(options: FakeBackendOptions = {}) {
  const updateReport = options.data?.updateReport ?? report;
  const backend = createFakeBackend({
    autoTasks: true,
    ...options,
    data: {
      snapshot: makeSnapshot({
        skills: [
          makeSkill({
            name: "alpha",
            attachments: [attachment("claude-code", "link", "~/.claude/skills/alpha")],
          }),
          makeSkill({
            name: "beta",
            canonicalPath: "~/.agents/skills/beta",
            localModification: "modified",
            attachments: [attachment("claude-code", "link", "~/.claude/skills/beta")],
          }),
          makeSkill({ name: "gamma", canonicalPath: "~/.agents/skills/gamma" }),
        ],
      }),
      updateReport,
      ...options.data,
    },
  }).install();
  const client = createQueryClient();
  client.setQueryData(updateReportQueryKey("global"), updateReport);
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  );
  return backend;
}

async function openAnomalies(total: number) {
  fireEvent.click(
    await screen.findByRole("button", { name: new RegExp(`异常提示：异常 ${total}`) }),
  );
  return screen.getByRole("dialog", { name: "异常提示" });
}

describe("源路径缺失 skill 的一键清理", () => {
  it("opens the shared batch uninstall dialog with every missing-source skill preselected", async () => {
    const backend = setup();
    const dialog = await openAnomalies(2);
    expect(within(dialog).getByText("alpha · 源路径缺失")).toBeInTheDocument();
    expect(within(dialog).getByText("beta · 源路径缺失")).toBeInTheDocument();

    fireEvent.click(
      within(dialog).getByRole("button", { name: "清理源路径缺失 skill" }),
    );
    expect(
      screen.queryByRole("dialog", { name: "异常提示" }),
    ).not.toBeInTheDocument();

    const submit = await screen.findByRole("button", {
      name: "确认完全卸载 (2)",
    });
    expect(submit).toBeDisabled();
    expect(
      screen.getByText("存在本地改动，卸载将删除这些改动。"),
    ).toBeInTheDocument();
    expect(backend.count("start_batch")).toBe(0);

    const previews = backend.callsOf("preview_batch");
    const lastPreview = previews[previews.length - 1];
    expect(lastPreview?.payload.scope).toBe("global");
    expect(lastPreview?.payload.request.skillIds).toEqual(["alpha", "beta"]);
    expect(lastPreview?.payload.request.agentIds).toEqual([]);

    fireEvent.click(screen.getByRole("checkbox", { name: "确认批量卸载" }));
    await waitFor(() => expect(submit).toBeEnabled());
    fireEvent.click(submit);
    await screen.findByTestId("batch-result");
    expect(backend.count("start_batch")).toBe(1);

    await waitFor(() =>
      expect(
        screen.queryByRole("checkbox", { name: "选择 skill alpha" }),
      ).not.toBeInTheDocument(),
    );
    expect(
      screen.getByRole("checkbox", { name: "选择 skill gamma" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /异常提示：异常/ }),
    ).not.toBeInTheDocument();
  });

  it("hides the cleanup entry when no skill is missing its source path", async () => {
    setup({
      data: {
        snapshot: makeSnapshot({
          skills: [makeSkill({ name: "gamma", canonicalPath: "~/.agents/skills/gamma" })],
          anomalies: {
            ...makeSnapshot().anomalies,
            total: 1,
            stale: { count: 1, examples: ["ghost"] },
          },
        }),
        updateReport: { ...report, skills: [result("gamma", "current")] },
      },
    });
    const dialog = await openAnomalies(1);
    expect(within(dialog).getByText("源路径缺失")).toBeInTheDocument();
    expect(
      within(dialog).queryByRole("button", { name: "清理源路径缺失 skill" }),
    ).not.toBeInTheDocument();
  });
});
