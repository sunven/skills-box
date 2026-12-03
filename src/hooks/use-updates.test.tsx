import { useCallback, useState, type PropsWithChildren } from "react";
import { act, renderHook, waitFor } from "@testing-library/react";
import {
  defaultScheduler,
  notifyManager,
  QueryClientProvider,
} from "@tanstack/react-query";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "../lib/query-client";
import { updateReportQueryKey } from "../lib/update-view";
import {
  GLOBAL_SCOPE,
  type AppError,
  type ProjectList,
  type ScopeId,
  type UpdateCheckResponse,
} from "../lib/types";
import {
  lastFullAttemptQueryKey,
  lastFullCheckQueryKey,
  updateCheckLifecycle,
  updateCheckStateQueryKey,
  updateCheckStatesQueryKey,
} from "../lib/update-check-lifecycle";
import { createFakeBackend, emptyUpdateReport } from "../test/fake-backend";
import {
  useCheckUpdates,
  useLastFullAttemptQuery,
  useLastFullCheckQuery,
  useSkillCheckCompletion,
  useUpdateReportQuery,
} from "./use-updates";

const PROJECT: ScopeId = "project:11111111-1111-4111-8111-111111111111";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (cause: unknown) => void;
  const promise = new Promise<T>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  return { promise, resolve, reject };
}

function setup() {
  const client = createQueryClient();
  client.setQueryData<ProjectList>(["projects"], {
    projects: [
      {
        id: PROJECT.slice("project:".length),
        root: "/tmp/project",
        displayName: "project",
        addedAt: 1,
        lastOpenedAt: 1,
        checkRevision: "initial",
        available: true,
      },
    ],
    lastActiveScope: PROJECT,
    warnings: [],
  });
  const wrapper = ({ children }: PropsWithChildren) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return { client, wrapper };
}

describe("Update check lifecycle", () => {
  it("deduplicates checks shared by hook instances within the same revision", async () => {
    const pending = deferred<UpdateCheckResponse>();
    const backend = createFakeBackend({
      commands: { check_updates: () => pending.promise },
    }).install();
    const { wrapper } = setup();
    const first = renderHook(() => useCheckUpdates(PROJECT), { wrapper });
    const second = renderHook(() => useCheckUpdates(PROJECT), { wrapper });
    act(() => {
      expect(first.result.current.mutate()).toBe(true);
      expect(second.result.current.mutate([`${PROJECT}/alpha`])).toBe(false);
    });
    await waitFor(() => expect(second.result.current.isPending).toBe(true));
    expect(backend.callsOf("check_updates")).toHaveLength(1);
    await act(async () => pending.resolve({ report: emptyUpdateReport() }));
    await waitFor(() => expect(first.result.current.isPending).toBe(false));
    expect(second.result.current.isPending).toBe(false);
  });

  it("clears reports and Last check in mounted observers on Relocate", async () => {
    const { client, wrapper } = setup();
    const report = emptyUpdateReport({ checkedAtEpochMs: 100 });
    client.setQueryData(updateReportQueryKey(PROJECT), report);
    client.setQueryData(lastFullCheckQueryKey(PROJECT), report);
    client.setQueryData(lastFullAttemptQueryKey(PROJECT), 100);
    client.setQueryData(updateCheckStateQueryKey(PROJECT), {
      candidateCount: 2,
    });
    client.setQueryData(updateCheckStatesQueryKey, {
      [PROJECT]: { candidateCount: 2 },
      global: { candidateCount: 3 },
    });
    const hook = renderHook(
      () => ({
        report: useUpdateReportQuery(PROJECT).data,
        lastCheck: useLastFullCheckQuery(PROJECT).data,
        lastAttempt: useLastFullAttemptQuery(PROJECT).data,
      }),
      { wrapper },
    );
    expect(hook.result.current.report).toEqual(report);
    act(() => updateCheckLifecycle(client).invalidate(PROJECT, "relocated"));
    await waitFor(() => expect(hook.result.current.report).toBeNull());
    expect(hook.result.current.lastCheck).toBeNull();
    expect(hook.result.current.lastAttempt).toBeNull();
    expect(client.getQueryData(updateCheckStateQueryKey(PROJECT))).toBeNull();
    expect(client.getQueryData(updateCheckStatesQueryKey)).toEqual({
      global: { candidateCount: 3 },
    });
  });

  it.each(["response", "error"] as const)(
    "ignores an old %s while the new revision is checking",
    async (completion) => {
      const old = deferred<UpdateCheckResponse>();
      const next = deferred<UpdateCheckResponse>();
      const backend = createFakeBackend({
        commands: {
          check_updates: ({ checkRevision }) =>
            checkRevision === "initial" ? old.promise : next.promise,
        },
      }).install();
      const { client, wrapper } = setup();
      const hook = renderHook(
        ({ revision }) => useCheckUpdates(PROJECT, revision),
        { wrapper, initialProps: { revision: "initial" } },
      );
      act(() => hook.result.current.mutate());
      act(() => updateCheckLifecycle(client).invalidate(PROJECT, "relocated"));
      hook.rerender({ revision: "relocated" });
      act(() => expect(hook.result.current.mutate()).toBe(true));
      await waitFor(() =>
        expect(backend.callsOf("check_updates")).toHaveLength(2),
      );
      await act(async () => {
        if (completion === "response")
          old.resolve({
            scope: PROJECT,
            checkRevision: "initial",
            report: emptyUpdateReport({ checkedAtEpochMs: 100 }),
          });
        else
          old.reject({
            code: "network.error",
            message: "old root failed",
            retryable: true,
          });
      });
      expect(hook.result.current.isPending).toBe(true);
      expect(hook.result.current.error).toBeNull();
      expect(client.getQueryData(updateReportQueryKey(PROJECT))).toBeNull();
      expect(client.getQueryData(lastFullAttemptQueryKey(PROJECT))).toBeNull();
      const report = emptyUpdateReport({ checkedAtEpochMs: 200 });
      await act(async () =>
        next.resolve({ scope: PROJECT, checkRevision: "relocated", report }),
      );
      await waitFor(() => expect(hook.result.current.isPending).toBe(false));
      expect(client.getQueryData(updateReportQueryKey(PROJECT))).toEqual(
        report,
      );
    },
  );

  it("does not recreate forgotten Project results when a response arrives", async () => {
    const pending = deferred<UpdateCheckResponse>();
    const backend = createFakeBackend({
      commands: { check_updates: () => pending.promise },
    }).install();
    const { client, wrapper } = setup();
    const hook = renderHook(() => useCheckUpdates(PROJECT), { wrapper });
    act(() => hook.result.current.mutate());
    act(() => updateCheckLifecycle(client).invalidate(PROJECT, null));
    await act(async () => pending.resolve({ report: emptyUpdateReport() }));
    await waitFor(() => expect(hook.result.current.isPending).toBe(false));
    expect(hook.result.current.error).toBeNull();
    expect(client.getQueryData(updateReportQueryKey(PROJECT))).toBeNull();
    act(() => expect(hook.result.current.mutate()).toBe(false));
    expect(backend.callsOf("check_updates")).toHaveLength(1);
  });

  it("settles an Invalidated check normally without publishing state", async () => {
    createFakeBackend({
      commands: {
        check_updates: () => ({
          invalidated: true,
          scope: PROJECT,
          checkRevision: "initial",
        }),
      },
    }).install();
    const { client, wrapper } = setup();
    const hook = renderHook(() => useCheckUpdates(PROJECT), { wrapper });
    act(() => hook.result.current.mutate());
    await waitFor(() => expect(hook.result.current.isPending).toBe(false));
    expect(hook.result.current.error).toBeNull();
    expect(client.getQueryData(updateReportQueryKey(PROJECT))).toBeUndefined();
    expect(
      client.getQueryData(lastFullAttemptQueryKey(PROJECT)),
    ).toBeUndefined();
  });

  it("writes a late response to its original Scope after switching", async () => {
    const pending = deferred<UpdateCheckResponse>();
    createFakeBackend({
      commands: { check_updates: () => pending.promise },
    }).install();
    const { client, wrapper } = setup();
    const hook = renderHook(({ scope }) => useCheckUpdates(scope), {
      wrapper,
      initialProps: { scope: GLOBAL_SCOPE as ScopeId },
    });
    act(() => hook.result.current.mutate());
    hook.rerender({ scope: PROJECT });
    const report = emptyUpdateReport({ checkedAtEpochMs: 100 });
    await act(async () => pending.resolve({ report }));
    await waitFor(() =>
      expect(client.getQueryData(updateReportQueryKey(GLOBAL_SCOPE))).toEqual(
        report,
      ),
    );
    expect(client.getQueryData(updateReportQueryKey(PROJECT))).toBeUndefined();
  });

  it("lets another Scope check while the first is pending", async () => {
    const first = deferred<UpdateCheckResponse>();
    const second = deferred<UpdateCheckResponse>();
    const backend = createFakeBackend({
      commands: {
        check_updates: ({ scope }) =>
          scope === GLOBAL_SCOPE ? first.promise : second.promise,
      },
    }).install();
    const { wrapper } = setup();
    const hook = renderHook(({ scope }) => useCheckUpdates(scope), {
      wrapper,
      initialProps: { scope: GLOBAL_SCOPE as ScopeId },
    });
    act(() => hook.result.current.mutate());
    await waitFor(() =>
      expect(backend.callsOf("check_updates")).toHaveLength(1),
    );
    hook.rerender({ scope: PROJECT });
    act(() => hook.result.current.mutate());
    await waitFor(() =>
      expect(backend.callsOf("check_updates")).toHaveLength(2),
    );
    await act(async () => first.resolve({ report: emptyUpdateReport() }));
    expect(hook.result.current.isPending).toBe(true);
    await act(async () => second.resolve({ report: emptyUpdateReport() }));
    await waitFor(() => expect(hook.result.current.isPending).toBe(false));
  });
});

function skillReport(name: string, error: AppError | null) {
  return emptyUpdateReport({
    skills: [{
      name,
      state: error ? "error" : "current",
      source: "acme/skills",
      ref: "main",
      lockHash: null,
      remoteHash: null,
      cached: false,
      lastSuccessAtEpochMs: null,
      previousState: null,
      error,
      note: null,
    }],
  });
}

function setupSkillObserver(scope: ScopeId, checkRevision?: string) {
  const { client, wrapper } = setup();
  const onComplete = vi.fn();
  const hook = renderHook(() => {
    const [name, observe] = useState<string | null>(null);
    const complete = useCallback((name: string, error: AppError | null) => {
      onComplete(name, error);
      observe(null);
    }, []);
    useSkillCheckCompletion({ scope, checkRevision, name, onComplete: complete });
    return { name, observe };
  }, { wrapper });
  return { ...hook, client, lifecycle: updateCheckLifecycle(client), onComplete };
}

function holdQueryNotifications() {
  const notifications: (() => void)[] = [];
  notifyManager.setScheduler((callback) => notifications.push(callback));
  return () => act(() => {
    for (const notify of notifications.splice(0)) notify();
  });
}

describe("Skill Update check completion", () => {
  const oldError: AppError = { message: "previous report failed", retryable: true };
  const reportError: AppError = { message: "source failed", retryable: true };
  const requestError: AppError = { message: "request failed", retryable: true };

  afterEach(() => notifyManager.setScheduler(defaultScheduler));

  it("waits for pending despite delayed notifications and prefers the request error", async () => {
    const pending = deferred<UpdateCheckResponse>();
    createFakeBackend({ commands: { check_updates: () => pending.promise } }).install();
    const flush = holdQueryNotifications();
    // Global checks ignore a Project revision, just as useCheckUpdates does.
    const hook = setupSkillObserver(GLOBAL_SCOPE, "unused-project-revision");
    hook.client.setQueryData(updateReportQueryKey(GLOBAL_SCOPE), skillReport("alpha", oldError));
    act(() => {
      expect(hook.lifecycle.start(GLOBAL_SCOPE, undefined, ["alpha"])).toBe(true);
      hook.result.current.observe("alpha");
    });
    expect(hook.lifecycle.readSkillCheck(GLOBAL_SCOPE, undefined, "alpha").isPending).toBe(true);
    expect(hook.onComplete).not.toHaveBeenCalled();
    await act(async () => pending.reject(requestError));
    expect(hook.onComplete).not.toHaveBeenCalled();
    flush();
    expect(hook.onComplete).toHaveBeenCalledExactlyOnceWith("alpha", requestError);
    expect(hook.result.current.name).toBeNull();
  });

  it.each([
    { result: "success", response: { report: skillReport("alpha", null) }, error: null },
    { result: "report error", response: { report: skillReport("alpha", reportError) }, error: reportError },
    { result: "omitted name", response: { report: skillReport("beta", null) }, error: oldError },
    { result: "empty report", response: { report: emptyUpdateReport() }, error: oldError },
    { result: "Invalidated check", response: { invalidated: true, scope: PROJECT, checkRevision: "initial" }, error: oldError },
    { result: "different Scope", response: { scope: GLOBAL_SCOPE, report: skillReport("alpha", null) }, error: oldError },
    { result: "different revision", response: { checkRevision: "other", report: skillReport("alpha", null) }, error: oldError },
  ] satisfies { result: string; response: UpdateCheckResponse; error: AppError | null }[])(
    "observes a fast $result using the current merged report",
    async ({ response, error }) => {
      createFakeBackend({ commands: { check_updates: () => response } }).install();
      const flush = holdQueryNotifications();
      // An omitted Project revision must observe the initial check identity.
      const hook = setupSkillObserver(PROJECT);
      hook.client.setQueryData(updateReportQueryKey(PROJECT), skillReport("alpha", oldError));
      await act(async () => {
        expect(hook.lifecycle.start(PROJECT, "initial", [`${PROJECT}/alpha`])).toBe(true);
      });
      expect(hook.lifecycle.readSkillCheck(PROJECT, "initial", "alpha").isPending).toBe(false);
      act(() => hook.result.current.observe("alpha"));
      // No scheduled Query notification has run; the post-render read still
      // sees the result even when pending never appeared in a committed render.
      expect(hook.onComplete).toHaveBeenCalledExactlyOnceWith("alpha", error);
      expect(hook.result.current.name).toBeNull();
      expect(hook.lifecycle.readSkillCheck(PROJECT, "initial", "alpha")).toEqual({
        isPending: false, error,
      });
      flush();
      expect(hook.onComplete).toHaveBeenCalledTimes(1);
    },
  );

  it("observes an immediate request failure without waiting for a pending render", async () => {
    createFakeBackend({ commands: { check_updates: () => { throw requestError; } } }).install();
    const flush = holdQueryNotifications();
    const hook = setupSkillObserver(GLOBAL_SCOPE);
    await act(async () => {
      hook.lifecycle.start(GLOBAL_SCOPE, undefined, ["alpha"]);
    });
    act(() => hook.result.current.observe("alpha"));
    expect(hook.onComplete).toHaveBeenCalledExactlyOnceWith("alpha", requestError);
    flush();
    expect(hook.onComplete).toHaveBeenCalledTimes(1);
  });

  it("settles without an error when the merged report has no matching name", async () => {
    createFakeBackend({
      commands: { check_updates: () => ({ report: skillReport("beta", reportError) }) },
    }).install();
    const hook = setupSkillObserver(GLOBAL_SCOPE);
    await act(async () => {
      hook.lifecycle.start(GLOBAL_SCOPE, undefined, ["alpha"]);
      hook.result.current.observe("alpha");
    });
    await waitFor(() => expect(hook.onComplete).toHaveBeenCalledExactlyOnceWith("alpha", null));
  });

  it("waits for a newer shared check started before the previous result is consumed", async () => {
    const first = deferred<UpdateCheckResponse>();
    const next = deferred<UpdateCheckResponse>();
    createFakeBackend({
      commands: { check_updates: ({ skillIds }) => skillIds ? first.promise : next.promise },
    }).install();
    const flush = holdQueryNotifications();
    const hook = setupSkillObserver(GLOBAL_SCOPE);
    act(() => {
      hook.lifecycle.start(GLOBAL_SCOPE, undefined, ["alpha"]);
      hook.result.current.observe("alpha");
    });
    await act(async () => first.resolve({ report: skillReport("alpha", oldError) }));
    expect(hook.onComplete).not.toHaveBeenCalled();
    act(() => expect(hook.lifecycle.start(GLOBAL_SCOPE, undefined)).toBe(true));
    flush();
    expect(hook.result.current.name).toBe("alpha");
    expect(hook.onComplete).not.toHaveBeenCalled();
    await act(async () => next.resolve({ report: skillReport("alpha", reportError) }));
    flush();
    expect(hook.onComplete).toHaveBeenCalledExactlyOnceWith("alpha", reportError);
  });

  it.each(["stop observing", "unmount"] as const)(
    "discards queued completion after %s while retaining the report",
    async (action) => {
      const pending = deferred<UpdateCheckResponse>();
      createFakeBackend({ commands: { check_updates: () => pending.promise } }).install();
      const flush = holdQueryNotifications();
      const hook = setupSkillObserver(GLOBAL_SCOPE);
      act(() => {
        hook.lifecycle.start(GLOBAL_SCOPE, undefined, ["alpha"]);
        hook.result.current.observe("alpha");
      });
      await act(async () => pending.resolve({ report: skillReport("alpha", reportError) }));
      if (action === "unmount") hook.unmount();
      else act(() => hook.result.current.observe(null));
      flush();
      expect(hook.onComplete).not.toHaveBeenCalled();
      expect(hook.lifecycle.readSkillCheck(GLOBAL_SCOPE, undefined, "alpha")).toEqual({
        isPending: false, error: reportError,
      });
    },
  );
});
