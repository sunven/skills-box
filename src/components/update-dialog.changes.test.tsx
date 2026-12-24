import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClientProvider } from "@tanstack/react-query";
import { describe, expect, it, vi } from "vitest";
import { UpdateDialog } from "./update-dialog";
import { createQueryClient } from "../lib/query-client";
import { selectUpdateDialog } from "../lib/update-view";
import { createFakeBackend } from "../test/fake-backend";
import { makeSnapshot, makeUpdateViewSkill } from "../test/inventory-fixtures";
import type { UpdateChangePreview } from "../lib/types";

function changePreview(overrides: Partial<UpdateChangePreview> = {}): UpdateChangePreview {
  return {
    id: "changes-1",
    commandPreview: {
      id: "pinned-1",
      entries: [
        {
          name: "alpha",
          command: "npx -y skills@latest add 'owner/repo#0123456789abcdef0123456789abcdef01234567' -s alpha -a universal -y --json",
          reason: null,
        },
      ],
    },
    skill: "alpha",
    scope: "global",
    source: "owner/repo",
    reference: "main",
    evidence: { kind: "git", label: "commit 0123456789ab · main" },
    generatedAt: 1_765_000_000_000,
    localFingerprint: "a".repeat(64),
    targetFingerprint: "b".repeat(64),
    stats: { added: 1, modified: 1, removed: 0 },
    files: [
      {
        path: "SKILL.md",
        change: "modified",
        binary: false,
        metadata: [],
        lines: [
          { kind: "context", oldLine: 1, newLine: 1, text: "---" },
          { kind: "remove", oldLine: 2, newLine: null, text: "old" },
          { kind: "add", oldLine: null, newLine: 2, text: "new" },
        ],
        note: null,
      },
      {
        path: "scripts/new.sh",
        change: "added",
        binary: false,
        metadata: [],
        lines: [{ kind: "add", oldLine: null, newLine: 1, text: "#!/bin/sh" }],
        note: null,
      },
    ],
    truncated: false,
    truncatedNote: null,
    stagingCommand: null,
    ...overrides,
  };
}

type FakeCommands = NonNullable<
  NonNullable<Parameters<typeof createFakeBackend>[0]>["commands"]
>;

function renderDialog(commands: FakeCommands = {}) {
  const skill = makeUpdateViewSkill({
    name: "alpha",
    source: "owner/repo",
    update: "update",
  });
  const snapshot = makeSnapshot({ skills: [skill] });
  const backend = createFakeBackend({ data: { snapshot }, commands }).install();
  const view = selectUpdateDialog({
    mode: "single",
    skills: [skill],
    agents: snapshot.agents,
    summary: { candidates: [skill], skipped: [] },
    singleName: skill.name,
  });
  render(
    <QueryClientProvider client={createQueryClient()}>
      <UpdateDialog open scope="global" view={view} onClose={vi.fn()} />
    </QueryClientProvider>,
  );
  return backend;
}

async function openChanges() {
  const button = await screen.findByTestId("update-view-changes");
  await waitFor(() => expect(button).toBeEnabled());
  fireEvent.click(button);
}

describe("update change preview", () => {
  it("shows loading, then the target evidence, stats and default SKILL.md diff", async () => {
    let resolve!: (preview: UpdateChangePreview) => void;
    const deferred = new Promise<UpdateChangePreview>((done) => {
      resolve = done;
    });
    const backend = renderDialog({ preview_update_changes: () => deferred });
    await openChanges();
    expect(screen.getByTestId("update-changes-loading")).toBeInTheDocument();
    await act(async () => resolve(changePreview()));
    expect(await screen.findByTestId("update-changes")).toBeInTheDocument();
    expect(screen.getByTestId("update-changes-target")).toHaveTextContent(
      "commit 0123456789ab · main",
    );
    expect(screen.getByTestId("update-changes-stats")).toHaveTextContent("新增 1");
    // SKILL.md is selected by default.
    expect(screen.getByTestId("update-diff")).toHaveTextContent("old");
    expect(screen.getByTestId("update-diff")).toHaveTextContent("new");
    fireEvent.click(screen.getByRole("button", { name: /scripts\/new\.sh/ }));
    expect(screen.getByTestId("update-diff")).toHaveTextContent("#!/bin/sh");
    expect(backend.callsOf("preview_update_changes")[0]!.payload).toMatchObject({
      scope: "global",
      skillId: "alpha",
    });
  });

  it("starts with the pinned preview and the change binding after returning", async () => {
    const backend = renderDialog({ preview_update_changes: () => changePreview() });
    await openChanges();
    await screen.findByTestId("update-changes");
    fireEvent.click(screen.getByRole("button", { name: "返回确认" }));
    expect(screen.getByTestId("update-pinned-command")).toHaveTextContent(
      "owner/repo#0123456789abcdef0123456789abcdef01234567",
    );
    const start = screen.getByRole("button", { name: "开始更新" });
    await waitFor(() => expect(start).toBeEnabled());
    fireEvent.click(start);
    await waitFor(() => expect(backend.callsOf("start_update")).toHaveLength(1));
    const payload = backend.callsOf("start_update")[0]!.payload;
    expect(payload).toMatchObject({
      skillIds: ["alpha"],
      previewId: "pinned-1",
    });
    expect(payload).not.toHaveProperty("changePreviewId");
  });

  it("separates preparation failures from no changes and lets the user retry", async () => {
    let fail = true;
    const backend = renderDialog({
      preview_update_changes: () => {
        if (fail) {
          throw {
            code: "verify.failed",
            message: "无法准备更新差异预览。",
            retryable: true,
          };
        }
        return changePreview({
          stats: { added: 0, modified: 0, removed: 0 },
          files: [],
          id: "changes-empty",
        });
      },
    });
    await openChanges();
    expect(await screen.findByTestId("update-changes-error")).toHaveTextContent(
      "无法准备变更预览",
    );
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(await screen.findByTestId("update-changes-empty")).toHaveTextContent(
      "本地内容与目标内容一致",
    );
    expect(backend.callsOf("preview_update_changes")).toHaveLength(2);
  });

  it("requires a fresh preview after a changed-command rejection", async () => {
    let reject = true;
    const backend = renderDialog({
      preview_update_changes: () => changePreview(),
      start_update: (args, fake) => {
        if (reject) {
          reject = false;
          throw {
            code: "cli.command_changed",
            message: "执行命令已变化，请查看刷新后的命令并再次执行。",
            retryable: true,
          };
        }
        return fake.dispatch("start_update", args);
      },
    });
    await openChanges();
    await screen.findByTestId("update-changes");
    fireEvent.click(screen.getByRole("button", { name: "返回确认" }));
    const start = screen.getByRole("button", { name: "开始更新" });
    await waitFor(() => expect(start).toBeEnabled());
    fireEvent.click(start);
    expect(await screen.findByTestId("update-changes-stale")).toHaveTextContent(
      "请重新查看变更",
    );
    expect(screen.getByRole("button", { name: "开始更新" })).toBeDisabled();
    await openChanges();
    await screen.findByTestId("update-changes");
    fireEvent.click(screen.getByRole("button", { name: "返回确认" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "开始更新" })).toBeEnabled(),
    );
    expect(screen.queryByTestId("update-changes-stale")).not.toBeInTheDocument();
    expect(backend.callsOf("preview_update_changes")).toHaveLength(2);
  });

  it("ignores a preparation result after the user cancels it", async () => {
    let resolve!: (preview: UpdateChangePreview) => void;
    const deferred = new Promise<UpdateChangePreview>((done) => {
      resolve = done;
    });
    renderDialog({ preview_update_changes: () => deferred });
    await openChanges();
    fireEvent.click(screen.getByRole("button", { name: "取消准备" }));
    await act(async () => resolve(changePreview()));
    expect(screen.queryByTestId("update-changes")).not.toBeInTheDocument();
    expect(screen.getByTestId("update-single-confirm")).toBeInTheDocument();
  });
  it("retries after task.busy with the same preview handle without re-preparing", async () => {
    let busy = true;
    const backend = renderDialog({
      preview_update_changes: () => changePreview(),
      start_update: (args, fake) => {
        if (busy) {
          busy = false;
          throw {
            code: "task.busy",
            message: "另一个任务正在运行。",
            retryable: true,
          };
        }
        return fake.dispatch("start_update", args);
      },
    });
    await openChanges();
    await screen.findByTestId("update-changes");
    fireEvent.click(screen.getByRole("button", { name: "返回确认" }));
    const start = screen.getByRole("button", { name: "开始更新" });
    await waitFor(() => expect(start).toBeEnabled());
    fireEvent.click(start);
    expect(await screen.findByTestId("update-start-error")).toHaveTextContent(
      "另一个任务正在运行",
    );
    const startAgain = screen.getByRole("button", { name: "开始更新" });
    await waitFor(() => expect(startAgain).toBeEnabled());
    fireEvent.click(startAgain);
    await waitFor(() => expect(backend.callsOf("start_update")).toHaveLength(2));
    const ids = backend.callsOf("start_update").map((call) => call.payload.previewId);
    expect(ids).toEqual(["pinned-1", "pinned-1"]);
    expect(backend.callsOf("preview_update_changes")).toHaveLength(1);
  });
});
