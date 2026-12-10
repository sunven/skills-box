import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, FolderOpen, X } from "lucide-react";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { useModalFocus } from "../hooks/use-modal-focus";
import {
  addProject,
  asAppError,
  fallbackError,
  forgetProject,
  relocateProject,
} from "../lib/api";
import { promiseDriver, useMutation } from "../lib/mutation";
import { pickProjectFolder } from "../lib/folder-picker";
import { projectScope } from "../lib/scope";
import { GLOBAL_SCOPE } from "../lib/types";
import type { AppError, ProjectEntry } from "../lib/types";

export type ProjectDialogState =
  | { mode: "add" }
  | { mode: "relocate"; project: ProjectEntry }
  | { mode: "forget"; project: ProjectEntry }
  | null;

interface ProjectDialogsProps {
  state: ProjectDialogState;
  onClose: () => void;
  onAdded: (entry: ProjectEntry) => void;
  onRelocated: (entry: ProjectEntry, warnings: AppError[]) => void;
  onForgotten: (projectId: string, warnings: AppError[]) => void;
}

/**
 * Add / relocate / forget project flows. Add and relocate only record a path;
 * forget never touches the filesystem. All three surface backend validation
 * errors inline.
 */
export function ProjectDialogs({
  state,
  onClose,
  onAdded,
  onRelocated,
  onForgotten,
}: ProjectDialogsProps) {
  const { t } = useTranslation("app");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [path, setPath] = useState("");
  const [picking, setPicking] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const entryRef = useRef<ProjectEntry | null>(null);
  const mode = state?.mode ?? null;
  const project = state?.mode === "relocate" || state?.mode === "forget"
    ? state.project
    : null;
  const addMutation = useMutation({
    action: "project_add",
    scope: GLOBAL_SCOPE,
    fallbackFailure: t("projectDialog.fallbackSaveFailure"),
    fallbackStart: t("projectDialog.fallbackSaveStart"),
  });
  const relocateMutation = useMutation({
    action: "project_relocate",
    scope: project ? projectScope(project.id) : GLOBAL_SCOPE,
    fallbackFailure: t("projectDialog.fallbackSaveFailure"),
    fallbackStart: t("projectDialog.fallbackSaveStart"),
  });
  const forgetMutation = useMutation({
    action: "project_forget",
    scope: project ? projectScope(project.id) : GLOBAL_SCOPE,
    fallbackFailure: t("projectDialog.fallbackForgetFailure"),
    fallbackStart: t("projectDialog.fallbackForgetStart"),
  });

  const busy =
    picking ||
    addMutation.state.running ||
    relocateMutation.state.running ||
    forgetMutation.state.running;
  const requestError =
    mode === "forget"
      ? (forgetMutation.state.error ?? forgetMutation.state.startError)
      : mode === "relocate"
        ? (relocateMutation.state.error ?? relocateMutation.state.startError)
        : (addMutation.state.error ?? addMutation.state.startError);
  const displayError = requestError ?? error;

  useEffect(() => {
    if (!state) return;
    setPath("");
    setPicking(false);
    setError(null);
    entryRef.current = null;
    addMutation.reset();
    relocateMutation.reset();
    forgetMutation.reset();
  }, [
    state,
    addMutation.reset,
    relocateMutation.reset,
    forgetMutation.reset,
  ]);

  useModalFocus({
    open: state !== null,
    panelRef,
    initialFocusRef: closeRef,
    onClose,
    canClose: () => !busy,
  });

  if (!state) return null;

  const dialogTitle =
    mode === "add"
      ? t("projectDialog.titleAdd")
      : mode === "relocate"
        ? t("projectDialog.titleRelocate", { name: project?.displayName ?? "" })
        : t("projectDialog.titleForget", { name: project?.displayName ?? "" });

  const handlePick = async () => {
    setPicking(true);
    setError(null);
    try {
      const selected = await pickProjectFolder();
      if (selected) setPath(selected);
    } catch (cause) {
      setError(asAppError(cause) ?? fallbackError(t("projectDialog.pickerError")));
    } finally {
      setPicking(false);
    }
  };

  const handleConfirm = async () => {
    setError(null);
    if (mode === "forget") {
      if (!project) return;
      const forgottenId = project.id;
      const result = await forgetMutation.start(
        promiseDriver({
          total: 1,
          message: t("projectDialog.forgetting"),
          indeterminate: true,
          run: async () => {
            const changed = await forgetProject(forgottenId);
            return {
              rows: [],
              warnings: changed.warnings,
              message: t("projectDialog.forgotten"),
              scope: projectScope(forgottenId),
            };
          },
        }),
      );
      if (result) onForgotten(forgottenId, result.warnings);
      return;
    }
    if (!path) {
      setError(fallbackError(t("projectDialog.pickFirst")));
      return;
    }
    if (mode === "relocate" && !project) return;
    const relocate = mode === "relocate";
    const projectId = project?.id ?? null;
    entryRef.current = null;
    const result = await (relocate ? relocateMutation : addMutation).start(
      promiseDriver({
        total: 1,
        message: relocate
          ? t("projectDialog.relocating")
          : t("projectDialog.adding"),
        indeterminate: true,
        run: async () => {
          const changed = relocate && projectId
            ? await relocateProject(projectId, path)
            : null;
          const entry = changed ? changed.project : await addProject(path);
          entryRef.current = entry;
          return {
            rows: [],
            warnings: changed?.warnings ?? [],
            checkRevision: changed?.project.checkRevision,
            message: relocate
              ? t("projectDialog.relocated")
              : t("projectDialog.added"),
            scope: projectScope(entry.id),
          };
        },
      }),
    );
    if (result && entryRef.current) {
      if (relocate) onRelocated(entryRef.current, result.warnings);
      else onAdded(entryRef.current);
    }
  };

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="project-dialog-title"
        data-testid="project-dialog"
        data-mode={mode}
        className="modal-panel max-w-lg"
      >
        <div className="modal-head">
          <div>
            <h2 id="project-dialog-title" className="modal-title">
              {dialogTitle}
            </h2>
            <p className="modal-sub">
              {mode === "add"
                ? t("projectDialog.subAdd")
                : mode === "relocate"
                  ? t("projectDialog.subRelocate")
                  : t("projectDialog.subForget")}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("projectDialog.closeAria")}
            disabled={busy}
            onClick={onClose}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          {mode === "forget" ? (
            <div
              className="notice"
              data-tone="warning"
              data-testid="project-forget-copy"
            >
              <AlertTriangle
                className="mt-0.5 size-4 shrink-0"
                aria-hidden="true"
              />
              <div>
                <p className="font-medium">
                  {t("projectDialog.forgetKeepTitle")}
                </p>
                <p className="mt-0.5">
                  {t("projectDialog.forgetKeepDesc")}
                </p>
              </div>
            </div>
          ) : (
            <>
              <p className="text-[13px] text-muted-foreground">
                {mode === "add" ? t("projectDialog.dirLabel") : t("projectDialog.dirLabelNew")}
              </p>
              <div className="mt-1.5 flex items-center gap-2">
                <code
                  className="mono min-w-0 flex-1 truncate rounded-md border border-border bg-card px-2.5 py-1.5 text-[13px]"
                  title={path}
                >
                  {path || t("projectDialog.notChosen")}
                </code>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={picking || busy}
                  onClick={() => void handlePick()}
                >
                  <FolderOpen className="size-4" aria-hidden="true" />
                  {t("projectDialog.pickFolder")}
                </Button>
              </div>
              <p className="mt-2 text-[12px] text-muted-foreground">
                {t("projectDialog.nestingNote")}
              </p>
            </>
          )}

          <MutationError error={displayError} testId="project-dialog-error" />
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">
            {mode === "forget" ? t("projectDialog.footForget") : t("projectDialog.footPath")}
          </div>
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={onClose} disabled={busy}>
              {t("projectDialog.cancel")}
            </Button>
            <Button
              size="sm"
              variant={mode === "forget" ? "destructive" : "default"}
              disabled={busy || (mode !== "forget" && path.length === 0)}
              onClick={() => void handleConfirm()}
            >
              {busy
                ? t("projectDialog.saving")
                : mode === "add"
                  ? t("projectDialog.confirmAdd")
                  : mode === "relocate"
                    ? t("projectDialog.confirmRelocate")
                    : t("projectDialog.confirmForget")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
