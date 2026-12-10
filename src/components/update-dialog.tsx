import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertTriangle,
  ArrowUpCircle,
  HardDrive,
  ShieldAlert,
  X,
} from "lucide-react";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { useModalFocus } from "../hooks/use-modal-focus";
import { useSkillAutoUpdateStateQuery } from "../hooks/use-skill-auto-update";
import { asAppError, previewUpdateChanges, startUpdate } from "../lib/api";
import {
  UPDATE_REASON_ORDER,
  type UpdateDialogView,
} from "../lib/update-view";
import {
  LOCAL_MODIFICATION_KEYS,
  shortHash,
} from "../lib/inventory-view";
import { joinNames } from "../i18n/format";
import { taskEventDriver, useMutation } from "../lib/mutation";
import type { AppError, ScopeId, UpdateChangePreview } from "../lib/types";
import { GLOBAL_SCOPE } from "../lib/types";
import { useCliCommandPreview } from "../hooks/use-cli-commands";
import { ActualCliCommands, CliCommandPreviewList, CliPreviewHelp, CliPreviewStatus, CliRetryControl } from "./cli-command-display";
import { CommandHelp } from "./ui/command-help";
import { UpdateChangesView } from "./update-changes";

interface UpdateDialogProps {
  open: boolean;
  scope: ScopeId;
  view: UpdateDialogView;
  onClose: () => void;
}

export function UpdateDialog({
  open,
  scope,
  view,
  onClose,
}: UpdateDialogProps) {
  const { t } = useTranslation("update");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const [confirmed, setConfirmed] = useState(false);
  const [attemptNames, setAttemptNames] = useState<string[] | null>(null);
  const [showChanges, setShowChanges] = useState(false);
  const [changePreview, setChangePreview] = useState<UpdateChangePreview | null>(null);
  const [changeBaseId, setChangeBaseId] = useState<string | null>(null);
  const [changesLoading, setChangesLoading] = useState(false);
  const [changesError, setChangesError] = useState<AppError | null>(null);
  const [changesStale, setChangesStale] = useState(false);
  const changesRequest = useRef(0);
  const lastCommandChanged = useRef<AppError | null>(null);

  const mutation = useMutation({
    action: "update",
    scope,
    fallbackFailure: t("dialog.fallbackFailure"),
    fallbackStart: t("dialog.fallbackStart"),
  });
  const autoUpdate = useSkillAutoUpdateStateQuery(GLOBAL_SCOPE);
  const autoUpdateNames = new Set(
    scope === GLOBAL_SCOPE
      ? (autoUpdate.data?.policies ?? [])
          .filter((policy) => policy.status === "active")
          .map((policy) => policy.skillName)
      : [],
  );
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

  const {
    mode,
    summary,
    grouped,
    initialNames,
    singleSkill,
    singleEligible,
    singleNeedsConfirmation,
    singleCopyAgents,
    singleAffectedAgents,
    copyCandidates,
  } = view;
  const executionNames = attemptNames ?? initialNames;
  const commandPreview = useCliCommandPreview(scope, open && !running && !result && executionNames.length > 0 ? { action: "update", skills: executionNames } : null);
  const basePreviewId = commandPreview.data?.id;
  const changesMatchBase = changePreview !== null && changeBaseId === basePreviewId;
  const activeChanges = changesMatchBase && !changesStale ? changePreview : null;
  const pinnedPreview = activeChanges?.commandPreview ?? null;
  const effectivePreviewId = pinnedPreview?.id ?? basePreviewId;
  const mustRepreview = changesStale || (changePreview !== null && !changesMatchBase);
  const canStart =
    !running &&
    executionNames.length > 0 &&
    (!singleNeedsConfirmation || confirmed) &&
    !!effectivePreviewId &&
    !commandPreview.isFetching &&
    !commandPreview.isError &&
    !changesLoading &&
    !mustRepreview;

  const launch = useCallback(
    (names: string[], previewId = basePreviewId, changeId?: string) => {
      if (names.length === 0 || !previewId || mutation.stateRef.current.running) return;
      setAttemptNames(names);
      void mutation.start(
        taskEventDriver({
          total: names.length,
          message: t("dialog.preparingMessage"),
          launch: (onEvent) => startUpdate(names, onEvent, scope, previewId, changeId),
        }),
      );
    },
    [mutation.start, mutation.stateRef, basePreviewId, scope],
  );

  const prepareChanges = useCallback(async () => {
    const baseId = commandPreview.data?.id;
    const name = singleSkill?.name;
    if (!baseId || !name) return;
    const request = ++changesRequest.current;
    setChangesLoading(true);
    setChangesError(null);
    setChangeBaseId(baseId);
    try {
      const preview = await previewUpdateChanges(scope, name, baseId);
      if (changesRequest.current !== request) return;
      setChangePreview(preview);
      setChangesStale(false);
    } catch (raw) {
      if (changesRequest.current !== request) return;
      setChangePreview(null);
      setChangesError(
        asAppError(raw) ?? { message: t("dialog.changesError"), retryable: true },
      );
    } finally {
      if (changesRequest.current === request) setChangesLoading(false);
    }
  }, [commandPreview.data?.id, scope, singleSkill?.name]);

  const openChanges = useCallback(() => {
    setShowChanges(true);
    if (!activeChanges) void prepareChanges();
  }, [activeChanges, prepareChanges]);

  const cancelChanges = useCallback(() => {
    changesRequest.current += 1;
    setChangesLoading(false);
    setChangesError(null);
    setShowChanges(false);
  }, []);

  useEffect(() => {
    if (!open) return;
    mutation.reset();
    setConfirmed(false);
    setAttemptNames(null);
    setShowChanges(false);
    setChangePreview(null);
    setChangeBaseId(null);
    setChangesLoading(false);
    setChangesError(null);
    setChangesStale(false);
    lastCommandChanged.current = null;
    changesRequest.current += 1;
  }, [open, mode, mutation.reset]);
  useEffect(() => {
    const failure = startError ?? error;
    if (failure?.code !== "cli.command_changed") return;
    if (lastCommandChanged.current === failure) return;
    lastCommandChanged.current = failure;
    if (changePreview) {
      setChangesStale(true);
      setShowChanges(false);
    }
    void commandPreview.refetch();
  }, [startError, error, changePreview, commandPreview.refetch]);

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
    mutation.cancel(t("dialog.cancelBlocked"));

  if (!open) return null;

  const title =
    showChanges && singleSkill
      ? t("dialog.titleChanges", { name: singleSkill.name })
      : mode === "single" && singleSkill
        ? t("dialog.titleSingle", { name: singleSkill.name })
        : t("dialog.titleAll");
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
        aria-labelledby="update-dialog-title"
        data-testid="update-dialog"
        data-mode={mode}
        className={`modal-panel ${showChanges ? "max-w-4xl" : "max-w-2xl"}`}
      >
        <div className="modal-head">
          <div>
            <h2 id="update-dialog-title" className="modal-title">
              <ArrowUpCircle
                className="size-4 text-muted-foreground"
                aria-hidden="true"
              />
              {title}
            </h2>
            <p className="modal-sub">
              {showChanges ? t("dialog.subChanges") : t("dialog.subMain")}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("dialog.closeAria")}
            disabled={closeDisabled}
            title={closeDisabled ? t("dialog.closeDisabledTitle") : undefined}
            onClick={closeDialog}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>

        <div className="modal-body">
          {showChanges && showInitial && singleSkill ? (
            <UpdateChangesView
              preview={activeChanges ?? changePreview}
              loading={changesLoading}
              error={changesError}
              onRetry={() => void prepareChanges()}
              onBack={() => setShowChanges(false)}
              onCancelPreparation={cancelChanges}
            />
          ) : null}
          {!showChanges && showInitial && mode === "all" && commandPreview.data?.marketplaceVersions ? <div className="panel-well space-y-2"><p className="font-medium">{t("dialog.skillHubVersions")}</p>{Object.entries(commandPreview.data.marketplaceVersions).map(([name, version]) => <p key={name}>{name} · {version}</p>)}</div> : null}
          {!showChanges && showInitial && mode === "single" ? (
            <div data-testid="update-single-confirm">
              {!singleSkill || !singleEligible ? (
                <div className="notice" data-tone="warning">
                  {t("dialog.noEligible")}
                </div>
              ) : (
                <>
                  <div className="panel-well">
                    <div className="kv-row">
                      <span className="text-muted-foreground">{t("dialog.source")}</span>
                      <strong className="font-mono">
                        {singleSkill.source ?? t("dialog.sourceUnknown")}
                        {singleSkill.updateResult?.ref
                          ? `#${singleSkill.updateResult.ref}`
                          : ""}
                      </strong>
                    </div>
                    <div className="kv-row">
                      <span className="text-muted-foreground">{t("dialog.currentVersion")}</span>
                      <strong
                        className="font-mono"
                        title={singleSkill.updateResult?.lockHash ?? undefined}
                      >
                        {singleSkill.updateResult?.lockHash
                          ? singleSkill.sourceType === "skillhub" ? singleSkill.updateResult.lockHash : shortHash(singleSkill.updateResult.lockHash, 10)
                          : "—"}
                      </strong>
                    </div>
                    <div className="kv-row">
                      <span className="text-muted-foreground">{t("dialog.targetVersion")}</span>
                      <strong
                        className="font-mono"
                        title={singleSkill.updateResult?.remoteHash ?? undefined}
                      >
                        {singleSkill.updateResult?.remoteHash
                          ? singleSkill.sourceType === "skillhub" ? commandPreview.data?.marketplaceVersions?.[singleSkill.name] ?? singleSkill.updateResult.remoteHash : shortHash(singleSkill.updateResult.remoteHash, 10)
                          : "—"}
                      </strong>
                    </div>
                    <div className="kv-row">
                      <span className="text-muted-foreground">{t("dialog.affectedAgents")}</span>
                      <strong>
                        {singleAffectedAgents.length > 0
                          ? joinNames(singleAffectedAgents)
                          : t("dialog.noAgents")}
                      </strong>
                    </div>
                    <div className="kv-row">
                      <span className="text-muted-foreground">{t("dialog.localChanges")}</span>
                      <strong>
                        {t(LOCAL_MODIFICATION_KEYS[singleSkill.localModification])}
                      </strong>
                    </div>
                  </div>

                  {singleSkill.localModification !== "clean" ? (
                    <div
                      data-testid="update-local-warning"
                      className="notice mt-3" data-tone="warning"
                    >
                      <AlertTriangle
                        className="mt-0.5 size-4 shrink-0"
                        aria-hidden="true"
                      />
                      <div>
                        <p className="font-medium">
                          {t("dialog.localOverwriteTitle")}
                        </p>
                        <p className="mt-0.5">
                          {t("dialog.localOverwriteBody")}
                        </p>
                      </div>
                    </div>
                  ) : null}

                  {singleCopyAgents.length > 0 ? (
                    <div
                      data-testid="update-copy-warning"
                      className="notice mt-3" data-tone="warning"
                    >
                      <ShieldAlert
                        className="mt-0.5 size-4 shrink-0"
                        aria-hidden="true"
                      />
                      <div>
                        <p className="font-medium">
                          {t("dialog.copyToSymlinkTitle")}
                        </p>
                        <p className="mt-0.5">
                          {t("dialog.copyToSymlinkBody", {
                            agents: joinNames(singleCopyAgents),
                          })}
                        </p>
                      </div>
                    </div>
                  ) : null}

                  {singleNeedsConfirmation ? (
                    <label className="mt-3 flex cursor-pointer items-start gap-2 rounded-md border border-border px-3 py-2.5 text-[13px] leading-relaxed">
                      <input
                        type="checkbox"
                        className="mt-0.5"
                        aria-label={t("dialog.confirmLocalAria")}
                        checked={confirmed}
                        onChange={(event) => setConfirmed(event.target.checked)}
                      />
                      <span>
                        {t("dialog.confirmLocalLabel")}
                      </span>
                    </label>
                  ) : null}

                  <div className="notice mt-3">
                    <HardDrive
                      className="mt-0.5 size-4 shrink-0"
                      aria-hidden="true"
                    />
                    {t("dialog.mountScopeNote")}
                  </div>

                  <div className="mt-3 flex flex-wrap items-center gap-2">
                    <Button
                      variant="ghost"
                      size="sm"
                      data-testid="update-view-changes"
                      disabled={!commandPreview.data || commandPreview.isFetching || changesLoading}
                      onClick={openChanges}
                    >
                      {changesLoading ? t("dialog.preparingChanges") : t("dialog.viewChanges")}
                    </Button>
                    {activeChanges ? (
                      <span className="text-[12px] text-muted-foreground" data-testid="update-changes-ready">
                        {t("dialog.changesReady", {
                          label: activeChanges.evidence.label,
                          added: activeChanges.stats.added,
                          modified: activeChanges.stats.modified,
                          removed: activeChanges.stats.removed,
                        })}
                      </span>
                    ) : null}
                  </div>

                  {mustRepreview ? (
                  <div className="notice mt-3" data-tone="warning" data-testid="update-changes-stale">
                    {t("dialog.changesStale")}
                  </div>
                  ) : null}
                </>
              )}
            </div>
          ) : null}

          {!showChanges && showInitial && mode === "all" ? (
            <div className="grid gap-2 sm:grid-cols-2">
              <section
                data-testid="update-candidates"
                className="panel-well"
              >
                <div className="flex items-baseline gap-2">
                  <strong className="num text-[24px] font-medium leading-none">
                    {summary.candidates.length}
                  </strong>
                  <span className="text-[13px] font-medium">{t("dialog.candidates")}</span>
                </div>
                <p className="mt-1.5 text-[12px] leading-relaxed text-muted-foreground">
                  {t("dialog.candidatesNote")}
                  {autoUpdateNames.size > 0 ? t("dialog.autoNote") : null}
                </p>
                {summary.candidates.length === 0 ? (
                  <p className="mt-2 text-[12px] text-muted-foreground">
                    {t("dialog.noCandidates")}
                  </p>
                ) : (
                  <ul className="mt-2 space-y-1 text-[12px]">
                    {summary.candidates.map((skill) => (
                      <li
                        key={skill.name}
                        data-testid="update-candidate"
                        data-skill-name={skill.name}
                        className="rounded-sm bg-card px-2 py-1.5"
                      >
                        <span className="font-medium">{skill.name}</span>
                        <span className="ml-1 text-muted-foreground">
                          {skill.source ?? t("dialog.sourceUnknown")}
                        </span>
                        {autoUpdateNames.has(skill.name) ? (
                          <Badge variant="default" className="ml-1">
                            {t("dialog.autoBadge")}
                          </Badge>
                        ) : null}
                        {copyCandidates.has(skill.name) ? (
                          <Badge variant="warning" className="ml-1">
                            copy → symlink
                          </Badge>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
              </section>

              <section
                data-testid="update-skipped"
                className="panel-well"
              >
                <div className="flex items-baseline gap-2">
                  <strong className="num text-[24px] font-medium leading-none">
                    {summary.skipped.length}
                  </strong>
                  <span className="text-[13px] font-medium">{t("dialog.skipped")}</span>
                </div>
                <p className="mt-1.5 text-[12px] leading-relaxed text-muted-foreground">
                  {t("dialog.skippedNote")}
                </p>
                {summary.skipped.length === 0 ? (
                  <p className="mt-2 text-[12px] text-muted-foreground">
                    {t("dialog.noSkipped")}
                  </p>
                ) : (
                  <div className="mt-2 space-y-2">
                    {UPDATE_REASON_ORDER.filter((reason) => grouped.has(reason)).map(
                      (reason) => {
                        const items = grouped.get(reason)!;
                        return (
                          <div key={reason}>
                            <p className="text-[12px] font-medium text-warning">
                              {t(items[0]!.labelKey)} · {items.length}
                            </p>
                            <ul className="mt-0.5 space-y-0.5 text-[12px] text-muted-foreground">
                              {items.map((item) => (
                                <li key={item.name} title={item.detail ?? t(item.detailKey)}>
                                  <span className="block font-medium text-foreground">
                                    {item.name}
                                  </span>
                                  <span className="block leading-relaxed">
                                    {item.detail ?? t(item.detailKey)}
                                  </span>
                                </li>
                              ))}
                            </ul>
                          </div>
                        );
                      },
                    )}
                  </div>
                )}
              </section>

              {copyCandidates.size > 0 ? (
                <div
                  data-testid="update-copy-warning"
                  className="notice sm:col-span-2" data-tone="warning"
                >
                  <ShieldAlert
                    className="mt-0.5 size-4 shrink-0"
                    aria-hidden="true"
                  />
                  <div>
                    <p className="font-medium">{t("dialog.copyToSymlinkTitle")}</p>
                    <p className="mt-0.5">
                      {t("dialog.copyToSymlinkAllBody", { num: copyCandidates.size })}
                    </p>
                  </div>
                </div>
              ) : null}
            </div>
          ) : null}

          {!showChanges && showInitial && pinnedPreview ? (
            <div className="mt-2" data-testid="update-pinned-command">
              <CliCommandPreviewList entries={pinnedPreview.entries} />
            </div>
          ) : null}
          {!showChanges && showInitial ? <CliPreviewStatus preview={commandPreview} /> : null}
          <ActualCliCommands taskId={taskId} />
          {running ? (
            <>
              <MutationProgress
                phase={phase}
                message={message}
                completed={completed}
                total={total}
                cancelling={cancelling}
                canCancel={Boolean(taskId) && !cancelling}
                cancelLabel={t("dialog.cancelUpdate")}
                onCancel={() => void handleCancelTask()}
              />
              <p className="mt-2 text-[12px] text-muted-foreground">
                {t("dialog.runningNote")}
              </p>
            </>
          ) : null}

          <MutationError error={startError} testId="update-start-error" />
          <MutationError error={error} testId="update-error" />

          {result ? (
            <MutationResult
              action="update"
              result={result}
              message={message}
              testIdPrefix="update"
              copy={t("dialog.resultCopy")}
              showReveal
              retryMode="failed"
              onRetry={(names) => void launch(names)}
              onRetryRow={(name) => void launch([name])}
              warningsTestId="update-warnings"
              disabled={running}
              renderRetry={(names, label) => <CliRetryControl scope={scope} request={{ action: "update", skills: names }} label={label} disabled={running} onExecute={(id) => launch(names, id)} />}
            />
          ) : null}
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">
            {showChanges
              ? t("dialog.footChanges")
              : running
                ? t("dialog.footRunning")
                : t("dialog.footMain")}
          </div>
          <div className="flex items-center gap-2">
            {showChanges && !running && !result ? (
              !changesLoading && !changesError ? (
                <>
                  <Button variant="ghost" size="sm" onClick={() => setShowChanges(false)}>
                    {t("dialog.backToConfirm")}
                  </Button>
                  <Button variant="ghost" size="sm" onClick={() => void prepareChanges()}>
                    {t("dialog.reprepare")}
                  </Button>
                  <Button variant="ghost" size="sm" onClick={closeDialog} disabled={closeDisabled}>
                    {t("dialog.cancel")}
                  </Button>
                </>
              ) : null
            ) : null}
            {!showChanges && !running && !result ? (
              <>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={closeDialog}
                  disabled={closeDisabled}
                >
                  {t("dialog.cancel")}
                </Button>
                <Button
                  size="sm"
                  onClick={() =>
                    void launch(executionNames, effectivePreviewId, activeChanges?.id)
                  }
                  disabled={!canStart}
                  title={
                    mustRepreview
                      ? t("dialog.hintRepreview")
                      : singleNeedsConfirmation && !confirmed
                        ? t("dialog.hintConfirm")
                        : undefined
                  }
                >
                  {t("dialog.start")}
                  {mode === "all" && executionNames.length > 0
                    ? ` (${executionNames.length})`
                    : ""}                </Button>
                {pinnedPreview ? (
                  <CommandHelp label={t("dialog.commandHelp")}>
                    <CliCommandPreviewList entries={pinnedPreview.entries} />
                  </CommandHelp>
                ) : (
                  <CliPreviewHelp preview={commandPreview} />
                )}
              </>
            ) : null}
            {running ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => void handleCancelTask()}
                disabled={!taskId || cancelling}
              >
                {cancelling ? t("dialog.cancelling") : t("dialog.cancelUpdate")}
              </Button>
            ) : null}
            {!running && result ? (
              <Button size="sm" onClick={closeDialog}>
                {result.outcome === "success" ? t("dialog.done") : t("dialog.close")}
              </Button>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}
