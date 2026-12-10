import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link2, X } from "lucide-react";
import { Button } from "./ui/button";
import { AgentLogo } from "./agent-logo";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { useModalFocus } from "../hooks/use-modal-focus";
import { asAppError, attachAgent, fallbackError } from "../lib/api";
import { promiseDriver, useMutation } from "../lib/mutation";
import type { MutationRow } from "../lib/mutation";
import type { InventoryAgent, ScopeId } from "../lib/types";

interface AttachDialogProps {
  open: boolean;
  scope: ScopeId;
  skillId: string;
  skillName: string;
  /** Agents still eligible for attachment, as selected by the detail view. */
  agents: InventoryAgent[];
  /** Disabled for unavailable/error scopes. */
  disabled?: boolean;
  onClose: () => void;
}

/**
 * Attach one managed skill to agents that do not have it yet. Multi-select,
 * executed sequentially through the native attach command; a partial failure
 * keeps the dialog open with the per-agent reasons.
 */
export function AttachDialog({
  open,
  scope,
  skillId,
  skillName,
  agents,
  disabled = false,
  onClose,
}: AttachDialogProps) {
  const { t } = useTranslation("attachment");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const mutation = useMutation({
    action: "attach",
    scope,
    skillId,
    fallbackFailure: t("matrix.attachFallbackFailure"),
    fallbackStart: t("matrix.attachFallbackStart"),
  });
  const {
    running,
    message,
    completed,
    total,
    result,
    error,
    startError,
  } = mutation.state;

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose,
    canClose: () => !mutation.stateRef.current.running,
  });

  useEffect(() => {
    if (!open) return;
    setSelected(new Set());
    mutation.reset();
  }, [open, mutation.reset]);

  if (!open) return null;

  const toggle = (id: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const confirm = async () => {
    const targets = agents.filter((agent) => selected.has(agent.id));
    if (targets.length === 0 || running || disabled) return;
    const outcome = await mutation.start(
      promiseDriver({
        total: targets.length,
        message: t("attach.runningMessage"),
        indeterminate: false,
        run: async (report) => {
          const rows: MutationRow[] = [];
          for (let index = 0; index < targets.length; index += 1) {
            const agent = targets[index]!;
            report({
              completed: index,
              total: targets.length,
              message: t("attachDialog.progressTo", { name: agent.displayName }),
            });
            try {
              await attachAgent(skillId, agent.id, scope);
              rows.push({
                name: agent.displayName,
                status: "success",
                statusKey: "row.attached",
              });
            } catch (cause) {
              rows.push({
                name: agent.displayName,
                status: "failed",
                statusKey: "row.attach_failed",
                error: asAppError(cause) ?? fallbackError(t("matrix.attachFallbackFailure")),
              });
            }
            report({ completed: index + 1, total: targets.length });
          }
          return { rows };
        },
      }),
    );
    if (outcome?.outcome === "success") {
      onClose();
      return;
    }
    setSelected(new Set());
  };

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !running) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="attach-dialog-title"
        data-testid="attach-dialog"
        className="modal-panel max-w-lg"
      >
        <div className="modal-head">
          <div>
            <h2 id="attach-dialog-title" className="modal-title">
              <Link2 className="size-4 text-muted-foreground" aria-hidden="true" />
              {t("attach.title", { name: skillName })}
            </h2>
            <p className="modal-sub">{t("attachDialog.sub")}</p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("attachDialog.closeAria")}
            disabled={running}
            onClick={onClose}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          {agents.length === 0 ? (
            <p className="notice">{t("attachDialog.empty")}</p>
          ) : (
            <ul className="space-y-1.5" data-testid="attach-agent-list">
              {agents.map((agent) => (
                <li key={agent.id} className="attach-row">
                  <label className="flex w-full cursor-pointer items-center gap-2.5">
                    <input
                      type="checkbox"
                      className="size-4 accent-[var(--primary)]"
                      checked={selected.has(agent.id)}
                      disabled={running || disabled}
                      aria-label={t("attachDialog.selectAria", { name: agent.displayName })}
                      onChange={() => toggle(agent.id)}
                    />
                    <span className="agent-token" aria-hidden="true">
                      <AgentLogo
                        agentId={agent.id}
                        agentName={agent.displayName}
                      />
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="attach-name block">
                        {agent.displayName}
                      </span>
                      <span
                        className="attach-path mono block"
                        title={agent.globalSkillsDir ?? ""}
                      >
                        {agent.globalSkillsDir ?? "—"}
                      </span>
                    </span>
                    {agent.origin !== "catalog" ? (
                      <span className="attach-mode shrink-0">
                        {agent.origin === "builtin"
                          ? t("attachDialog.originBuiltin")
                          : t("attachDialog.originCustom")}
                      </span>
                    ) : null}
                  </label>
                </li>
              ))}
            </ul>
          )}

          {running ? (
            <MutationProgress
              phase={null}
              label={t("attach.runningLabel")}
              message={message}
              completed={completed}
              total={total}
              cancelling={false}
            />
          ) : null}

          {result && result.outcome !== "success" ? (
            <MutationResult
              action="attach"
              result={result}
              testIdPrefix="attach"
              showLog={false}
            />
          ) : null}
          <MutationError
            error={startError ?? error}
            testId="attach-error"
            monoDetail
          />
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">{t("attachDialog.footNote")}</div>
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" disabled={running} onClick={onClose}>
              {t("attach.cancel")}
            </Button>
            <Button
              size="sm"
              aria-busy={running}
              disabled={running || disabled || agents.length === 0 || selected.size === 0}
              onClick={() => void confirm()}
            >
              {running
                ? t("attach.pending")
                : selected.size > 0
                  ? t("attachDialog.confirmCount", { num: selected.size })
                  : t("attachDialog.confirmLabel")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
