import { AffectedPacks } from "./expert-pack-context";
import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { HardDrive, ShieldAlert, Unlink, X } from "lucide-react";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { useModalFocus } from "../hooks/use-modal-focus";
import { joinNames } from "../i18n/format";
import { ATTACHMENT_KEYS } from "../lib/inventory-view";
import type { AgentAttachment, AppError } from "../lib/types";

interface DetachDialogProps {
  open: boolean;
  skillName: string;
  canonicalPath: string | null;
  target: AgentAttachment | null;
  otherAttachments: AgentAttachment[];
  pending: boolean;
  progressMessage?: string;
  error: AppError | null;
  /** Disabled for unavailable/error scopes. */
  disabled?: boolean;
  onClose: () => void;
  onConfirm: () => void;
}

/**
 * Confirmation for removing one agent's attachment. It never mutates by
 * itself; the parent owns the invoke, invalidation and success notice.
 */
export function DetachDialog({
  open,
  skillName,
  canonicalPath,
  target,
  otherAttachments,
  pending,
  progressMessage,
  error,
  disabled = false,
  onClose,
  onConfirm,
}: DetachDialogProps) {
  const { t } = useTranslation("attachment");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const pendingRef = useRef(pending);
  pendingRef.current = pending;

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose,
    canClose: () => !pendingRef.current,
  });

  if (!open || !target) return null;

  const others = joinNames(
    otherAttachments.map((attachment) => attachment.agentName),
  );

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !pending) {
          onClose();
        }
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="detach-dialog-title"
        data-testid="detach-dialog"
        data-agent-id={target.agentId}
        className="modal-panel max-w-lg"
      >
        <div className="modal-head">
          <div>
            <h2 id="detach-dialog-title" className="modal-title">
              <Unlink className="size-4 text-muted-foreground" aria-hidden="true" />
              {t("detach.title", { name: skillName })}
            </h2>
            <p className="modal-sub">{t("detach.sub")}</p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("detach.closeAria")}
            disabled={pending}
            onClick={onClose}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body"><AffectedPacks names={[skillName]} />
          <dl className="panel-well">
            <div className="kv-row">
              <dt>agent</dt>
              <dd data-testid="detach-agent">{target.agentName}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("detach.modeLabel")}</dt>
              <dd data-testid="detach-mode">{t(ATTACHMENT_KEYS[target.mode])}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("detach.pathLabel")}</dt>
              <dd className="mono">{target.path}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("detach.canonicalLabel")}</dt>
              <dd className="mono">{canonicalPath ?? "—"}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("detach.lockLabel")}</dt>
              <dd>{t("detach.lockValue")}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("detach.othersLabel")}</dt>
              <dd>{others || t("detach.othersNone")}</dd>
            </div>
          </dl>

          {target.mode === "copy" ? (
            <div
              data-testid="detach-copy-warning"
              className="notice mt-3"
              data-tone="warning"
            >
              <ShieldAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              <div>
                <p className="font-medium">{t("detach.copyWarningTitle")}</p>
                <p className="mt-0.5">{t("detach.copyWarningBody")}</p>
              </div>
            </div>
          ) : (
            <div className="notice mt-3">
              <HardDrive className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {t("detach.symlinkNote")}
            </div>
          )}

          {pending ? (
            <MutationProgress
              phase={null}
              label={t("detach.runningLabel")}
              message={progressMessage ?? t("detach.progressDefault")}
              completed={0}
              total={0}
              indeterminate
              cancelling={false}
            />
          ) : null}

          <MutationError error={error} testId="detach-error" monoDetail />
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">{t("detach.footNote")}</div>
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" disabled={pending} onClick={onClose}>
              {t("detach.cancel")}
            </Button>
            <Button
              size="sm"
              aria-busy={pending}
              disabled={pending || disabled}
              onClick={onConfirm}
            >
              {pending ? t("detach.confirmPending") : t("detach.confirm")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
