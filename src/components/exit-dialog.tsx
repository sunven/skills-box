import { useRef } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, LogOut, X } from "lucide-react";
import { Button } from "./ui/button";
import { useModalFocus } from "../hooks/use-modal-focus";
import { joinNames } from "../i18n/format";
import { MUTATION_KIND_KEYS } from "../lib/mutation";
import type { ActiveMutationInfo } from "../lib/types";

interface ExitDialogProps {
  open: boolean;
  info: ActiveMutationInfo | null;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}

/**
 * Confirmation shown when the window is closed (or Cmd+Q) while a mutation
 * runs. Rust vetoed the close; confirming calls `quit_app`, which kills the
 * CLI process group, keeps the lock snapshot and leaves the interruption
 * marker for the next startup.
 */
export function ExitDialog({
  open,
  info,
  pending,
  error,
  onCancel,
  onConfirm,
}: ExitDialogProps) {
  const { t } = useTranslation("mutation");
  const panelRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: cancelRef,
    onClose: onCancel,
    canClose: () => !pending,
  });

  if (!open) return null;

  const native = info?.kind === "native_plugin" || info?.kind === "independent_mcp";
  const title = info
    ? t("exit.titleRunning", { kind: t(MUTATION_KIND_KEYS[info.kind]) })
    : t("exit.titleGeneric");

  return (
    <div
      className="modal-overlay"
      style={{ zIndex: 60 }}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !pending) onCancel();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="exit-dialog-title"
        data-testid="exit-dialog"
        className="modal-panel max-w-lg"
      >
        <div className="modal-head">
          <div>
            <h2 id="exit-dialog-title" className="modal-title text-destructive">
              <LogOut className="size-4" aria-hidden="true" />
              {t("exit.title")}
            </h2>
            <p className="modal-sub">
              {native
                ? t("exit.subNative", { title })
                : info?.kind === "batch"
                ? t("exit.subBatch", { title })
                : t("exit.subDefault", { title })}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("exit.closeAria")}
            disabled={pending}
            onClick={onCancel}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          <div className="notice" data-tone="negative">
            <AlertTriangle
              className="mt-0.5 size-4 shrink-0"
              aria-hidden="true"
            />
            <div>
              <p className="font-medium">
                {native
                  ? t("exit.noticeNativeTitle")
                  : info?.kind === "batch"
                  ? t("exit.noticeBatchTitle")
                  : t("exit.noticeDefaultTitle")}
              </p>
              <p className="mt-0.5">
                {native
                  ? t("exit.noticeNativeBody")
                  : info?.kind === "batch"
                  ? t("exit.noticeBatchBody")
                  : t("exit.noticeDefaultBody")}
              </p>
            </div>
          </div>

          {info ? (
            <div
              data-testid="exit-active-task"
              className="panel-well mt-3 text-[13px]"
            >
              <p>
                <span className="text-muted-foreground">{t("exit.taskLabel")}</span>
                <strong>{t(MUTATION_KIND_KEYS[info.kind])}</strong>
              </p>
              <p className="mt-1 break-all">
                <span className="text-muted-foreground">
                  {native ? t("exit.targetLabel") : t("exit.skillLabel")}
                </span>
                {joinNames(info.skills) || "—"}
              </p>
              {!native && <p className="mono mt-1 break-all">
                {t("exit.snapshotLabel")}
                {info.snapshotPaths.length > 0
                  ? joinNames(info.snapshotPaths)
                  : t("exit.snapshotNone")}
              </p>}
            </div>
          ) : null}

          {error ? (
            <p role="alert" className="mt-3 text-[13px] text-destructive">
              {error}
            </p>
          ) : null}
        </div>

        <div className="modal-foot justify-end">
          <Button
            ref={cancelRef}
            variant="ghost"
            size="sm"
            disabled={pending}
            onClick={onCancel}
          >
            {t("exit.keepWaiting")}
          </Button>
          <Button
            variant="destructive"
            size="sm"
            aria-busy={pending}
            disabled={pending}
            onClick={onConfirm}
          >
            {pending
              ? native
                ? t("exit.pendingNative")
                : info?.kind === "batch"
                ? t("exit.pendingBatch")
                : t("exit.pendingDefault")
              : native
              ? t("exit.confirmNative")
              : info?.kind === "batch"
              ? t("exit.confirmBatch")
              : t("exit.confirmDefault")}
          </Button>
        </div>
      </div>
    </div>
  );
}
