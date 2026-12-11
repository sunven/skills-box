import { useCallback, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  getActiveMutation,
  getSkillAutoUpdateState,
  startSkillAutoUpdate,
} from "../lib/api";
import { refreshUpdatedSkillContent } from "../lib/mutation-refresh";
import { GLOBAL_SCOPE, type AppError, type ScopeId, type UpdateCheckReport } from "../lib/types";
import { updateCheckLifecycle } from "../lib/update-check-lifecycle";
import { inventoryQueryKey } from "./use-inventory";
import {
  useCheckUpdates,
  useLastFullAttemptQuery,
  useUpdateCheckStateQuery,
} from "./use-updates";
import { useAutoUpdateCheck } from "./use-auto-update-check";

export const skillAutoUpdateStateQueryKey = (scope: ScopeId = GLOBAL_SCOPE) =>
  ["skillAutoUpdateState", scope] as const;

export function useSkillAutoUpdateStateQuery(scope: ScopeId = GLOBAL_SCOPE) {
  return useQuery({
    queryKey: skillAutoUpdateStateQueryKey(scope),
    queryFn: () => getSkillAutoUpdateState(scope),
    staleTime: 30_000,
  });
}

interface UseSkillAutoUpdateOptions {
  /** The Scope the user is currently looking at. */
  activeScope: ScopeId;
  /** False while quitting or before the app can run checks. */
  enabled: boolean;
}

/**
 * Runs the unattended pass after an automatic Global check only. When another
 * Scope is active, a policy-aware Global check keeps the pass running without
 * changing the existing active-Scope check semantics. Manual checks never call
 * this hook's completion.
 */
export function useSkillAutoUpdate({
  activeScope,
  enabled,
}: UseSkillAutoUpdateOptions) {
  const queryClient = useQueryClient();
  const stateQuery = useSkillAutoUpdateStateQuery(GLOBAL_SCOPE);
  const stateData = stateQuery.data;
  const refetchState = stateQuery.refetch;
  const hasPolicies =
    (stateData?.policies.length ?? 0) > 0 && !stateData?.suspended;
  const [running, setRunning] = useState(false);
  const runningRef = useRef(false);

  const refreshAfterRun = useCallback(
    (updatedSkillIds: string[]) => {
      void queryClient.invalidateQueries({
        queryKey: inventoryQueryKey(GLOBAL_SCOPE),
      });
      void queryClient.invalidateQueries({
        queryKey: skillAutoUpdateStateQueryKey(GLOBAL_SCOPE),
      });
      for (const skillId of updatedSkillIds) {
        refreshUpdatedSkillContent(queryClient, GLOBAL_SCOPE, skillId);
      }
      if (updatedSkillIds.length > 0) {
        // Scoped checks merge fresh states into the report without advancing
        // the full-check anchor or triggering another unattended pass.
        updateCheckLifecycle(queryClient).start(
          GLOBAL_SCOPE,
          undefined,
          updatedSkillIds,
        );
      }
    },
    [queryClient],
  );

  const runAutoUpdate = useCallback(
    async (report: UpdateCheckReport) => {
      if (runningRef.current) return;
      // The first automatic check can finish before the policy query resolves;
      // read the policies once more before deciding that there is nothing to do.
      let enabled = hasPolicies;
      if (!enabled && stateData == null) {
        const refreshed = await refetchState();
        enabled =
          (refreshed.data?.policies.length ?? 0) > 0 &&
          !refreshed.data?.suspended;
      }
      if (!enabled) return;
      const candidates = report.skills
        .filter((skill) => skill.state === "update")
        .map((skill) => skill.name);
      if (candidates.length === 0) return;
      runningRef.current = true;
      setRunning(true);
      try {
        const result = await startSkillAutoUpdate(GLOBAL_SCOPE, candidates);
        const updated =
          result?.summary.entries
            .filter((entry) => entry.state === "updated")
            .map((entry) => entry.skillId) ?? [];
        refreshAfterRun(updated);
      } catch {
        // The next automatic check retries; no notification is created.
        refreshAfterRun([]);
      } finally {
        runningRef.current = false;
        setRunning(false);
      }
    },
    [hasPolicies, refreshAfterRun, stateData, refetchState],
  );

  const onAutoCheckComplete = useCallback(
    (report: UpdateCheckReport | null, error: AppError | null) => {
      if (!report || error) return;
      void runAutoUpdate(report);
    },
    [runAutoUpdate],
  );

  // Extra Global checks are needed only while another Scope is active and at
  // least one policy exists. The active-Scope auto-check owns Global otherwise.
  const globalCheck = useCheckUpdates(GLOBAL_SCOPE);
  const globalCheckState = useUpdateCheckStateQuery(GLOBAL_SCOPE);
  const globalLastAttempt = useLastFullAttemptQuery(GLOBAL_SCOPE);
  const globalScheduleEnabled =
    enabled && hasPolicies && activeScope !== GLOBAL_SCOPE;

  const runGlobalCheck = useCallback(async () => {
    try {
      const active = await getActiveMutation();
      if (active) return false;
    } catch {
      return false;
    }
    return globalCheck.mutateWithCompletion(onAutoCheckComplete);
  }, [globalCheck.mutateWithCompletion, onAutoCheckComplete]);

  useAutoUpdateCheck({
    scope: GLOBAL_SCOPE,
    enabled: globalScheduleEnabled && globalCheckState.isSuccess,
    checking: globalCheck.isPending,
    lastFullAttemptAt:
      Math.max(
        globalLastAttempt.data ?? 0,
        globalCheckState.data?.lastAttemptAt ?? 0,
      ) || null,
    onCheck: runGlobalCheck,
  });

  return { onAutoCheckComplete, running };
}
