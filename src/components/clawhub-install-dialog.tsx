import { useTranslation } from "react-i18next";
import { prepareClawhubInstall, startClawhubInstall } from "../lib/api";
import {
  clawhubAddress,
  type ClawHubCoordinate,
  type ClawHubInstallPreview,
  type ClawHubNativeDetail,
} from "../lib/clawhub";
import type { InventorySnapshot, ScopeId } from "../lib/types";
import { taskEventDriver } from "../lib/mutation";
import { Button } from "./ui/button";
import { MutationResult } from "./mutation/mutation-result";
import { CliCommandPreviewList } from "./cli-command-display";
import { OfficialLink } from "./official-link";
import {
  formatTargetNames,
  InstallAgentTargets,
  PreparedInstallShell,
  usePreparedInstall,
} from "./prepared-install-dialog";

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
  const flow = usePreparedInstall<ClawHubInstallPreview>({
    scope,
    fallbackFailure: t("clawhub.install.fallbackFailure"),
    fallbackStart: t("clawhub.install.fallbackStart"),
    fallbackPrepare: t("clawhub.install.prepareError"),
    onClose,
  });
  const { running, result, startError } = flow.mutation.state;
  const name = flow.preview?.name ?? detail.name ?? coordinate.slug;
  const referenceLabel =
    flow.preview?.referenceLabel ??
    (detail.latestVersion
      ? `v${detail.latestVersion}`
      : detail.resolvedReference
        ? `${detail.resolvedReference.repo}@${detail.resolvedReference.commit}:${detail.resolvedReference.path}`
        : t("clawhub.install.referenceMissing"));
  const canonicalUrl = flow.preview?.canonicalUrl ?? detail.canonicalUrl;

  return (
    <PreparedInstallShell
      titleId="clawhub-install-title"
      title={t("clawhub.install.title", { name })}
      subtitle={t("clawhub.install.sub", {
        address: clawhubAddress(coordinate),
        scope: scopeLabel,
      })}
      closeAriaLabel={t("clawhub.install.closeAria")}
      cancelReason={t("clawhub.install.cancelReason")}
      flow={flow}
      resultFooter={
        result ? (
          <>
            <MutationResult
              action="install"
              result={result}
              testIdPrefix="clawhub"
            />
            <Button variant="outline" onClick={flow.close}>
              {t("clawhub.install.backToDetail")}
            </Button>
            {result.outcome === "success" ? (
              <Button onClick={() => onView(name)}>
                {t("clawhub.install.viewInstalled")}
              </Button>
            ) : null}
          </>
        ) : null
      }
    >
      <div className="panel-well space-y-2">
        <p>
          {t("clawhub.install.sourceLine", {
            address: clawhubAddress(coordinate),
          })}
        </p>
        <p>{t("clawhub.install.nameRefLine", { name, ref: referenceLabel })}</p>
        <p>{t("clawhub.install.installTo", { scope: scopeLabel })}</p>
        <p>{t("clawhub.install.downloadNote")}</p>
        <OfficialLink
          url={canonicalUrl}
          label={t("clawhub.install.pageLink")}
        />
      </div>
      {!running && !result ? (
        <>
          <InstallAgentTargets
            targets={snapshot?.installTargets}
            scope={scope}
            selected={flow.agents}
            onChange={flow.setAgents}
            disabled={flow.preparing || !!flow.preview || disabled}
            legend={t("clawhub.install.selectAgents", { scope: scopeLabel })}
            sharedSuffix={t("clawhub.install.sharedSuffix")}
          />
          {!flow.preview ? (
            <Button
              disabled={flow.preparing || disabled || flow.agents.length === 0}
              onClick={() =>
                void flow.prepare(() =>
                  prepareClawhubInstall(scope, coordinate, flow.agents),
                )
              }
            >
              {flow.preparing
                ? t("clawhub.install.preparing")
                : t("clawhub.install.preview")}
            </Button>
          ) : (
            <div className="panel-well space-y-3">
              <p>
                {t("clawhub.install.confirmLine", {
                  name: flow.preview.name,
                  ref: flow.preview.referenceLabel,
                  scope: scopeLabel,
                })}
              </p>
              <p className="text-sm">
                {t("clawhub.install.attachmentsLabel", {
                  names: formatTargetNames(
                    snapshot?.installTargets,
                    flow.agents,
                  ),
                })}
              </p>
              <CliCommandPreviewList entries={flow.preview.commands.entries} />
              <div className="flex gap-2">
                <Button
                  disabled={disabled || !!startError}
                  onClick={() => {
                    const previewId = flow.preview!.commands.id;
                    void flow.mutation.start(
                      taskEventDriver({
                        total: 1,
                        message: t("clawhub.install.startMessage"),
                        launch: (onEvent) =>
                          startClawhubInstall(scope, previewId, onEvent),
                      }),
                    );
                  }}
                >
                  {t("clawhub.install.confirm")}
                </Button>
                <Button variant="outline" onClick={flow.resetPreview}>
                  {t("clawhub.install.repreview")}
                </Button>
              </div>
            </div>
          )}
        </>
      ) : null}
    </PreparedInstallShell>
  );
}
