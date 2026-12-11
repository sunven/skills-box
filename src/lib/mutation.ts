import type { LeafKeys } from "../i18n/catalog";
import type { mutation } from "../i18n/locales/zh-CN/mutation";
import i18n from "../i18n";
import {
  batchTargetLabel,
  BATCH_SUCCESS_KEYS,
  type BatchResult,
} from "./batch";
//! One mutation surface for task state, results and refresh.
//!
//! CLI actions stream `TaskEvent`s and native actions complete a promise, but
//! every dialog needs the same lifecycle: start → progress → outcome, the same
//! failure shapes, and the cache invalidation that follows. This module
//! normalizes both drivers into one state machine so dialogs only keep their
//! confirmation, selection and wizard state.

import { useCallback, useReducer, useRef } from "react";
import type { MutableRefObject } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { asAppError, cancelTask, fallbackError } from "./api";
import { TASK_SKILL_STATUS_KEYS } from "./task-labels";
import type {
  AppError,
  MutationKind,
  ScopeId,
  TaskEvent,
  TaskPhase,
  TaskResult,
  TaskSkillStatus,
} from "./types";
import { refreshMutationQueries } from "./mutation-refresh";
import type { MutationRefreshOptions } from "./mutation-refresh";

export const MUTATION_KIND_KEYS = {
  native_plugin: "kind.native_plugin",
  independent_mcp: "kind.independent_mcp",
  install: "kind.install",
  update: "kind.update",
  uninstall: "kind.uninstall",
  batch: "kind.batch",
} as const satisfies Record<MutationKind, LeafKeys<typeof mutation>>;

export type MutationAction =
  | "install"
  | "update"
  | "uninstall"
  | "uninstall_agents"
  | "attach"
  | "detach"
  | "clean_records"
  | "restore"
  | "copy_to_project"
  | "copy_to_global"
  | "manage_add"
  | "manage_remove"
  | "project_add"
  | "project_relocate"
  | "project_forget"
  | "preview";

export type MutationOutcome = TaskResult["overall"];

export type MutationRowStatus = "success" | "skipped" | "failed";

/** The `row.*` half of the mutation catalog, which a row may name. */
export type MutationRowLabelKey = Extract<
  LeafKeys<typeof mutation>,
  `row.${string}`
>;

/** Untranslated row tag parts; the view composes the label at render time. */
export type MutationRowTag =
  | { kind: "agent"; agentName: string }
  | { kind: "copy" };

export interface MutationRow {
  /** Bare skill or target name as authored upstream. */
  name: string;
  /** Stable identity from `BatchTarget.key`; batch rows only. */
  rowKey?: string;
  /** Untranslated suffix tag; composed into the label at render time. */
  tag?: MutationRowTag;
  /** Normalized tone used for colors and retry eligibility. */
  status: MutationRowStatus;
  /** Catalog key for the row outcome; the view translates it at render. */
  statusKey: MutationRowLabelKey;
  /** Original CLI status; native rows leave it unset. */
  taskStatus?: TaskSkillStatus;
  error?: AppError;
  /** Upstream reason text; it outranks the catalog fallback. */
  reason?: string;
  /** Catalog fallback for `reason`; the view translates it at render. */
  reasonKey?: MutationRowLabelKey;
  backupPath?: string;
}

export interface MutationResultView {
  outcome: MutationOutcome;
  rows: MutationRow[];
  warnings: AppError[];
  backupPath?: string;
  logPath?: string;
  /** Scope the mutation affected; refresh policy prefers it over options. */
  scope?: ScopeId;
  checkRevision?: string;
  batch?: BatchResult;
}

const heading = (action: MutationAction) =>
  ({
    success: `heading.${action}.success`,
    partial: `heading.${action}.partial`,
    failed: `heading.${action}.failed`,
    cancelled: `heading.${action}.cancelled`,
  }) as const;

const HEADING_KEYS = {
  clean_records: heading("clean_records"),
  restore: heading("restore"),
  install: heading("install"),
  update: heading("update"),
  uninstall: heading("uninstall"),
  uninstall_agents: heading("uninstall_agents"),
  attach: heading("attach"),
  detach: heading("detach"),
  copy_to_project: heading("copy_to_project"),
  copy_to_global: heading("copy_to_global"),
  manage_add: heading("manage_add"),
  manage_remove: heading("manage_remove"),
  project_add: heading("project_add"),
  project_relocate: heading("project_relocate"),
  project_forget: heading("project_forget"),
  preview: heading("preview"),
} as const satisfies Record<
  MutationAction,
  Record<MutationOutcome, LeafKeys<typeof mutation>>
>;

export function mutationHeadingKey(
  action: MutationAction,
  outcome: MutationOutcome,
) {
  return HEADING_KEYS[action][outcome];
}

function normalizedRowStatus(status: TaskSkillStatus): MutationRowStatus {
  switch (status) {
    case "failed":
      return "failed";
    case "skipped":
      return "skipped";
    default:
      return "success";
  }
}

/**
 * Display label for one result row. `copyTag` is translated by the caller at
 * render time; the row keeps its parts untranslated until then (ADR-0045).
 */
export function mutationRowLabel(row: MutationRow, copyTag: string): string {
  return batchTargetLabel(
    {
      name: row.name,
      agentName: row.tag?.kind === "agent" ? row.tag.agentName : null,
      operation: row.tag?.kind === "copy" ? "copy" : undefined,
    },
    copyTag,
  );
}

export function normalizeTaskResult(result: TaskResult): MutationResultView {
  return {
    outcome: result.overall,
    batch: result.batch,
    rows: result.batch
      ? result.batch.rows.map((row) => ({
          name: row.name,
          rowKey: row.key,
          tag: row.agentName
            ? ({ kind: "agent", agentName: row.agentName } as const)
            : row.operation === "copy"
              ? ({ kind: "copy" } as const)
              : undefined,
          status:
            row.status === "not_executed" ? ("skipped" as const) : row.status,
          statusKey:
            row.status === "success"
              ? row.operation === "attach" ? "row.attached" : BATCH_SUCCESS_KEYS[result.batch!.action]
              : row.status === "failed"
                ? "row.failed"
                : row.status === "skipped"
                  ? "row.skipped"
                  : "row.not_executed",
          error: row.error ?? undefined,
          reason: row.reason ?? undefined,
          reasonKey:
            row.status === "not_executed"
              ? ("row.notExecutedFallback" as const)
              : undefined,
          backupPath: row.backupPath ?? undefined,
        }))
      : result.skills.map((skill) => ({
      name: skill.name,
      status: normalizedRowStatus(skill.status),
      statusKey: TASK_SKILL_STATUS_KEYS[skill.status],
      taskStatus: skill.status,
      error: skill.error,
      backupPath: skill.backupPath,
    })),
    warnings: result.warnings,
    backupPath: result.backupPath,
    logPath: result.logPath,
    scope: result.scope,
  };
}

export interface PromiseMutationResult {
  rows: MutationRow[];
  warnings?: AppError[];
  backupPath?: string;
  logPath?: string;
  /** Scope the native action affected; refresh policy prefers it. */
  scope?: ScopeId;
  checkRevision?: string;
  /** Optional terminal message; the progress message is kept otherwise. */
  message?: string;
}

export function normalizePromiseResult(
  value: PromiseMutationResult,
): MutationResultView {
  const failed = value.rows.filter((row) => row.status === "failed").length;
  const succeeded = value.rows.some((row) => row.status === "success");
  return {
    outcome: failed === 0 ? "success" : succeeded ? "partial" : "failed",
    rows: value.rows,
    warnings: value.warnings ?? [],
    backupPath: value.backupPath,
    logPath: value.logPath,
    scope: value.scope,
    checkRevision: value.checkRevision,
  };
}

export interface TaskEventDriver {
  kind: "task";
  total: number;
  message: string;
  launch: (onEvent: (event: TaskEvent) => void) => Promise<string>;
}

export interface PromiseProgress {
  completed?: number;
  total?: number;
  message?: string;
}

export interface PromiseDriver {
  kind: "promise";
  total: number;
  message: string;
  indeterminate: boolean;
  run: (
    report: (progress: PromiseProgress) => void,
  ) => Promise<PromiseMutationResult>;
}

export type MutationDriver = TaskEventDriver | PromiseDriver;

export function taskEventDriver(
  options: Omit<TaskEventDriver, "kind">,
): TaskEventDriver {
  return { kind: "task", ...options };
}

export function promiseDriver(
  options: Omit<PromiseDriver, "kind">,
): PromiseDriver {
  return { kind: "promise", ...options };
}

export interface MutationState {
  running: boolean;
  phase: TaskPhase | null;
  completed: number;
  total: number;
  message: string;
  indeterminate: boolean;
  cancelling: boolean;
  taskId: string | null;
  result: MutationResultView | null;
  error: AppError | null;
  startError: AppError | null;
}

export function initialMutationState(): MutationState {
  return {
    running: false,
    phase: null,
    completed: 0,
    total: 1,
    message: "",
    indeterminate: false,
    cancelling: false,
    taskId: null,
    result: null,
    error: null,
    startError: null,
  };
}

export type MutationRunAction =
  | {
      type: "start";
      total: number;
      message: string;
      indeterminate: boolean;
    }
  | { type: "taskId"; taskId: string }
  | {
      type: "progress";
      phase: TaskPhase | null;
      completed?: number;
      total?: number;
      message?: string;
    }
  | {
      type: "terminal";
      phase: TaskPhase | null;
      message?: string;
      completed?: number;
      total?: number;
      result: MutationResultView | null;
    }
  | {
      type: "failed";
      phase: TaskPhase | null;
      message?: string;
      error: AppError;
    }
  | { type: "startFailed"; error: AppError }
  | { type: "startError"; error: AppError | null }
  | { type: "cancelling"; value: boolean }
  | { type: "cancelRejected"; message: string }
  | { type: "cancelFailed"; error: AppError }
  | { type: "reset" };

export function mutationRunReducer(
  state: MutationState,
  action: MutationRunAction,
): MutationState {
  switch (action.type) {
    case "start":
      return {
        ...initialMutationState(),
        running: true,
        total: action.total,
        message: action.message,
        indeterminate: action.indeterminate,
      };
    case "taskId":
      return { ...state, taskId: action.taskId };
    case "progress":
      return {
        ...state,
        phase: action.phase ?? state.phase,
        completed: action.completed ?? state.completed,
        total: action.total ?? state.total,
        message: action.message || state.message,
      };
    case "terminal":
      return {
        ...state,
        running: false,
        cancelling: false,
        phase: action.phase,
        completed: action.completed ?? state.completed,
        total: action.total ?? state.total,
        message: action.message || state.message,
        result: action.result,
        error: null,
      };
    case "failed":
      return {
        ...state,
        running: false,
        cancelling: false,
        phase: action.phase,
        message: action.message || state.message,
        error: action.error,
      };
    case "startFailed":
      return {
        ...state,
        running: false,
        phase: null,
        startError: action.error,
      };
    case "startError":
      return { ...state, startError: action.error };
    case "cancelling":
      return { ...state, cancelling: action.value };
    case "cancelRejected":
      return { ...state, error: fallbackError(action.message) };
    case "cancelFailed":
      return { ...state, error: action.error };
    case "reset":
      return initialMutationState();
  }
}

export interface MutationOptions extends MutationRefreshOptions {
  /** Shown when a task fails or a native promise rejects without an error. */
  fallbackFailure: string;
  /** Shown when a task invoke rejects before a task exists. */
  fallbackStart: string;
  /** Read-only observers (preview wizard steps) for each task event. */
  onEvent?: (event: TaskEvent) => void;
}

export interface MutationHandle {
  state: MutationState;
  /** Latest state for one-time callbacks (focus traps, close handlers). */
  stateRef: MutableRefObject<MutationState>;
  /** Resolves with the normalized outcome, or `null` on failure/reset. */
  start: (driver: MutationDriver) => Promise<MutationResultView | null>;
  cancel: (fallbackMessage?: string) => Promise<void>;
  reset: () => void;
  canClose: () => boolean;
  /** Best-effort cancellation and reset; false leaves the run unchanged. */
  requestClose: (companions?: readonly MutationHandle[]) => boolean;
  /** Local validation error, shown before a task exists. */
  setStartError: (error: AppError | null) => void;
}

export function useMutation(options: MutationOptions): MutationHandle {
  const queryClient = useQueryClient();
  const [state, reducerDispatch] = useReducer(
    mutationRunReducer,
    undefined,
    initialMutationState,
  );
  const stateRef = useRef(state);
  const dispatch = useCallback((action: MutationRunAction) => {
    // Close and cancel can run before React renders a queued transition.
    stateRef.current = mutationRunReducer(stateRef.current, action);
    reducerDispatch(action);
  }, []);
  const runSeq = useRef(0);
  const resolverRef = useRef<
    ((result: MutationResultView | null) => void) | null
  >(null);
  const optionsRef = useRef(options);
  optionsRef.current = options;

  const settle = useCallback(
    (
      seq: number,
      result: MutationResultView | null,
      refreshOptions: MutationRefreshOptions,
    ) => {
      if (runSeq.current !== seq) return;
      const resolve = resolverRef.current;
      resolverRef.current = null;
      refreshMutationQueries(queryClient, refreshOptions, result);
      resolve?.(result);
    },
    [queryClient],
  );

  const handleTaskEvent = useCallback(
    (
      seq: number,
      event: TaskEvent,
      refreshOptions: MutationRefreshOptions,
    ) => {
      if (runSeq.current !== seq) return;
      optionsRef.current.onEvent?.(event);
      const fallback = optionsRef.current.fallbackFailure;
      switch (event.phase) {
        case "completed":
        case "cancelled": {
          const result = event.result
            ? normalizeTaskResult(event.result)
            : null;
          dispatch({
            type: "terminal",
            phase: event.phase,
            message: event.message,
            completed: event.completed,
            total: event.total,
            result,
          });
          settle(seq, result, refreshOptions);
          return;
        }
        case "failed":
          dispatch({
            type: "failed",
            phase: event.phase,
            message: event.message,
            error: event.error ?? fallbackError(fallback),
          });
          settle(seq, null, refreshOptions);
          return;
        default:
          dispatch({
            type: "progress",
            phase: event.phase,
            completed: event.completed,
            total: event.total,
            message: event.message,
          });
      }
    },
    [dispatch, settle],
  );

  const start = useCallback(
    (driver: MutationDriver): Promise<MutationResultView | null> => {
      const seq = ++runSeq.current;
      // Refresh belongs to the submitted operation even if the dialog rerenders.
      const refreshOptions: MutationRefreshOptions = { ...optionsRef.current };
      const previous = resolverRef.current;
      resolverRef.current = null;
      previous?.(null);
      dispatch({
        type: "start",
        total: driver.total,
        message: driver.message,
        indeterminate: driver.kind === "promise" && driver.indeterminate,
      });

      return new Promise<MutationResultView | null>((resolve) => {
        resolverRef.current = resolve;

        if (driver.kind === "task") {
          void (async () => {
            try {
              const taskId = await driver.launch((event) =>
                handleTaskEvent(seq, event, refreshOptions),
              );
              if (runSeq.current !== seq) {
                void cancelTask(taskId).catch(() => {
                  // The dialog moved on; the backend will finish or reject it.
                });
                return;
              }
              dispatch({ type: "taskId", taskId });
            } catch (error) {
              if (runSeq.current !== seq) return;
              dispatch({
                type: "startFailed",
                error:
                  asAppError(error) ??
                  fallbackError(optionsRef.current.fallbackStart),
              });
              resolverRef.current = null;
              resolve(null);
            }
          })();
          return;
        }

        void (async () => {
          try {
            const value = await driver.run((progress) => {
              if (runSeq.current !== seq) return;
              dispatch({
                type: "progress",
                phase: null,
                completed: progress.completed,
                total: progress.total,
                message: progress.message,
              });
            });
            if (runSeq.current !== seq) return;
            const result = normalizePromiseResult(value);
            dispatch({
              type: "terminal",
              phase: null,
              message: value.message,
              result,
            });
            settle(seq, result, refreshOptions);
          } catch (error) {
            if (runSeq.current !== seq) return;
            dispatch({
              type: "failed",
              phase: null,
              error:
                asAppError(error) ??
                fallbackError(optionsRef.current.fallbackFailure),
            });
            settle(seq, null, refreshOptions);
          }
        })();
      });
    },
    [dispatch, handleTaskEvent, settle],
  );

  const cancel = useCallback(
    async (fallbackMessage?: string) => {
      const message =
        fallbackMessage ?? i18n.t("fallback.cancel", { ns: "mutation" });
      const current = stateRef.current;
      if (!current.running || !current.taskId || current.cancelling) return;
      const seq = runSeq.current;
      const isCurrent = () =>
        runSeq.current === seq &&
        stateRef.current.running &&
        stateRef.current.taskId === current.taskId;
      dispatch({ type: "cancelling", value: true });
      try {
        const ack = await cancelTask(current.taskId);
        if (!isCurrent()) return;
        if (!ack.accepted) {
          dispatch({
            type: "cancelRejected",
            message: ack.message ?? message,
          });
        }
      } catch (error) {
        if (!isCurrent()) return;
        dispatch({
          type: "cancelFailed",
          error: asAppError(error) ?? fallbackError(message),
        });
      } finally {
        if (isCurrent()) dispatch({ type: "cancelling", value: false });
      }
    },
    [dispatch],
  );

  const reset = useCallback(() => {
    runSeq.current += 1;
    const resolve = resolverRef.current;
    resolverRef.current = null;
    resolve?.(null);
    dispatch({ type: "reset" });
  }, [dispatch]);

  const canClose = useCallback(() => {
    const current = stateRef.current;
    if (!current.running) return true;
    if (optionsRef.current.action === "preview") return true;
    return (
      optionsRef.current.action === "install" && current.phase === "preparing"
    );
  }, []);

  const requestClose = useCallback(
    (companions: readonly MutationHandle[] = []) => {
      const participants = [{ stateRef, canClose, reset }, ...companions];
      if (participants.some((handle) => !handle.canClose())) return false;
      const active = participants.find(
        (handle) => handle.stateRef.current.running,
      );
      const taskId = active?.stateRef.current.taskId;
      if (taskId) {
        void cancelTask(taskId).catch(() => {
          // Closure does not wait for the backend cancellation window.
        });
      }
      for (const handle of participants) handle.reset();
      return true;
    },
    [canClose, reset],
  );

  const setStartError = useCallback(
    (error: AppError | null) => {
    dispatch({ type: "startError", error });
  },
    [dispatch],
  );

  return {
    state,
    stateRef,
    start,
    cancel,
    reset,
    canClose,
    requestClose,
    setStartError,
  };
}
