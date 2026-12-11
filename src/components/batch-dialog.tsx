import { AffectedPacks } from "./expert-pack-context";
import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, FolderOpen, Loader2, X } from "lucide-react";
import { Button } from "./ui/button";
import { ActualCliCommands, CliCommandPreviewList } from "./cli-command-display";
import { CommandHelp } from "./ui/command-help";
import { AgentLogo } from "./agent-logo";
import {
  hidesLegacyMountTargets,
  withoutLegacyIds,
  withoutLegacyTargets,
} from "../lib/agents";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { MutationError } from "./mutation/mutation-error";
import { useModalFocus } from "../hooks/use-modal-focus";
import { useBatchOperation } from "../hooks/use-batch-operation";
import { asAppError, fallbackError } from "../lib/api";
import {
  BATCH_ACTION_KEYS,
  batchTargetLabel,
  type BatchAction,
} from "../lib/batch";
import type {
  InventoryAgent,
  ScopeId,
  UpdateViewSkill,
  ProjectEntry,
} from "../lib/types";
import { pickProjectFolder } from "../lib/folder-picker";

export interface BatchSelection {
  action: BatchAction;
  skills: Pick<UpdateViewSkill, "id">[];
}
interface BatchDialogProps {
  selection: BatchSelection;
  scope: ScopeId;
  scopeLabel?: string;
  agents: InventoryAgent[];
  initialAgentIds?: string[];
  initialProjectRoot?: string;
  projects?: ProjectEntry[];
  onViewScope?: (scope: ScopeId) => void;
  disabled: boolean;
  onRunningChange: (running: boolean) => void;
  onCompleted: (ids: Set<string>) => void;
  onClose: () => void;
}

export function BatchDialog({
  selection,
  scope,
  scopeLabel,
  agents: sourceAgents,
  initialAgentIds = [],
  initialProjectRoot = "",
  projects = [],
  onViewScope,
  disabled,
  onRunningChange,
  onCompleted,
  onClose,
}: BatchDialogProps) {
  const { t } = useTranslation("batch");
  const canChooseTarget = selection.action === "attach" && scope === "global";
  const canChooseRemoval = selection.action === "uninstall";
  const [uninstallMode, setUninstallMode] = useState<"agents" | "all">("all");
  const [targetScope, setTargetScope] = useState<"global" | "project">("global");
  const [projectRoot, setProjectRoot] = useState(initialProjectRoot);
  const [picking, setPicking] = useState(false);
  const action: BatchAction = canChooseRemoval && uninstallMode === "agents" ? "uninstall_agents"
    : canChooseTarget && targetScope === "project" ? "copy_to_project" : selection.action;
  const isAgentRemoval = action === "uninstall_agents";
  const actionLabel = action === "uninstall" ? t("actionLabelFull") : t(BATCH_ACTION_KEYS[action]);
  const copyToProject = action === "copy_to_project";
  const copyToGlobal = action === "copy_to_global";
  const isCopy = copyToProject || copyToGlobal;
  const copyTag = copyToGlobal ? t("action.copy_to_global") : t("target.copyTag");
  const isRestore = action === "restore";
  const isClean = action === "clean_records";
  const hasAgents = action === "attach" || action === "detach" || isCopy || isAgentRemoval || isRestore;
  // New mounts must not write into the pre-canonical Codex directory. Removal
  // actions keep it so existing links stay detachable and in uninstall cleanup.
  const hideLegacy = hidesLegacyMountTargets(action);
  const mountSourceAgents = useMemo(
    () => hideLegacy ? withoutLegacyTargets(sourceAgents) : sourceAgents,
    [hideLegacy, sourceAgents],
  );
  const [selectedAgents, setSelectedAgents] = useState<Set<string>>(
    () => new Set(hideLegacy ? withoutLegacyIds(initialAgentIds) : initialAgentIds),
  );
  // Guard the hook's "removed agents stay explicit retry targets" path: a
  // hidden legacy id must never reappear in the submitted agentIds.
  const mountSelectedAgents = useMemo(
    () => hideLegacy ? new Set(withoutLegacyIds([...selectedAgents])) : selectedAgents,
    [hideLegacy, selectedAgents],
  );
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const skillIds = useMemo(() => selection.skills.map((skill) => skill.id), [selection]);
  const operation = useBatchOperation({
    scope, action, skillIds, selectedAgents: mountSelectedAgents,
    sourceAgents: mountSourceAgents, projectRoot,
    disabled: disabled || picking, onRunningChange, onCompleted,
  });
  const {
    preview, agents, agentIds, agentCounts, loading, previewError, changed,
    confirmedDelete, confirmedCopies, needsDelete, needsCopies, removesLastCopy,
    candidates, skipped, submitDisabled, viewingResult, retrying,
    hasHistory, successfulTargets, canRetry, result: combinedResult,
  } = operation;
  // Project-copy targets come from the backend preview, so filter the rendered
  // list too instead of relying only on the filtered sourceAgents above.
  const visibleAgents = useMemo(
    () => hideLegacy ? withoutLegacyTargets(agents) : agents,
    [hideLegacy, agents],
  );
  const { running, phase, message, completed, total, taskId, cancelling, result, startError, error } = operation.task;

  useModalFocus({
    open: true, panelRef, initialFocusRef: closeRef, onClose,
    canClose: operation.canClose,
  });

  const chooseDirectory = async () => {
    setPicking(true);
    try {
      const root = await pickProjectFolder();
      if (root && root !== projectRoot) {
        setProjectRoot(root);
        setSelectedAgents(new Set());
      }
    } catch (cause) {
      operation.reportSelectionError(asAppError(cause) ?? fallbackError(t("error.pickFolderFailed")));
    } finally {
      setPicking(false);
    }
  };

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (
          event.target === event.currentTarget &&
          operation.canClose()
        )
          onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="batch-dialog-title"
        data-testid="batch-dialog"
        className="modal-panel batch-panel max-w-2xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="batch-dialog-title" className="modal-title">
              {t("title", {
                action: canChooseRemoval
                  ? t("action.uninstall")
                  : t(BATCH_ACTION_KEYS[action]),
              })}
            </h2>
            <p className="modal-sub">
              {copyToProject
                ? t("sub.copyToProject")
                : copyToGlobal
                  ? t("sub.copyToGlobal", { project: scopeLabel ?? t("project") })
                  : scopeLabel ?? (scope === "global" ? t("global") : t("project"))}{" "}
              · {t("sub.selected", {
                num: selection.skills.length,
                unit: isClean ? t("sub.records") : t("sub.skills"),
              })}
              {hasAgents ? t("sub.agents", { count: agentIds.length }) : ""}
            </p>
            {copyToProject && projectRoot ? <p className="mono break-all mt-1 text-xs text-muted-foreground">{preview?.project?.displayName} · {preview?.project?.root ?? projectRoot}</p> : null}
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            className="size-7 shrink-0"
            aria-label={t("dialog.close")}
            disabled={running}
            onClick={onClose}
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>
        <div className="modal-body" tabIndex={0}>
          {["uninstall", "uninstall_agents", "detach"].includes(action) && <AffectedPacks skillIds={skillIds} />}
          <ActualCliCommands taskId={taskId} />
          {!running && !viewingResult ? (
            <>
              {isClean ? <p className="notice mb-4">{t("note.cleanRecords")}</p> : null}
              {isRestore ? <p className="notice mb-4">{t("note.restore")}</p> : null}
              {canChooseRemoval ? (
                <fieldset className="mb-4" disabled={disabled || retrying}>
                  <legend className="field-label">{t("uninstallMode.legend")}</legend>
                  <div className="flex flex-wrap gap-5 mt-2">
                    {(["all", "agents"] as const).map((value) => (
                      <label key={value} className="flex items-center gap-2 text-sm">
                        <input type="radio" name="batch-uninstall-mode" value={value} checked={uninstallMode === value}
                          onChange={() => {
                            setUninstallMode(value);
                          }} />
                        {value === "agents"
                          ? t("uninstallMode.byAgents")
                          : t("uninstallMode.all")}
                      </label>
                    ))}
                  </div>
                </fieldset>
              ) : null}
              {canChooseTarget ? (
                <fieldset className="mb-4" disabled={disabled || retrying || picking}>
                  <legend className="field-label">{t("attachTarget.legend")}</legend>
                  <div className="flex gap-5 mt-2">
                    {(["global", "project"] as const).map((value) => (
                      <label key={value} className="flex items-center gap-2 text-sm">
                        <input type="radio" name="batch-target-scope" checked={targetScope === value}
                          onChange={() => {
                            setTargetScope(value);
                            setSelectedAgents(new Set());
                          }} />
                        {value === "global" ? t("global") : t("project")}
                      </label>
                    ))}
                  </div>
                  {copyToProject ? (
                    <div className="mt-3">
                      <div className="flex flex-wrap items-center gap-2">
                        <select className="batch-project-select flex-1 min-w-0" aria-label={t("copy.selectProjectAria")}
                          value={projectRoot} onChange={(event) => {
                            setProjectRoot(event.target.value);
                            setSelectedAgents(new Set());
                          }}>
                          <option value="">{t("copy.chooseExisting")}</option>
                          {projects.map((project) => <option key={project.id} value={project.root} disabled={!project.available}>
                            {project.displayName}{!project.available ? t("unavailable") : ""}
                          </option>)}
                          {projectRoot && !projects.some((p) => p.root === projectRoot) ? (
                            <option value={projectRoot}>
                              {t("copy.newProject", {
                                name: projectRoot.split("/").pop() ?? projectRoot,
                              })}
                            </option>
                          ) : null}
                        </select>
                        <Button variant="outline" size="sm" onClick={() => void chooseDirectory()}>
                          <FolderOpen className="size-4" aria-hidden="true" />{picking ? t("copy.picking") : t("copy.chooseDir")}
                        </Button>
                      </div>
                      <p className="notice mt-3">{t("copy.note")}</p>
                    </div>
                  ) : null}
                </fieldset>
              ) : null}
              {copyToGlobal ? <p className="notice mb-3">{t("copy.globalNote")}</p> : null}
              {hasAgents ? (
                <fieldset className="batch-agents">
                  <legend className="field-label">{t("agents.legend")}</legend>
                  {visibleAgents.map((agent) => {
                    const unavailable =
                      agent.shared || (!isAgentRemoval && agent.universal) || !agent.detected;
                    const count = agentCounts.get(agent.id) ?? 0;
                    return (
                      <label
                        key={agent.id}
                        className="batch-agent"
                        data-disabled={unavailable || undefined}
                      >
                        <input
                          type="checkbox"
                          checked={selectedAgents.has(agent.id)}
                          disabled={unavailable || disabled || retrying}
                          aria-label={t("agents.selectAria", { name: agent.displayName })}
                          onChange={() => {
                            setSelectedAgents((current) => {
                              const next = new Set(current);
                              if (next.has(agent.id)) next.delete(agent.id);
                              else next.add(agent.id);
                              return next;
                            });
                          }}
                        />
                        <AgentLogo
                          agentId={agent.id}
                          agentName={agent.displayName}
                        />
                        <span>{agent.displayName}</span>
                        <span className="ml-auto text-muted-foreground text-xs">
                          {unavailable
                            ? agent.shared || (!isAgentRemoval && agent.universal)
                              ? isAgentRemoval
                                ? t("agents.sharedRemove")
                                : t("agents.shared")
                              : t("agents.notDetected")
                            : isRestore
                              ? t("agents.additionalAttach")
                              : t("agents.opCount", { count })}
                        </span>
                      </label>
                    );
                  })}
                  {visibleAgents.length === 0 ? (
                    <p className="text-xs text-muted-foreground">
                      {t("agents.none")}
                    </p>
                  ) : null}
                </fieldset>
              ) : null}
              {changed ? (
                <p role="status" className="notice mt-3">
                  {t("changedNotice")}
                </p>
              ) : null}
              {loading ? (
                <p
                  role="status"
                  className="flex items-center gap-2 py-5 text-sm text-muted-foreground"
                >
                  <Loader2 className="size-4 animate-spin" aria-hidden="true" />
                  {t("loading")}
                </p>
              ) : (
                <>
                  <div className="batch-summary" aria-live="polite">
                    <strong>{t("summary.candidates", { count: candidates.length })}</strong>
                    <span>{t("summary.skipped", { count: skipped.length })}</span>
                  </div>
                  {isCopy && preview ? <p className="mt-1 mb-3 text-xs text-muted-foreground">
                    {t("summary.copySplit", {
                      copies: candidates.filter((c) => c.operation === "copy").length,
                      attaches: candidates.filter((c) => c.operation === "attach").length,
                    })}
                  </p> : null}
                  {copyToProject && !projectRoot ? <p className="notice">{t("copy.noProject")}</p> : null}
                  {hasAgents && !isCopy && !isRestore && agentIds.length === 0 ? (
                    <p className="notice">{t("agents.noneSelected")}</p>
                  ) : null}
                  {preview && preview.targets.length > 0 ? (
                    <ul className="batch-preview-list">
                      {preview.targets.map((target) => (
                        <li
                          key={target.key}
                          data-testid="batch-target"
                          data-eligible={target.eligible}
                        >
                          <div className="flex items-center justify-between gap-3">
                            <strong>{batchTargetLabel(target, copyTag)}</strong>
                            <span className="shrink-0 text-xs text-muted-foreground">
                              {target.eligible ? t("status.executable") : t("status.skipped")}
                            </span>
                          </div>
                          {isRestore ? <p className="mt-1 text-muted-foreground break-all">{target.source} · {target.reference ?? t("restore.defaultBranch")}</p> : null}
                          {target.reason ? (
                            <p className="mt-1 text-muted-foreground">
                              {target.reason}
                            </p>
                          ) : null}
                          {isCopy && target.eligible && target.operation === "copy" && target.localModification !== "clean" ? (
                            <p className="mt-1 text-warning">{target.localModification === "modified" ? t("copy.copyModified") : t("copy.copyUnknown")}</p>
                          ) : null}
                          {target.eligible &&
                          (action === "uninstall" || (isAgentRemoval && target.deletesCopy)) &&
                          target.localModification !== "clean" ? (
                            <p className="mt-1 text-warning">
                              {target.localModification === "modified"
                                ? t("uninstallWarn.modified")
                                : t("uninstallWarn.unknown")}
                            </p>
                          ) : null}
                          {target.eligible && target.deletesCopy ? (
                            <p className="mt-1 text-warning">
                              {target.removesLastCopy ? t("deleteWarn.lastCopy") : t("deleteWarn.copy")}
                            </p>
                          ) : null}
                          {target.eligible &&
                          (needsDelete || action === "detach" || isCopy || isClean || isRestore) ? (
                            <ul className="mt-1 text-muted-foreground">
                              {target.paths.map((path) => (
                                <li key={path} className="mono break-all">
                                  {path}
                                </li>
                              ))}
                            </ul>
                          ) : null}
                        </li>
                      ))}
                    </ul>
                  ) : null}
                  {candidates.length === 0 &&
                  (!hasAgents || isCopy || isRestore || agentIds.length > 0) &&
                  !previewError ? (
                    <p className="notice">
                      {t("noTargets")}
                    </p>
                  ) : null}
                </>
              )}
              {isAgentRemoval ? (
                <p className="notice mt-3">
                  {t("note.agentRemoval")}
                </p>
              ) : null}
              {removesLastCopy ? (
                <p role="alert" className="notice mt-3" data-tone="negative">
                  {t("note.lastCopy")}
                </p>
              ) : null}
              {action === "uninstall" ? (
                <div className="notice mt-3" data-tone="negative">
                  <AlertTriangle
                    className="mt-0.5 size-4 shrink-0"
                    aria-hidden="true"
                  />
                  <p>
                    {t("note.uninstall")}
                  </p>
                </div>
              ) : null}
              {action === "update" ? (
                <p className="notice mt-3">
                  {t("note.update")}
                </p>
              ) : null}
              {needsDelete ? (
                <label className="batch-confirm">
                  <input
                    type="checkbox"
                    aria-label={isAgentRemoval ? t("confirm.removeAria") : t("confirm.uninstallAria")}
                    checked={confirmedDelete}
                    disabled={loading || candidates.length === 0}
                    onChange={(e) => operation.confirmDeletion(e.target.checked)}
                  />
                  <span>
                    {isAgentRemoval ? t("confirm.removeText")
                      : t("confirm.deleteText")}
                  </span>
                </label>
              ) : null}
              {needsCopies ? (
                <label className="batch-confirm">
                  <input
                    type="checkbox"
                    aria-label={t("confirm.copiesAria")}
                    checked={confirmedCopies}
                    disabled={loading}
                    onChange={(e) => operation.confirmCopies(e.target.checked)}
                  />
                  <span>{removesLastCopy ? t("confirm.lastCopyText")
                    : t("confirm.copiesText")}</span>
                </label>
              ) : null}
              <MutationError
                error={previewError}
                testId="batch-preview-error"
              />
              {previewError ? (
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void operation.reload()}
                  disabled={loading}
                >
                  {t("reloadPreview")}
                </Button>
              ) : null}
            </>
          ) : null}
          {running ? (
            <>
              <MutationProgress
                phase={
                  action === "uninstall" && phase === "running_cli"
                    ? null
                    : phase
                }
                label={t("runningLabel", { action: actionLabel })}
                message={message}
                completed={completed}
                total={total}
                cancelling={cancelling}
                canCancel={!!taskId && !cancelling}
                cancelLabel={t("stopFurther")}
                onCancel={() => void operation.cancel()}
              />
              <p className="mt-2 text-xs text-muted-foreground">
                {t("stopNote")}
              </p>
            </>
          ) : null}
          <MutationError error={startError} testId="batch-start-error" />
          <MutationError error={error} testId="batch-error" />
          {combinedResult ? (
            <MutationResult
              action={action}
              result={combinedResult}
              testIdPrefix="batch"
              showReveal
              copy={t("resultCopyNote")}
            />
          ) : null}
          {hasHistory && !viewingResult && !running ? (
            <p className="mt-3 text-xs text-muted-foreground">
              {t("historyNote", { count: successfulTargets })}
            </p>
          ) : null}
        </div>
        <div className="modal-foot batch-foot">
          <span className="modal-foot-note">
            {running
              ? t("foot.running")
              : retrying
                ? t("foot.retrying")
                : t("foot.previewFirst")}
          </span>
          <div className="flex flex-wrap items-center gap-2">
            {viewingResult ? (
              <>
                {isCopy && result?.scope && onViewScope ? (
                  <Button variant="outline" size="sm" onClick={() => onViewScope(result.scope!)}>
                    {t(copyToGlobal ? "viewGlobal" : "viewProject")}
                  </Button>
                ) : null}
                {canRetry ? (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={disabled}
                    onClick={operation.retry}
                  >
                    {t("retryFailed")}
                  </Button>
                ) : null}
                <Button size="sm" onClick={onClose}>
                  {t("done")}
                </Button>
              </>
            ) : running ? (
              <Button
                variant="outline"
                size="sm"
                disabled={!taskId || cancelling}
                onClick={() => void operation.cancel()}
              >
                {cancelling ? t("cancelling") : t("stopFurther")}
              </Button>
            ) : (
              <>
                <Button variant="ghost" size="sm" onClick={onClose}>
                  {t("cancel")}
                </Button>
                <Button
                  size="sm"
                  variant={needsDelete ? "destructive" : "default"}
                  disabled={submitDisabled}
                  onClick={() => void operation.confirm()}
                >{isClean
                  ? t("submit.clean", { count: candidates.length })
                  : isRestore
                    ? t("submit.restore", { count: candidates.length })
                    : t("submit.confirm", {
                        action: actionLabel,
                        num: candidates.length,
                      })}</Button>
                <CommandHelp label={t("commandHelp")}>
                  {loading ? <p className="text-xs text-muted-foreground">{t("loading")}</p> :
                    previewError ? <p className="text-xs text-muted-foreground">{previewError.message}</p> :
                    !preview ? <p className="text-xs text-muted-foreground">{t("noTargetSelected")}</p> :
                    <CliCommandPreviewList entries={candidates.map((target) => ({
                      name: batchTargetLabel(target, copyTag), command: target.command ?? null,
                      reason: target.command ? null : t("noCliReason"),
                    }))} />}
                </CommandHelp>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
