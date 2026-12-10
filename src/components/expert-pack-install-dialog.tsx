import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import {
  asAppError,
  fallbackError,
  preparePackInstall,
  startPackInstall,
} from "../lib/api";
import type { PackPreview, LocalPack } from "../lib/expert-packs";
import type { AppError, InventorySnapshot, ScopeId } from "../lib/types";
import { taskEventDriver, useMutation } from "../lib/mutation";
import { useModalFocus } from "../hooks/use-modal-focus";
import { joinNames } from "../i18n/format";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import {
  ActualCliCommands,
  CliCommandPreviewList,
} from "./cli-command-display";
import { MarketplaceCliHelp } from "./marketplace-cli-help";

const ACTION_KEYS = {
  install: "installDialog.actionInstall",
  reuse: "installDialog.actionReuse",
  attach: "installDialog.actionAttach",
} as const;

export function ExpertPackInstallDialog({
  slug,
  title,
  scope,
  scopeLabel,
  inventory,
  local: initialLocal,
  disabled,
  onClose,
}: {
  slug: string;
  title: string;
  scope: ScopeId;
  scopeLabel: string;
  inventory?: InventorySnapshot;
  local?: LocalPack;
  disabled: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation("expert");
  const [local] = useState(initialLocal);
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [agents, setAgents] = useState(local?.snapshot.agents ?? []);
  const [preview, setPreview] = useState<PackPreview | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [prepareError, setPrepareError] = useState<AppError | null>(null);
  const mutation = useMutation({
    action: "install",
    scope,
    fallbackFailure: t("installDialog.fallbackFailure"),
    fallbackStart: t("installDialog.fallbackStart"),
  });
  const {
    running,
    result,
    startError,
    error,
    taskId,
    message,
    phase,
    completed,
    total,
    cancelling,
  } = mutation.state;
  const close = () => {
    if (!preparing && mutation.requestClose()) onClose();
  };
  useModalFocus({
    open: true,
    panelRef,
    initialFocusRef: closeRef,
    onClose: close,
    canClose: () => !preparing && mutation.canClose(),
  });
  async function prepare() {
    setPreparing(true);
    setPrepareError(null);
    setPreview(null);
    mutation.reset();
    try {
      setPreview(await preparePackInstall(scope, slug, agents));
    } catch (e) {
      setPrepareError(asAppError(e) ?? fallbackError(t("installDialog.prepareError")));
    } finally {
      setPreparing(false);
    }
  }
  const failure = prepareError ?? startError ?? error;
  const agentNames = (ids: string[]) =>
    joinNames(
      ids.map(
        (id) =>
          inventory?.installTargets.find((a) => a.id === id)?.displayName ?? id,
      ),
    );
  return (
    <div
      className="modal-overlay"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="pack-install-title"
        className="modal-panel max-w-3xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="pack-install-title" className="modal-title">
              {t("installDialog.title", {
                action: local ? t("install.topUp") : t("install.pack"),
                name: title,
              })}
            </h2>
            <p className="modal-sub">
              {t("installDialog.sub", { scope: scopeLabel })}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("installDialog.closeAria")}
            disabled={preparing || !mutation.canClose()}
            onClick={close}
          >
            <X />
          </Button>
        </div>
        <div className="modal-body space-y-4">
          {!running && !result && (
            <>
              {local ? (
                <p className="notice">
                  {t("installDialog.localNote", { names: agentNames(agents) })}
                </p>
              ) : (
                <fieldset disabled={preparing || !!preview || disabled}>
                  <legend className="font-medium mb-2">{t("installDialog.selectAgents")}</legend>
                  <div className="flex flex-wrap gap-4">
                    {inventory?.installTargets.map((agent) => (
                      <label key={agent.id} className="flex items-center gap-2">
                        <input
                          type="checkbox"
                          disabled={!agent.detected && scope === "global"}
                          checked={agents.includes(agent.id)}
                          onChange={(e) =>
                            setAgents((old) =>
                              e.target.checked
                                ? [...old, agent.id]
                                : old.filter((id) => id !== agent.id),
                            )
                          }
                        />
                        {agent.displayName}
                        {agent.shared ? t("installDialog.sharedSuffix") : ""}
                      </label>
                    ))}
                  </div>
                </fieldset>
              )}
              {!preview ? (
                <Button
                  disabled={preparing || disabled || !agents.length}
                  onClick={() => void prepare()}
                >
                  {preparing ? t("installDialog.preparing") : t("installDialog.preview")}
                </Button>
              ) : (
                <>
                  <p>
                    {t("installDialog.targetsLine", {
                      scope: scopeLabel,
                      names: agentNames(preview.snapshot.agents),
                    })}
                  </p>
                  <div className="pack-table-wrap">
                    <table className="pack-table">
                      <thead>
                        <tr>
                          <th>{t("installDialog.colSkill")}</th>
                          <th>{t("installDialog.colVersion")}</th>
                          <th>{t("installDialog.colAction")}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {preview.items.map((item) => {
                          const member = preview.snapshot.members.find(
                            (m) => m.name === item.name,
                          );
                          return (
                            <tr key={item.name}>
                              <td>
                                {item.name}
                                <small>
                                  {member
                                    ? `@${member.coordinate.namespace}/${member.coordinate.slug}`
                                    : t("installDialog.workflowEntryFallback")}
                                </small>
                              </td>
                              <td>
                                {item.version ?? t("installDialog.versionFallback")}
                                {item.snapshotVersion &&
                                  item.version !== item.snapshotVersion && (
                                    <small>
                                      {t("installDialog.snapshotVersionNote", {
                                        version: item.snapshotVersion,
                                      })}
                                    </small>
                                  )}
                              </td>
                              <td>
                                {t(ACTION_KEYS[item.action])}
                                {item.missingAgents.length > 0 && (
                                  <small>
                                    {agentNames(item.missingAgents)}
                                  </small>
                                )}
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                  <details open>
                    <summary>
                      {t("installDialog.workflowFinal", {
                        name: preview.snapshot.workflowName,
                      })}
                    </summary>
                    <p className="text-sm text-muted-foreground">
                      {t("installDialog.workflowNote")}
                    </p>
                    <pre className="pack-document">
                      {preview.snapshot.installedWorkflow}
                    </pre>
                  </details>
                  <details>
                    <summary>{t("installDialog.originalWorkflowLabel")}</summary>
                    <pre className="pack-document">
                      {preview.snapshot.originalWorkflow}
                    </pre>
                  </details>
                  <CliCommandPreviewList entries={preview.commands.entries} />
                  <div className="flex gap-2">
                    <Button
                      disabled={disabled || !!startError}
                      onClick={() =>
                        void mutation.start(
                          taskEventDriver({
                            total: preview.items.length,
                            message: t("installDialog.startMessage"),
                            launch: (onEvent) =>
                              startPackInstall(
                                scope,
                                preview.commands.id,
                                onEvent,
                              ),
                          }),
                        )
                      }
                    >
                      {t("installDialog.confirm")}
                    </Button>
                    <Button
                      variant="outline"
                      onClick={() => {
                        setPreview(null);
                        setPrepareError(null);
                        mutation.reset();
                      }}
                    >
                      {t("installDialog.repreview")}
                    </Button>
                  </div>
                </>
              )}
            </>
          )}
          <MutationError error={failure} />
          {failure?.code === "marketplace.cli_unavailable" && (
            <MarketplaceCliHelp
              onReady={() => {
                setPrepareError(null);
                setPreview(null);
                mutation.reset();
              }}
            />
          )}
          {running && (
            <MutationProgress
              phase={phase}
              message={message}
              completed={completed}
              total={total}
              cancelling={cancelling}
              canCancel
              onCancel={() =>
                void mutation.cancel(t("installDialog.cancelReason"))
              }
            />
          )}
          <ActualCliCommands taskId={taskId} />
          {result && (
            <>
              <MutationResult
                action="install"
                result={{
                  ...result,
                  rows: result.rows.map((row) =>
                    row.status === "skipped"
                      ? { ...row, statusKey: "row.not_executed" }
                      : row,
                  ),
                }}
                testIdPrefix="expert-pack"
              />
              <p className="text-sm">
                {t("installDialog.resultNote")}
              </p>
              <Button variant="outline" onClick={close}>
                {t("installDialog.backToPack")}
              </Button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
