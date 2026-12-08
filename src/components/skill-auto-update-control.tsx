import { useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ShieldCheck, X } from "lucide-react";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import { skillAutoUpdateStateQueryKey } from "../hooks/use-skill-auto-update";
import {
  asAppError,
  fallbackError,
  getSkillAutoUpdateEligibility,
  setSkillAutoUpdate,
} from "../lib/api";
import { GLOBAL_SCOPE, type AppError, type ScopeId, type UpdateViewSkill } from "../lib/types";

interface SkillAutoUpdateControlProps {
  scope: ScopeId;
  skill: UpdateViewSkill;
  disabled: boolean;
}

function blockersFor(skill: UpdateViewSkill): string[] {
  const blockers: string[] = [];
  if (skill.localModification === "modified") {
    blockers.push("本地文件与基线不一致");
  } else if (skill.localModification === "unknown") {
    blockers.push("本地改动无法确认");
  }
  if (skill.attachments.some((attachment) => attachment.mode === "copy")) {
    blockers.push("存在 copy 挂载");
  }
  if (skill.attachments.some((attachment) => attachment.mode === "broken")) {
    blockers.push("存在断链挂载");
  }
  if (skill.update === "path_missing") {
    blockers.push("源路径缺失");
  } else if (skill.update === "error") {
    blockers.push("上次检查失败");
  } else if (skill.update === "unknown") {
    blockers.push("更新状态未知");
  }
  return blockers;
}

export function SkillAutoUpdateControl({
  scope,
  skill,
  disabled,
}: SkillAutoUpdateControlProps) {
  const queryClient = useQueryClient();
  const eligibilityKey = [
    "skillAutoUpdateEligibility",
    scope,
    skill.id,
  ] as const;
  const eligibility = useQuery({
    queryKey: eligibilityKey,
    queryFn: () => getSkillAutoUpdateEligibility(scope, skill.id),
    enabled: scope === GLOBAL_SCOPE,
  });
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);

  useModalFocus({
    open: confirmOpen,
    panelRef,
    initialFocusRef: closeRef,
    onClose: () => {
      if (!pending) setConfirmOpen(false);
    },
    canClose: () => !pending,
  });

  if (scope !== GLOBAL_SCOPE) return null;

  const enabled = eligibility.data?.policyEnabled ?? false;
  const permanentEligible = eligibility.data?.permanentEligible ?? false;
  const blockers = blockersFor(skill);
  const readError =
    eligibility.isError
      ? asAppError(eligibility.error) ??
        fallbackError("无法读取自动更新资格。")
      : null;

  async function apply(next: boolean) {
    if (disabled || pending) return;
    setPending(true);
    setError(null);
    try {
      await setSkillAutoUpdate(scope, skill.id, next);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: eligibilityKey }),
        queryClient.invalidateQueries({
          queryKey: skillAutoUpdateStateQueryKey(GLOBAL_SCOPE),
        }),
      ]);
      setConfirmOpen(false);
    } catch (failure) {
      setError(
        asAppError(failure) ?? fallbackError("无法更新自动更新策略。"),
      );
    } finally {
      setPending(false);
    }
  }

  return (
    <section className="detail-section" aria-label="Skill 自动更新">
      <div className="flex items-center justify-between gap-2">
        <h4 className="detail-section-title">Skill 自动更新</h4>
        {eligibility.isPending ? (
          <span className="text-[12px] text-muted-foreground">正在读取…</span>
        ) : permanentEligible ? (
          <Button
            variant={enabled ? "default" : "outline"}
            size="sm"
            role="switch"
            aria-checked={enabled}
            aria-label="Skill 自动更新"
            data-testid="skill-auto-update-toggle"
            disabled={disabled || pending}
            onClick={() => {
              if (enabled) {
                void apply(false);
              } else {
                setError(null);
                setConfirmOpen(true);
              }
            }}
          >
            {enabled ? "已开启" : "未开启"}
          </Button>
        ) : null}
      </div>

      {permanentEligible ? (
        <p className="mt-2 text-[12px] text-muted-foreground">
          {enabled
            ? "自动检查发现更新后，满足条件时自动执行；结果在设置页查看。"
            : "开启后只在自动检查发现更新时执行；手动检查不会触发写入。"}
        </p>
      ) : eligibility.data?.permanentReason ? (
        <p className="mt-2 text-[12px] text-muted-foreground">
          当前来源不支持 Skill 自动更新：{eligibility.data.permanentReason}
        </p>
      ) : null}

      {permanentEligible && blockers.length > 0 ? (
        <div className="notice mt-2.5" data-tone="warning">
          <p>
            {enabled ? "已开启，但当前不会执行：" : "开启后仍会跳过："}
            {blockers.join("、")}
          </p>
        </div>
      ) : null}

      {readError ? (
        <div className="notice mt-2.5" data-tone="negative" role="alert">
          <p>{readError.message}</p>
          {readError.hint ? <p className="mt-1">{readError.hint}</p> : null}
        </div>
      ) : null}

      {error ? (
        <div className="notice mt-2.5" data-tone="negative" role="alert">
          <p>{error.message}</p>
          {error.detail ? <p className="mt-1">{error.detail}</p> : null}
        </div>
      ) : null}

      {confirmOpen ? (
        <div
          className="modal-overlay"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !pending) {
              setConfirmOpen(false);
            }
          }}
        >
          <div
            ref={panelRef}
            role="dialog"
            aria-modal="true"
            aria-labelledby="skill-auto-update-title"
            data-testid="skill-auto-update-confirm"
            className="modal-panel max-w-lg"
          >
            <div className="modal-head">
              <div>
                <h2 id="skill-auto-update-title" className="modal-title">
                  <ShieldCheck
                    className="size-4 text-muted-foreground"
                    aria-hidden="true"
                  />
                  开启 Skill 自动更新 · {skill.name}
                </h2>
                <p className="modal-sub">
                  自动检查发现更新后，应用会固定目标并执行，不再逐次询问。
                </p>
              </div>
              <Button
                ref={closeRef}
                variant="ghost"
                size="icon"
                aria-label="关闭自动更新确认"
                disabled={pending}
                onClick={() => setConfirmOpen(false)}
                className="size-7 shrink-0"
              >
                <X className="size-4" aria-hidden="true" />
              </Button>
            </div>
            <div className="modal-body">
              <ul className="space-y-1.5 text-[13px]">
                <li>只在自动检查发现更新后执行；手动检查只读。</li>
                <li>目标内容固定并核验；失败不回滚，保留备份与日志。</li>
                <li>
                  本地改动、copy 挂载、断链、路径缺失、检查失败都会跳过。
                </li>
                <li>结果与最近一次摘要可在设置页查看，可随时关闭。</li>
              </ul>
            </div>
            <div className="modal-foot">
              <div className="modal-foot-note">默认关闭；关闭立即生效。</div>
              <div className="flex items-center gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={pending}
                  onClick={() => setConfirmOpen(false)}
                >
                  取消
                </Button>
                <Button
                  size="sm"
                  aria-busy={pending}
                  disabled={pending || disabled}
                  onClick={() => void apply(true)}
                >
                  {pending ? "正在开启…" : "确认开启"}
                </Button>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </section>
  );
}
