import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import { Button } from "../ui/button";
import { TASK_PHASE_KEYS } from "../../lib/task-labels";
import type { TaskPhase } from "../../lib/types";

export interface MutationProgressProps {
  phase: TaskPhase | null;
  message: string;
  completed: number;
  total: number;
  indeterminate?: boolean;
  cancelling: boolean;
  canCancel?: boolean;
  cancelLabel?: string;
  onCancel?: () => void;
  /** Shown instead of the preparing phase label for native actions without a task phase. */
  label?: string;
  actions?: ReactNode;
}

export function MutationProgress({
  phase,
  message,
  completed,
  total,
  indeterminate = false,
  cancelling,
  canCancel = false,
  cancelLabel,
  onCancel,
  label,
  actions,
}: MutationProgressProps) {
  const { t } = useTranslation("mutation");
  const safeTotal = total > 0 ? total : 1;
  const percent = Math.min(100, Math.round((completed / safeTotal) * 100));
  return (
    <div className="mt-3 panel-well" data-testid="task-progress">
      <div className="flex items-center gap-2 text-[13px]">
        <Loader2
          className="size-4 animate-spin text-muted-foreground"
          aria-hidden="true"
        />
        <span className="font-medium">
          {phase
            ? t(TASK_PHASE_KEYS[phase])
            : (label ?? t(TASK_PHASE_KEYS.preparing))}
        </span>
        {indeterminate ? null : (
          <span className="num text-[12px] text-muted-foreground">
            {completed}/{safeTotal}
          </span>
        )}
        {canCancel && onCancel ? (
          <Button
            variant="ghost"
            size="sm"
            className="ml-auto h-7"
            onClick={onCancel}
            disabled={cancelling}
          >
            {cancelLabel ?? t("cancelLabel")}
          </Button>
        ) : null}
      </div>
      <div className="mt-2 h-1 overflow-hidden rounded-full bg-border">
        <div
          className={
            indeterminate
              ? "h-full w-2/5 animate-pulse rounded-full bg-foreground"
              : "h-full rounded-full bg-foreground transition-[width]"
          }
          style={indeterminate ? undefined : { width: `${percent}%` }}
        />
      </div>
      {message || actions ? (
        <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] text-muted-foreground">
          {message ? <p className="min-w-0 flex-1 basis-48 break-words">{message}</p> : null}
          {actions ? <div className="mutation-progress-actions ml-auto shrink-0">{actions}</div> : null}
        </div>
      ) : null}
    </div>
  );
}
