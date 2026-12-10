import { describe, expect, it } from "vitest";
import {
  initialMutationState,
  mutationHeadingKey,
  mutationRowLabel,
  mutationRunReducer,
  normalizePromiseResult,
  normalizeTaskResult,
} from "./mutation";
import type { TaskResult } from "./types";

function taskResult(
  overall: TaskResult["overall"],
  skills: TaskResult["skills"] = [],
): TaskResult {
  return {
    action: "update",
    overall,
    skills,
    warnings: [],
    startedAt: 1,
    finishedAtEpochMs: 2,
    backupPath: "/tmp/backups/task",
    logPath: "/tmp/logs/operations.jsonl",
  };
}

describe("mutation normalization", () => {
  it("projects CLI task results without losing status vocabulary", () => {
    const result = normalizeTaskResult(
      taskResult("partial", [
        {
          name: "alpha",
          status: "updated",
          backupPath: "/tmp/backups/alpha",
        },
        {
          name: "beta",
          status: "failed",
          error: { message: "boom", retryable: true },
        },
        { name: "gamma", status: "skipped" },
      ]),
    );

    expect(result).toMatchObject({
      outcome: "partial",
      backupPath: "/tmp/backups/task",
      logPath: "/tmp/logs/operations.jsonl",
    });
    expect(result.rows).toEqual([
      {
        name: "alpha",
        status: "success",
        statusKey: "row.updated",
        taskStatus: "updated",
        backupPath: "/tmp/backups/alpha",
        error: undefined,
      },
      {
        name: "beta",
        status: "failed",
        statusKey: "row.failed",
        taskStatus: "failed",
        error: { message: "boom", retryable: true },
        backupPath: undefined,
      },
      {
        name: "gamma",
        status: "skipped",
        statusKey: "row.skipped",
        taskStatus: "skipped",
        error: undefined,
        backupPath: undefined,
      },
    ]);
  });

  it("keeps batch row labels untranslated until render", () => {
    const result = normalizeTaskResult({
      action: "update",
      overall: "partial",
      skills: [],
      warnings: [],
      startedAt: 1,
      finishedAtEpochMs: 2,
      batch: {
        action: "copy_to_project",
        rows: [
          {
            key: "k1",
            skillId: "s1",
            name: "alpha",
            agentId: "a1",
            agentName: "Claude Code",
            eligible: true,
            reason: null,
            localModification: "clean",
            deletesCopy: false,
            paths: [],
            operation: "attach",
            status: "success",
            error: null,
            backupPath: null,
          },
          {
            key: "k2",
            skillId: "s2",
            name: "beta",
            agentId: null,
            agentName: null,
            eligible: true,
            reason: null,
            localModification: "clean",
            deletesCopy: false,
            paths: [],
            operation: "copy",
            status: "not_executed",
            error: null,
            backupPath: null,
          },
        ],
      },
    });

    expect(result.rows).toEqual([
      {
        name: "alpha",
        rowKey: "k1",
        tag: { kind: "agent", agentName: "Claude Code" },
        status: "success",
        statusKey: "row.attached",
        error: undefined,
        reason: undefined,
        reasonKey: undefined,
        backupPath: undefined,
      },
      {
        name: "beta",
        rowKey: "k2",
        tag: { kind: "copy" },
        status: "skipped",
        statusKey: "row.not_executed",
        error: undefined,
        reason: undefined,
        reasonKey: "row.notExecutedFallback",
        backupPath: undefined,
      },
    ]);
    expect(mutationRowLabel(result.rows[0]!, "Copy to project")).toBe(
      "alpha · Claude Code",
    );
    expect(mutationRowLabel(result.rows[1]!, "Copy to project")).toBe(
      "beta · Copy to project",
    );
  });

  it("derives a native outcome from its rows", () => {
    expect(
      normalizePromiseResult({
        rows: [{ name: "a", status: "success", statusKey: "row.attached" }],
      }).outcome,
    ).toBe("success");
    expect(
      normalizePromiseResult({
        rows: [
          { name: "a", status: "success", statusKey: "row.attached" },
          { name: "b", status: "failed", statusKey: "row.attach_failed" },
        ],
      }).outcome,
    ).toBe("partial");
    expect(
      normalizePromiseResult({
        rows: [{ name: "b", status: "failed", statusKey: "row.attach_failed" }],
      }).outcome,
    ).toBe("failed");
  });

  it("labels every action and outcome without reusing CLI wording", () => {
    expect(mutationHeadingKey("install", "success")).toBe("heading.install.success");
    expect(mutationHeadingKey("update", "partial")).toBe("heading.update.partial");
    expect(mutationHeadingKey("uninstall", "failed")).toBe("heading.uninstall.failed");
    expect(mutationHeadingKey("attach", "failed")).toBe("heading.attach.failed");
    expect(mutationHeadingKey("detach", "success")).toBe("heading.detach.success");
    expect(mutationHeadingKey("manage_add", "success")).toBe("heading.manage_add.success");
    expect(mutationHeadingKey("manage_remove", "failed")).toBe("heading.manage_remove.failed");
  });
});

describe("mutation lifecycle", () => {
  it("tracks task progress and settles on a terminal event", () => {
    let state = mutationRunReducer(initialMutationState(), {
      type: "start",
      total: 2,
      message: "正在准备更新…",
      indeterminate: false,
    });
    expect(state).toMatchObject({
      running: true,
      total: 2,
      message: "正在准备更新…",
      error: null,
      startError: null,
    });

    state = mutationRunReducer(state, {
      type: "progress",
      phase: "backup",
      completed: 1,
      message: "备份中",
    });
    expect(state).toMatchObject({
      running: true,
      phase: "backup",
      completed: 1,
      message: "备份中",
    });

    const result = normalizeTaskResult(taskResult("success"));
    state = mutationRunReducer(state, {
      type: "terminal",
      phase: "completed",
      message: "更新完成",
      result,
    });
    expect(state).toMatchObject({
      running: false,
      phase: "completed",
      message: "更新完成",
      result,
    });
  });

  it("keeps backend errors and client fallbacks distinct", () => {
    let state = mutationRunReducer(initialMutationState(), {
      type: "start",
      total: 1,
      message: "正在准备更新…",
      indeterminate: false,
    });
    state = mutationRunReducer(state, {
      type: "failed",
      phase: "failed",
      error: { code: "cli.timeout", message: "超时", retryable: true },
    });
    expect(state.error).toEqual({
      code: "cli.timeout",
      message: "超时",
      retryable: true,
    });

    state = mutationRunReducer(state, {
      type: "startFailed",
      error: { message: "无法开始更新。", retryable: false },
    });
    expect(state).toMatchObject({
      running: false,
      phase: null,
      startError: { message: "无法开始更新。", retryable: false },
    });
  });

  it("sets and clears a local start error", () => {
    let state = mutationRunReducer(initialMutationState(), {
      type: "startError",
      error: { message: "请输入公开 GitHub 仓库。", retryable: false },
    });
    expect(state.startError).toEqual({
      message: "请输入公开 GitHub 仓库。",
      retryable: false,
    });

    state = mutationRunReducer(state, { type: "startError", error: null });
    expect(state.startError).toBeNull();
  });
});
