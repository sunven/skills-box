import { useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import { asAppError, fallbackError, prepareMarketplaceInstall, startMarketplaceInstall } from "../lib/api";
import { findInstalledSkill, marketplaceAddress, marketplaceKey, type MarketplaceCoordinate, type MarketplaceDetail, type MarketplacePreview } from "../lib/marketplace";
import type { AppError, InventorySnapshot, ScopeId } from "../lib/types";
import { useMutation, taskEventDriver } from "../lib/mutation";
import { useModalFocus } from "../hooks/use-modal-focus";
import { joinNames } from "../i18n/format";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { ActualCliCommands, CliCommandPreviewList } from "./cli-command-display";
import { MarketplaceCliHelp } from "./marketplace-cli-help";

export function MarketplaceInstallDialog({
  coordinate,
  scope,
  snapshot,
  disabled,
  onClose,
  onView,
  initialDetail,
  scopeLabel,
}: {
  coordinate: MarketplaceCoordinate;
  scope: ScopeId;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  initialDetail: MarketplaceDetail;
  onClose: () => void;
  onView: (name: string) => void;
}) {
  const { t } = useTranslation("marketplace");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [agents, setAgents] = useState<string[]>([]);
  const [preview, setPreview] = useState<MarketplacePreview | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [prepareError, setPrepareError] = useState<AppError | null>(null);
  const queryClient = useQueryClient();
  const mutation = useMutation({
    action: "install",
    scope,
    fallbackFailure: t("install.fallbackFailure"),
    fallbackStart: t("install.fallbackStart"),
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
  const data = preview?.detail ?? initialDetail;
  const installed = findInstalledSkill(
    snapshot?.skills,
    "skillhub",
    marketplaceAddress(coordinate),
  );
  const collision = data?.originalName
    ? snapshot?.skills.find(
        (s) => s.name === data.originalName && s !== installed,
      )
    : null;
  async function prepare() {
    setPreparing(true);
    setPrepareError(null);
    setPreview(null);
    mutation.reset();
    try {
      const prepared = await prepareMarketplaceInstall(scope, coordinate, agents);
      setPreview(prepared);
      queryClient.setQueryData(["marketplace", "detail", marketplaceKey(coordinate)], prepared.detail);
    } catch (e) {
      setPrepareError(
        asAppError(e) ?? fallbackError(t("install.prepareError")),
      );
    } finally {
      setPreparing(false);
    }
  }
  const failure = prepareError ?? startError ?? error;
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
        aria-labelledby="marketplace-install-title"
        className="modal-panel max-w-3xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="marketplace-install-title" className="modal-title">
              {t("install.title", { name: data.name })}
            </h2>
            <p className="modal-sub">
              {t("install.sub", {
                address: marketplaceAddress(coordinate),
                scope: scopeLabel,
              })}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("install.closeAria")}
            disabled={preparing || !mutation.canClose()}
            onClick={close}
          >
            <X />
          </Button>
        </div>
        <div className="modal-body space-y-4">
          {data ? (
            <>
              <div className="panel-well space-y-2">
                <p>{t("install.publisher", { name: data.publisher || coordinate.namespace })}</p>
                <p>{t("install.nameVersion", { name: data.originalName ?? t("install.nameFallback"), version: data.version })}</p>
                <p>{t("install.installTo", { scope: scopeLabel })}</p>
              </div>
              <MutationError error={data.installError} />
              {installed && !result ? (
                <Button
                  onClick={() => {
                    close();
                    onView(installed.name);
                  }}
                >
                  {t("install.installedView")}
                </Button>
              ) : collision ? (
                <p className="notice" role="alert">
                  {t("detailPage.collision", {
                    name: collision.name,
                    source: collision.source ?? t("detailPage.localSkill"),
                  })}
                </p>
              ) : !running && !result && !data.installError ? (
                <>
                  <fieldset disabled={preparing || !!preview || disabled}>
                    <legend className="font-medium mb-2">
                      {t("install.selectAgents", { scope: scopeLabel })}
                    </legend>
                    <div className="flex flex-wrap gap-4">
                      {snapshot?.installTargets.map((agent) => (
                        <label
                          key={agent.id}
                          className="flex gap-2 items-center"
                        >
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
                          {agent.shared ? t("install.sharedSuffix") : ""}
                        </label>
                      ))}
                    </div>
                  </fieldset>
                  {!preview ? (
                    <Button
                      disabled={preparing || disabled || agents.length === 0}
                      onClick={() => void prepare()}
                    >
                      {preparing ? t("install.preparing") : t("install.preview")}
                    </Button>
                  ) : (
                    <div className="panel-well space-y-3">
                      <p>
                        {t("install.confirmLine", {
                          name: data.originalName ?? "",
                          version: data.version,
                          scope: scopeLabel,
                        })}
                      </p>
                      <p className="text-sm">
                        {t("install.attachmentsLabel", {
                          names: joinNames(
                            agents.map(
                              (id) =>
                                snapshot?.installTargets.find((a) => a.id === id)
                                  ?.displayName ?? id,
                            ),
                          ),
                        })}
                      </p>
                      <CliCommandPreviewList
                        entries={preview.commands.entries}
                      />
                      <div className="flex gap-2">
                        <Button
                          disabled={disabled || !!startError}
                          onClick={() =>
                            void mutation.start(
                              taskEventDriver({
                                total: 1,
                                message: t("install.startMessage"),
                                launch: (onEvent) =>
                                  startMarketplaceInstall(
                                    scope,
                                    preview.commands.id,
                                    onEvent,
                                  ),
                              }),
                            )
                          }
                        >
                          {t("install.confirm")}
                        </Button>
                        <Button
                          variant="outline"
                          onClick={() => {
                            setPreview(null);
                            setPrepareError(null);
                            mutation.reset();
                          }}
                        >
                          {t("install.repreview")}
                        </Button>
                      </div>
                    </div>
                  )}
                </>
              ) : null}
            </>
          ) : null}
          <MutationError error={failure} />
          {failure?.code === "marketplace.cli_unavailable" ? (
            <MarketplaceCliHelp
              onReady={() => {
                setPrepareError(null);
                setPreview(null);
                mutation.reset();
              }}
            />
          ) : null}
          {running ? (
            <MutationProgress
              phase={phase}
              message={message}
              completed={completed}
              total={total}
              cancelling={cancelling}
              canCancel
              onCancel={() =>
                void mutation.cancel(t("install.cancelReason"))
              }
            />
          ) : null}
          <ActualCliCommands taskId={taskId} />
          {result ? (
            <>
              <MutationResult
                action="install"
                result={result}
                testIdPrefix="marketplace"
              />
              <Button
                variant="outline"
                onClick={close}
              >
                {t("install.backToDetail")}
              </Button>
              {result.outcome === "success" && data?.originalName ? (
                <Button onClick={() => onView(data.originalName!)}>
                  {t("install.viewInstalled")}
                </Button>
              ) : null}
            </>
          ) : null}
        </div>
      </div>
    </div>
  );
}
