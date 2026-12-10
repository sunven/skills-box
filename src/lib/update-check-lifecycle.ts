import type { QueryClient } from "@tanstack/react-query";
import i18n from "../i18n";
import { asAppError, checkUpdates, fallbackError } from "./api";
import {
  GLOBAL_SCOPE,
  type AppError,
  type ProjectList,
  type ScopeId,
  type UpdateCheckReport,
} from "./types";
import { projectForScope, projectsQueryKey, projectScope } from "./scope";
import { mergeUpdateReports, updateReportQueryKey } from "./update-view";

export const updateCheckStateQueryKey = (scope: ScopeId) =>
  ["updateCheckState", scope] as const;
export const updateCheckStatesQueryKey = ["updateCheckStates"] as const;
export const lastFullCheckQueryKey = (scope: ScopeId) =>
  ["lastFullCheck", scope] as const;
export const lastFullAttemptQueryKey = (scope: ScopeId) =>
  ["lastFullAttempt", scope] as const;
export const checkRunQueryKey = (scope: ScopeId, revision?: string) =>
  ["updateCheckRun", scope, revision ?? null] as const;

export interface CheckRunState {
  isPending: boolean;
  error: AppError | null;
}
export const IDLE_CHECK: CheckRunState = { isPending: false, error: null };

export type CheckCompletion = (
  report: UpdateCheckReport | null,
  error: AppError | null,
) => void;

/** One lifecycle per QueryClient, shared by checks and Project changes. */
class UpdateCheckLifecycle {
  private runs = new Map<string, object>();
  private revisions = new Map<ScopeId, string | null>();

  constructor(private client: QueryClient) {}

  /** Observe the current shared check and merged report, not one attempt. */
  readSkillCheck(
    scope: ScopeId,
    revision: string | undefined,
    name: string,
  ): CheckRunState {
    const run = this.client.getQueryData<CheckRunState>(
      checkRunQueryKey(scope, revision),
    );
    if (run?.isPending) return run;
    const report = this.client.getQueryData<UpdateCheckReport | null>(
      updateReportQueryKey(scope),
    );
    return {
      isPending: false,
      error:
        run?.error ??
        report?.skills.find((skill) => skill.name === name)?.error ??
        null,
    };
  }

  private current(scope: ScopeId, revision?: string): boolean {
    if (scope === GLOBAL_SCOPE) return true;
    const projects = this.client.getQueryData<ProjectList>(projectsQueryKey);
    const project = projectForScope(projects, scope);
    const known = this.revisions.has(scope)
      ? this.revisions.get(scope)
      : projects && !project
        ? null
        : (project?.checkRevision ?? "initial");
    return known === revision;
  }

  start(
    scope: ScopeId,
    revision: string | undefined,
    skillIds?: string[],
    onComplete?: CheckCompletion,
  ): boolean {
    if (!this.current(scope, revision)) return false;
    const key = JSON.stringify(checkRunQueryKey(scope, revision));
    if (this.runs.has(key)) return false;
    const attempt = {};
    this.runs.set(key, attempt);
    this.client.setQueryData(checkRunQueryKey(scope, revision), {
      isPending: true,
      error: null,
    });
    void this.run(scope, revision, skillIds, key, attempt, onComplete);
    return true;
  }

  private async run(
    scope: ScopeId,
    revision: string | undefined,
    skillIds: string[] | undefined,
    key: string,
    attempt: object,
    onComplete?: CheckCompletion,
  ) {
    let error: AppError | null = null;
    let completed: UpdateCheckReport | null = null;
    let notify = false;
    try {
      const response = await checkUpdates(skillIds, scope, revision);
      if (
        !this.current(scope, revision) ||
        response.invalidated ||
        (response.scope !== undefined && response.scope !== scope) ||
        (response.checkRevision !== undefined &&
          response.checkRevision !== revision)
      )
        return;
      const report = response.report;
      this.client.setQueryData<UpdateCheckReport>(
        updateReportQueryKey(scope),
        (previous) =>
          skillIds === undefined
            ? report
            : mergeUpdateReports(previous, report),
      );
      if (skillIds === undefined) {
        completed = report;
        notify = true;
        this.client.setQueryData(lastFullCheckQueryKey(scope), report);
        this.client.setQueryData(
          lastFullAttemptQueryKey(scope),
          report.checkedAtEpochMs,
        );
        if (response.state)
          this.client.setQueryData(
            updateCheckStateQueryKey(scope),
            response.state,
          );
        else
          void this.client.invalidateQueries({
            queryKey: updateCheckStateQueryKey(scope),
          });
        void this.client.invalidateQueries({
          queryKey: updateCheckStatesQueryKey,
        });
      }
    } catch (cause) {
      if (this.current(scope, revision)) {
        error =
          asAppError(cause) ??
          fallbackError(i18n.t("detail.unableToCheck", { ns: "update" }));
        notify = true;
        if (skillIds === undefined)
          this.client.setQueryData(lastFullAttemptQueryKey(scope), Date.now());
      }
    } finally {
      if (this.runs.get(key) === attempt) {
        this.runs.delete(key);
        if (this.current(scope, revision))
          this.client.setQueryData(checkRunQueryKey(scope, revision), {
            isPending: false,
            error,
          });
      }
      if (notify && this.current(scope, revision)) {
        try {
          onComplete?.(completed, error);
        } catch {
          // A completion observer must not break the shared check lifecycle.
        }
      }
    }
  }

  invalidate(scope: ScopeId, revision: string | null) {
    this.revisions.set(scope, revision);
    for (const queryKey of [
      updateCheckStateQueryKey(scope),
      updateCheckStatesQueryKey,
    ]) {
      void this.client.cancelQueries({ queryKey });
    }
    this.client.setQueryData<ProjectList>(projectsQueryKey, (previous) =>
      previous
        ? {
            ...previous,
            projects:
              revision === null
                ? previous.projects.filter(
                    (project) => projectScope(project.id) !== scope,
                  )
                : previous.projects.map((project) =>
                    projectScope(project.id) === scope
                      ? { ...project, checkRevision: revision }
                      : project,
                  ),
          }
        : previous,
    );
    // Clear values in place: removal leaves mounted disabled observers
    // displaying their previous result until another render reattaches them.
    for (const queryKey of [
      updateReportQueryKey(scope),
      lastFullCheckQueryKey(scope),
      lastFullAttemptQueryKey(scope),
    ]) {
      this.client.setQueryData(queryKey, null);
    }
    this.client.setQueriesData(
      { queryKey: ["updateCheckRun", scope] },
      IDLE_CHECK,
    );
    this.client.setQueryData(updateCheckStateQueryKey(scope), null);
    this.client.setQueryData<Record<string, unknown>>(
      updateCheckStatesQueryKey,
      (previous) => {
        if (!previous) return previous;
        const next = { ...previous };
        delete next[scope];
        return next;
      },
    );
  }
}

const lifecycles = new WeakMap<QueryClient, UpdateCheckLifecycle>();
export function updateCheckLifecycle(
  client: QueryClient,
): UpdateCheckLifecycle {
  let lifecycle = lifecycles.get(client);
  if (!lifecycle) {
    lifecycle = new UpdateCheckLifecycle(client);
    lifecycles.set(client, lifecycle);
  }
  return lifecycle;
}
