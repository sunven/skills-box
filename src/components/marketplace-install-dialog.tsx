import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { prepareMarketplaceInstall, startMarketplaceInstall } from "../lib/api";
import {
  findInstalledSkill,
  marketplaceAddress,
  marketplaceKey,
  type MarketplaceCoordinate,
  type MarketplaceDetail,
  type MarketplacePreview,
} from "../lib/marketplace";
import type { InventorySnapshot, ScopeId } from "../lib/types";
import { taskEventDriver } from "../lib/mutation";
import { Button } from "./ui/button";
import { MutationError } from "./mutation/mutation-error";
import { MutationResult } from "./mutation/mutation-result";
import { CliCommandPreviewList } from "./cli-command-display";
import {
  formatTargetNames,
  InstallAgentTargets,
  PreparedInstallShell,
  usePreparedInstall,
} from "./prepared-install-dialog";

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
  const queryClient = useQueryClient();
  const flow = usePreparedInstall<MarketplacePreview>({
    scope,
    fallbackFailure: t("install.fallbackFailure"),
    fallbackStart: t("install.fallbackStart"),
    fallbackPrepare: t("install.prepareError"),
    onClose,
  });
  const { running, result, startError } = flow.mutation.state;
  const data = flow.preview?.detail ?? initialDetail;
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

  return (
    <PreparedInstallShell
      titleId="marketplace-install-title"
      title={t("install.title", { name: data.name })}
      subtitle={t("install.sub", {
        address: marketplaceAddress(coordinate),
        scope: scopeLabel,
      })}
      closeAriaLabel={t("install.closeAria")}
      cancelReason={t("install.cancelReason")}
      showCliHelp
      showActualCommands
      flow={flow}
      resultFooter={
        result ? (
          <>
            <MutationResult
              action="install"
              result={result}
              testIdPrefix="marketplace"
            />
            <Button variant="outline" onClick={flow.close}>
              {t("install.backToDetail")}
            </Button>
            {result.outcome === "success" && data?.originalName ? (
              <Button onClick={() => onView(data.originalName!)}>
                {t("install.viewInstalled")}
              </Button>
            ) : null}
          </>
        ) : null
      }
    >
      {data ? (
        <>
          <div className="panel-well space-y-2">
            <p>
              {t("install.publisher", {
                name: data.publisher || coordinate.namespace,
              })}
            </p>
            <p>
              {t("install.nameVersion", {
                name: data.originalName ?? t("install.nameFallback"),
                version: data.version,
              })}
            </p>
            <p>{t("install.installTo", { scope: scopeLabel })}</p>
          </div>
          <MutationError error={data.installError} />
          {installed && !result ? (
            <Button
              onClick={() => {
                flow.close();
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
              <InstallAgentTargets
                targets={snapshot?.installTargets}
                scope={scope}
                selected={flow.agents}
                onChange={flow.setAgents}
                disabled={flow.preparing || !!flow.preview || disabled}
                legend={t("install.selectAgents", { scope: scopeLabel })}
                sharedSuffix={t("install.sharedSuffix")}
              />
              {!flow.preview ? (
                <Button
                  disabled={flow.preparing || disabled || flow.agents.length === 0}
                  onClick={() =>
                    void flow.prepare(
                      () =>
                        prepareMarketplaceInstall(scope, coordinate, flow.agents),
                      (prepared) =>
                        queryClient.setQueryData(
                          ["marketplace", "detail", marketplaceKey(coordinate)],
                          prepared.detail,
                        ),
                    )
                  }
                >
                  {flow.preparing ? t("install.preparing") : t("install.preview")}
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
                      names: formatTargetNames(
                        snapshot?.installTargets,
                        flow.agents,
                      ),
                    })}
                  </p>
                  <CliCommandPreviewList
                    entries={flow.preview.commands.entries}
                  />
                  <div className="flex gap-2">
                    <Button
                      disabled={disabled || !!startError}
                      onClick={() => {
                        const previewId = flow.preview!.commands.id;
                        void flow.mutation.start(
                          taskEventDriver({
                            total: 1,
                            message: t("install.startMessage"),
                            launch: (onEvent) =>
                              startMarketplaceInstall(scope, previewId, onEvent),
                          }),
                        );
                      }}
                    >
                      {t("install.confirm")}
                    </Button>
                    <Button variant="outline" onClick={flow.resetPreview}>
                      {t("install.repreview")}
                    </Button>
                  </div>
                </div>
              )}
            </>
          ) : null}
        </>
      ) : null}
    </PreparedInstallShell>
  );
}
