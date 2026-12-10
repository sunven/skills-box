import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import {
  asAppError,
  fallbackError,
  prepareClawhubInstall,
  startClawhubInstall,
} from "../lib/api";
import {
  clawhubAddress,
  type ClawHubCoordinate,
  type ClawHubInstallPreview,
  type ClawHubNativeDetail,
} from "../lib/clawhub";
import type { AppError, InventorySnapshot, ScopeId } from "../lib/types";
import { useMutation, taskEventDriver } from "../lib/mutation";
import { useModalFocus } from "../hooks/use-modal-focus";
import { joinNames } from "../i18n/format";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { CliCommandPreviewList } from "./cli-command-display";
import { OfficialLink } from "./official-link";

export function ClawHubInstallDialog({
  coordinate,
  detail,
  scope,
  scopeLabel,
  snapshot,
  disabled,
  onClose,
  onView,
}: {
  coordinate: ClawHubCoordinate;
  detail: ClawHubNativeDetail;
  scope: ScopeId;
  scopeLabel: string;
  snapshot?: InventorySnapshot;
  disabled: boolean;
  onClose: () => void;
  onView: (name: string) => void;
}) {
  const { t } = useTranslation("marketplace");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const [agents, setAgents] = useState<string[]>([]);
  const [preview, setPreview] = useState<ClawHubInstallPreview | null>(null);
  const [preparing, setPreparing] = useState(false);
  const [prepareError, setPrepareError] = useState<AppError | null>(null);
  const mutation = useMutation({
    action: "install",
    scope,
    fallbackFailure: t("clawhub.install.fallbackFailure"),
    fallbackStart: t("clawhub.install.fallbackStart"),
  });
  const {
    running,
    result,
    startError,
    error,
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
  const name = preview?.name ?? detail.name ?? coordinate.slug;
  const referenceLabel =
    preview?.referenceLabel ??
    (detail.latestVersion
      ? `v${detail.latestVersion}`
      : detail.resolvedReference
        ? `${detail.resolvedReference.repo}@${detail.resolvedReference.commit}:${detail.resolvedReference.path}`
        : t("clawhub.install.referenceMissing"));
  const canonicalUrl = preview?.canonicalUrl ?? detail.canonicalUrl;
  async function prepare() {
    setPreparing(true);
    setPrepareError(null);
    setPreview(null);
    mutation.reset();
    try {
      setPreview(await prepareClawhubInstall(scope, coordinate, agents));
    } catch (failure) {
      setPrepareError(
        asAppError(failure) ?? fallbackError(t("clawhub.install.prepareError")),
      );
    } finally {
      setPreparing(false);
    }
  }
  const failure = prepareError ?? startError ?? error;
  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) close();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="clawhub-install-title"
        className="modal-panel max-w-3xl"
      >
        <div className="modal-head">
          <div>
            <h2 id="clawhub-install-title" className="modal-title">
              {t("clawhub.install.title", { name })}
            </h2>
            <p className="modal-sub">
              {t("clawhub.install.sub", {
                address: clawhubAddress(coordinate),
                scope: scopeLabel,
              })}
            </p>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("clawhub.install.closeAria")}
            disabled={preparing || !mutation.canClose()}
            onClick={close}
          >
            <X />
          </Button>
        </div>
        <div className="modal-body space-y-4">
          <div className="panel-well space-y-2">
            <p>{t("clawhub.install.sourceLine", { address: clawhubAddress(coordinate) })}</p>
            <p>
              {t("clawhub.install.nameRefLine", { name, ref: referenceLabel })}
            </p>
            <p>{t("clawhub.install.installTo", { scope: scopeLabel })}</p>
            <p>
              {t("clawhub.install.downloadNote")}
            </p>
            <OfficialLink url={canonicalUrl} label={t("clawhub.install.pageLink")} />
          </div>
          {!running && !result ? (
            <>
              <fieldset disabled={preparing || !!preview || disabled}>
                <legend className="font-medium mb-2">
                  {t("clawhub.install.selectAgents", { scope: scopeLabel })}
                </legend>
                <div className="flex flex-wrap gap-4">
                  {snapshot?.installTargets.map((agent) => (
                    <label key={agent.id} className="flex gap-2 items-center">
                      <input
                        type="checkbox"
                        disabled={!agent.detected && scope === "global"}
                        checked={agents.includes(agent.id)}
                        onChange={(event) =>
                          setAgents((old) =>
                            event.target.checked
                              ? [...old, agent.id]
                              : old.filter((id) => id !== agent.id),
                          )
                        }
                      />
                      {agent.displayName}
                      {agent.shared ? t("clawhub.install.sharedSuffix") : ""}
                    </label>
                  ))}
                </div>
              </fieldset>
              {!preview ? (
                <Button
                  disabled={preparing || disabled || agents.length === 0}
                  onClick={() => void prepare()}
                >
                  {preparing ? t("clawhub.install.preparing") : t("clawhub.install.preview")}
                </Button>
              ) : (
                <div className="panel-well space-y-3">
                  <p>
                    {t("clawhub.install.confirmLine", {
                      name: preview.name,
                      ref: preview.referenceLabel,
                      scope: scopeLabel,
                    })}
                  </p>
                  <p className="text-sm">
                    {t("clawhub.install.attachmentsLabel", {
                      names: joinNames(
                        agents.map(
                          (id) =>
                            snapshot?.installTargets.find((agent) => agent.id === id)
                              ?.displayName ?? id,
                        ),
                      ),
                    })}
                  </p>
                  <CliCommandPreviewList entries={preview.commands.entries} />
                  <div className="flex gap-2">
                    <Button
                      disabled={disabled || !!startError}
                      onClick={() =>
                        void mutation.start(
                          taskEventDriver({
                            total: 1,
                            message: t("clawhub.install.startMessage"),
                            launch: (onEvent) =>
                              startClawhubInstall(
                                scope,
                                preview.commands.id,
                                onEvent,
                              ),
                          }),
                        )
                      }
                    >
                      {t("clawhub.install.confirm")}
                    </Button>
                    <Button
                      variant="outline"
                      onClick={() => {
                        setPreview(null);
                        setPrepareError(null);
                        mutation.reset();
                      }}
                    >
                      {t("clawhub.install.repreview")}
                    </Button>
                  </div>
                </div>
              )}
            </>
          ) : null}
          <MutationError error={failure} />
          {running ? (
            <MutationProgress
              phase={phase}
              message={message}
              completed={completed}
              total={total}
              cancelling={cancelling}
              canCancel
              onCancel={() =>
                void mutation.cancel(t("clawhub.install.cancelReason"))
              }
            />
          ) : null}
          {result ? (
            <>
              <MutationResult
                action="install"
                result={result}
                testIdPrefix="clawhub"
              />
              <Button variant="outline" onClick={close}>
                {t("clawhub.install.backToDetail")}
              </Button>
              {result.outcome === "success" ? (
                <Button onClick={() => onView(name)}>{t("clawhub.install.viewInstalled")}</Button>
              ) : null}
            </>
          ) : null}
        </div>
      </div>
    </div>
  );
}
