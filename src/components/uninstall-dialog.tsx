import { AffectedPacks } from "./expert-pack-context";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, Trash2, X } from "lucide-react";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { useModalFocus } from "../hooks/use-modal-focus";
import { startUninstall } from "../lib/api";
import type { ScopeId, UpdateViewSkill } from "../lib/types";
import { ATTACHMENT_KEYS } from "../lib/inventory-view";
import { isNativeSkillSource } from "../lib/marketplace";
import { taskEventDriver, useMutation } from "../lib/mutation";
import { useCliCommandPreview } from "../hooks/use-cli-commands";
import { ActualCliCommands, CliPreviewHelp, CliPreviewStatus } from "./cli-command-display";

interface UninstallDialogProps {
  open: boolean;
  scope: ScopeId;
  scopeLabel?: string;
  skill: UpdateViewSkill | null;
  onClose: () => void;
}

export function UninstallDialog({
  open,
  scope,
  scopeLabel,
  skill,
  onClose,
}: UninstallDialogProps) {
  const { t } = useTranslation("attachment");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const [confirmed, setConfirmed] = useState(false);

  const mutation = useMutation({
    action: "uninstall",
    scope,
    fallbackFailure: t("uninstall.fallbackFailure"),
    fallbackStart: t("uninstall.fallbackStart"),
  });
  const {
    taskId,
    running,
    phase,
    completed,
    total,
    message,
    cancelling,
    result,
    error,
    startError,
  } = mutation.state;
  const commandPreview = useCliCommandPreview(scope, open && skill && !running && !result ? { action: "uninstall", skill: skill.id } : null);

  const launch = useCallback(() => {
    if (!skill || !commandPreview.data || commandPreview.isFetching || mutation.stateRef.current.running) return;
    void mutation.start(
      taskEventDriver({
        total: 1,
        message: t("uninstall.preparing"),
        launch: (onEvent) => startUninstall(skill.id, onEvent, scope, commandPreview.data!.id),
      }),
    );
  }, [skill, scope, mutation.start, mutation.stateRef, commandPreview.data, commandPreview.isFetching]);

  useEffect(() => {
    if (!open) return;
    mutation.reset();
    setConfirmed(false);
  }, [open, skill?.name, mutation.reset]);
  useEffect(() => {
    if ((startError ?? error)?.code === "cli.command_changed") void commandPreview.refetch();
  }, [startError, error]);

  const closeDialog = useCallback(() => {
    if (mutation.requestClose()) onCloseRef.current();
  }, [mutation.requestClose]);

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose: closeDialog,
    canClose: mutation.canClose,
  });

  const handleCancelTask = () =>
    mutation.cancel(t("uninstall.cancelBlocked"));

  if (!open || !skill) return null;

  const attachments = skill.attachments;
  const unmanaged = skill.management === "unmanaged";
  const nativeRemoval = unmanaged || isNativeSkillSource(skill.sourceType);
  const canonicalLabel =
    skill.management === "copy_only"
      ? t("uninstall.pathCopyOnly")
      : unmanaged && !skill.canonicalPath
        ? t("uninstall.pathAgentOnly")
        : (skill.canonicalPath ?? t("uninstall.pathUnknown"));
  const showInitial = !running && !result;
  const closeDisabled = !mutation.canClose();

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) closeDialog();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="uninstall-dialog-title"
        data-testid="uninstall-dialog"
        className="modal-panel max-w-xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="uninstall-dialog-title" className="modal-title">
              <Trash2 className="size-4 text-destructive" aria-hidden="true" />
              {t("uninstall.title", { name: skill.name })}
            </h2>
            <p className="modal-sub" data-testid="uninstall-command">
              {nativeRemoval ? t("uninstall.subNative") : t("uninstall.subDefault")}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("uninstall.closeAria")}
            disabled={closeDisabled}
            title={closeDisabled ? t("uninstall.closeDisabledHint") : undefined}
            onClick={closeDialog}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">{scopeLabel && <p className="notice">{t("uninstall.scopeLine", { scope: scopeLabel })}</p>}<AffectedPacks names={[skill.name]} />
          {showInitial ? <CliPreviewStatus preview={commandPreview} /> : null}
          <ActualCliCommands taskId={taskId} />
          {showInitial ? (
            <>
              <div
                data-testid="uninstall-scope"
                className="rounded-md border border-destructive/25 bg-destructive-soft p-3.5"
              >
                <p className="flex items-center gap-1.5 text-[13px] font-medium text-destructive">
                  <AlertTriangle className="size-4" aria-hidden="true" />
                  {t("uninstall.deleteHeading")}
                </p>
                <dl className="mt-2.5 space-y-2 text-[13px]">
                  <div>
                    <dt className="text-[12px] text-muted-foreground">
                      canonical
                    </dt>
                    <dd className="mono break-all">{canonicalLabel}</dd>
                  </div>
                  <div>
                    <dt className="text-[12px] text-muted-foreground">
                      {t("uninstall.attachmentsCount", { num: attachments.length })}
                    </dt>
                    {attachments.length === 0 ? (
                      <dd className="text-muted-foreground">
                        {t("uninstall.noAttachments")}
                      </dd>
                    ) : (
                      <dd>
                        <ul className="mt-0.5 space-y-1">
                          {attachments.map((attachment) => (
                            <li
                              key={`${attachment.agentId}:${attachment.path}`}
                              className="break-all"
                            >
                              <span className="font-medium">
                                {attachment.agentName}
                              </span>
                              <span className="ml-1 text-muted-foreground">
                                {t(ATTACHMENT_KEYS[attachment.mode])}
                              </span>
                              <span className="mono ml-1 text-muted-foreground">
                                {attachment.path}
                              </span>
                            </li>
                          ))}
                        </ul>
                      </dd>
                    )}
                  </div>
                  <div>
                    <dt className="text-[12px] text-muted-foreground">
                      {t("uninstall.lockEntry")}
                    </dt>
                    <dd className="mono break-all">
                      {unmanaged
                        ? t("uninstall.noRecord")
                        : nativeRemoval
                          ? t("uninstall.sourceRecord", { name: skill.name })
                          : t("uninstall.lockRecord", { name: skill.name })}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-[12px] text-muted-foreground">
                      {t("uninstall.baseline")}
                    </dt>
                    <dd>
                      {unmanaged
                        ? t("uninstall.baselineIfAny")
                        : t("uninstall.baselineFingerprint")}
                    </dd>
                  </div>
                </dl>
              </div>

              <div
                data-testid="uninstall-danger"
                className="notice mt-3"
                data-tone="negative"
              >
                <AlertTriangle
                  className="mt-0.5 size-4 shrink-0"
                  aria-hidden="true"
                />
                <div>
                  <p className="font-medium">{t("uninstall.irreversible")}</p>
                  <p className="mt-0.5">{t("uninstall.backupNote")}</p>
                  {unmanaged ? (
                    <p className="mt-0.5">{t("uninstall.unmanagedWarning")}</p>
                  ) : null}
                </div>
              </div>

              <label className="mt-3 flex cursor-pointer items-start gap-2 rounded-md border border-border px-3 py-2.5 text-[13px] leading-relaxed">
                <input
                  type="checkbox"
                  className="mt-0.5"
                  aria-label={t("uninstall.confirmAria")}
                  checked={confirmed}
                  onChange={(event) => setConfirmed(event.target.checked)}
                />
                <span>{t("uninstall.confirmLabel")}</span>
              </label>
            </>
          ) : null}

          {running ? (
            <>
              <MutationProgress
                phase={nativeRemoval && phase === "running_cli" ? null : phase}
                label={t("uninstall.runningLabel")}
                message={message}
                completed={completed}
                total={total}
                cancelling={cancelling}
                canCancel={Boolean(taskId) && !cancelling}
                cancelLabel={t("uninstall.cancelLabel")}
                onCancel={() => void handleCancelTask()}
              />
              <p className="mt-2 text-[12px] text-muted-foreground">
                {nativeRemoval
                  ? t("uninstall.cancelHintNative")
                  : t("uninstall.cancelHint")}
              </p>
            </>
          ) : null}

          <MutationError error={startError} testId="uninstall-start-error" />
          <MutationError error={error} testId="uninstall-error" />

          {result ? (
            <MutationResult
              action="uninstall"
              result={result}
              message={message}
              testIdPrefix="uninstall"
              copy={t("uninstall.resultCopy")}
              showReveal
              warningsTestId="uninstall-warnings"
            />
          ) : null}
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">
            {running
              ? nativeRemoval
                ? t("uninstall.footRunningNative")
                : t("uninstall.footRunning")
              : t("uninstall.footDefault")}
          </div>
          <div className="flex items-center gap-2">
            {!running && !result ? (
              <>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={closeDialog}
                  disabled={closeDisabled}
                >
                  {t("uninstall.cancel")}
                </Button>
                <Button
                  variant="destructive"
                  size="sm"
                  onClick={() => void launch()}
                  disabled={!confirmed || !commandPreview.data || commandPreview.isFetching || commandPreview.isError}
                  title={!confirmed ? t("uninstall.hintConfirm") : undefined}
                >
                  {t("uninstall.confirm")}
                </Button>
                <CliPreviewHelp preview={commandPreview} />
              </>
            ) : null}
            {running ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => void handleCancelTask()}
                disabled={!taskId || cancelling}
              >
                {cancelling ? t("uninstall.cancelling") : t("uninstall.cancelLabel")}
              </Button>
            ) : null}
            {!running && result ? (
              <Button size="sm" onClick={closeDialog}>
                {result.outcome === "success" ? t("uninstall.done") : t("uninstall.close")}
              </Button>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}
