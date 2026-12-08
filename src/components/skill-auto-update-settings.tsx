import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./ui/button";
import { skillAutoUpdateStateQueryKey, useSkillAutoUpdateStateQuery } from "../hooks/use-skill-auto-update";
import {
  asAppError,
  fallbackError,
  setSkillAutoUpdate,
} from "../lib/api";
import { GLOBAL_SCOPE, type AppError, type SkillAutoUpdatePolicyView } from "../lib/types";
import { formatEpochDateTime } from "../lib/update-view";

const STATUS_LABELS: Record<SkillAutoUpdatePolicyView["status"], string> = {
  active: "已开启",
  blocked: "已阻塞",
  unresolved: "未找到对应 Skill",
  ambiguous: "身份冲突",
};

const REASON_LABELS: Record<string, string> = {
  no_update: "已是最新",
  local_modified: "本地文件与基线不一致",
  local_unknown: "本地改动无法确认",
  copy_attachment: "存在 copy 挂载",
  broken_attachment: "存在断链挂载",
  path_missing: "源路径缺失",
  check_error: "上次检查失败",
  unsupported_source: "来源不支持固定目标",
  policy_unresolved: "策略没有对应 Skill",
  policy_disabled: "策略已关闭",
  ambiguous_identity: "策略身份冲突",
  preview_failed: "目标预览失败",
  preview_expired: "预览已过期",
  preview_drift: "预览后内容已变化",
  task_busy: "有其他写入任务",
  app_update_handoff: "应用更新交接中",
  cancelled: "已停止",
  detail_unavailable: "无法读取 Skill 详情",
  start_failed: "无法开始更新",
  execution_failed: "执行失败",
  missing_result: "任务没有返回结果",
  no_terminal_event: "任务未正常结束",
  unmanaged: "未受管 Skill",
  copy_only: "仅副本 Skill",
  canonical_missing: "缺少 canonical 目录",
};

const OUTCOME_LABELS: Record<string, string> = {
  ok: "完成",
  partial: "部分失败",
  failed: "失败",
};

const ENTRY_LABELS: Record<string, string> = {
  updated: "已更新",
  skipped: "跳过",
  failed: "失败",
};

function reasonLabel(reason: string | undefined): string {
  if (!reason) return "—";
  return REASON_LABELS[reason] ?? reason;
}

export function SkillAutoUpdateSettings() {
  const queryClient = useQueryClient();
  const state = useSkillAutoUpdateStateQuery(GLOBAL_SCOPE);
  const [pending, setPending] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  const remove = async (policy: SkillAutoUpdatePolicyView) => {
    if (pending) return;
    setPending(policy.skillName);
    setError(null);
    try {
      await setSkillAutoUpdate(GLOBAL_SCOPE, policy.skillName, false);
      await queryClient.invalidateQueries({
        queryKey: skillAutoUpdateStateQueryKey(GLOBAL_SCOPE),
      });
    } catch (failure) {
      setError(asAppError(failure) ?? fallbackError("无法关闭自动更新策略。"));
    } finally {
      setPending(null);
    }
  };

  if (state.isPending) {
    return <p className="text-muted-foreground" role="status">正在读取 Skill 自动更新…</p>;
  }
  if (state.isError) {
    const readError = asAppError(state.error) ?? fallbackError("无法读取 Skill 自动更新策略。");
    return (
      <div className="notice" data-tone="negative" role="alert">
        <p>{readError.message}</p>
        {readError.hint ? <p className="mt-1">{readError.hint}</p> : null}
      </div>
    );
  }
  const data = state.data;
  if (data?.suspended) {
    return (
      <div className="notice" data-tone="negative" role="alert">
        <p>Skill 自动更新已暂停：策略文件无法读取。</p>
        <p className="mono mt-1 break-all">{data.suspended.path}</p>
        <p className="mt-1">{data.suspended.error}</p>
      </div>
    );
  }

  return (
    <div className="space-y-4">
      <p className="text-muted-foreground">
        按 Skill 授权：自动检查发现更新后，满足条件时自动执行。开启入口在 Skill 详情页。
      </p>

      {error ? (
        <div className="notice" data-tone="negative" role="alert">
          <p>{error.message}</p>
          {error.detail ? <p className="mt-1">{error.detail}</p> : null}
        </div>
      ) : null}

      {data && data.policies.length === 0 ? (
        <p className="notice">还没有开启任何策略。打开一个 Skill 的详情页即可开启。</p>
      ) : (
        <ul className="space-y-2" data-testid="skill-auto-update-policies">
          {data?.policies.map((policy) => (
            <li key={`${policy.sourceType}:${policy.sourceCoordinate}:${policy.itemCoordinate}`} className="panel-well">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="min-w-0">
                  <p className="font-medium">{policy.skillName}</p>
                  <p className="mono text-[11px] text-muted-foreground break-all">
                    {policy.sourceType} · {policy.source}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <span className="status-chip" data-tone={policy.status === "active" ? "accent" : "muted"}>
                    {STATUS_LABELS[policy.status]}
                  </span>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={pending !== null}
                    aria-busy={pending === policy.skillName}
                    onClick={() => void remove(policy)}
                  >
                    关闭
                  </Button>
                </div>
              </div>
              {policy.blockers.length > 0 ? (
                <p className="mt-1 text-[12px] text-muted-foreground">
                  当前不执行：{policy.blockers.map(reasonLabel).join("、")}
                </p>
              ) : null}
              {policy.consecutiveFailures > 0 ? (
                <p className="mt-1 text-[12px] text-muted-foreground">
                  连续失败 {policy.consecutiveFailures} 次
                </p>
              ) : null}
            </li>
          ))}
        </ul>
      )}

      {data?.lastDeferred ? (
        <div className="notice" data-tone="warning">
          最近一次自动更新延迟：{reasonLabel(data.lastDeferred.reason)} ·{" "}
          {formatEpochDateTime(data.lastDeferred.atEpochMs)}
        </div>
      ) : null}

      <section aria-labelledby="skill-auto-update-run-title">
        <h3 id="skill-auto-update-run-title" className="font-medium">最近一次运行</h3>
        {data?.lastRun ? (
          <div className="mt-2">
            <p className="text-[12px] text-muted-foreground">
              {formatEpochDateTime(data.lastRun.startedAtEpochMs)} ·{" "}
              {OUTCOME_LABELS[data.lastRun.outcome] ?? data.lastRun.outcome}
            </p>
            {data.lastRun.entries.length === 0 ? (
              <p className="notice mt-2">这次运行没有需要处理的 Skill。</p>
            ) : (
              <ul className="mt-2 space-y-2" data-testid="skill-auto-update-last-run">
                {data.lastRun.entries.map((entry) => (
                  <li key={`${entry.skillId}:${entry.state}:${entry.reason ?? ""}`} className="panel-well">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-medium">{entry.skillName}</span>
                      <span className="status-chip" data-tone={entry.state === "updated" ? "accent" : entry.state === "failed" ? "negative" : "muted"}>
                        {ENTRY_LABELS[entry.state] ?? entry.state}
                      </span>
                    </div>
                    <p className="mt-1 text-[12px] text-muted-foreground">
                      原因：{reasonLabel(entry.reason)}
                    </p>
                    {entry.target ? (
                      <p className="mt-1 text-[12px] text-muted-foreground break-all">
                        目标：{entry.target.kind} · {entry.target.value}
                      </p>
                    ) : null}
                    {entry.command ? (
                      <p className="mono mt-1 text-[11px] break-all">{entry.command}</p>
                    ) : null}
                    {entry.backupPath ? (
                      <p className="mono mt-1 text-[11px] break-all">备份：{entry.backupPath}</p>
                    ) : null}
                    {entry.logPath ? (
                      <p className="mono mt-1 text-[11px] break-all">日志：{entry.logPath}</p>
                    ) : null}
                  </li>
                ))}
              </ul>
            )}
          </div>
        ) : (
          <p className="notice mt-2">还没有自动更新运行记录。</p>
        )}
      </section>
    </div>
  );
}
