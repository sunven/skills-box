import { useState } from "react";
import { useTranslation } from "react-i18next";
import { preparePackInstall, startPackInstall } from "../lib/api";
import type { PackPreview, LocalPack } from "../lib/expert-packs";
import type { InventorySnapshot, ScopeId } from "../lib/types";
import { taskEventDriver } from "../lib/mutation";
import { Button } from "./ui/button";
import { MutationResult } from "./mutation/mutation-result";
import { CliCommandPreviewList } from "./cli-command-display";
import {
  formatTargetNames,
  InstallAgentTargets,
  PreparedInstallShell,
  usePreparedInstall,
} from "./prepared-install-dialog";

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
  const flow = usePreparedInstall<PackPreview>({
    scope,
    initialAgents: local?.snapshot.agents ?? [],
    fallbackFailure: t("installDialog.fallbackFailure"),
    fallbackStart: t("installDialog.fallbackStart"),
    fallbackPrepare: t("installDialog.prepareError"),
    onClose,
  });
  const { running, result, startError } = flow.mutation.state;
  const agentNames = (ids: string[]) =>
    formatTargetNames(inventory?.installTargets, ids);

  return (
    <PreparedInstallShell
      titleId="pack-install-title"
      title={t("installDialog.title", {
        action: local ? t("install.topUp") : t("install.pack"),
        name: title,
      })}
      subtitle={t("installDialog.sub", { scope: scopeLabel })}
      closeAriaLabel={t("installDialog.closeAria")}
      cancelReason={t("installDialog.cancelReason")}
      showCliHelp
      showActualCommands
      flow={flow}
      resultFooter={
        result ? (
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
            <p className="text-sm">{t("installDialog.resultNote")}</p>
            <Button variant="outline" onClick={flow.close}>
              {t("installDialog.backToPack")}
            </Button>
          </>
        ) : null
      }
    >
      {!running && !result && (
        <>
          {local ? (
            <p className="notice">
              {t("installDialog.localNote", { names: agentNames(flow.agents) })}
            </p>
          ) : (
            <InstallAgentTargets
              targets={inventory?.installTargets}
              scope={scope}
              selected={flow.agents}
              onChange={flow.setAgents}
              disabled={flow.preparing || !!flow.preview || disabled}
              legend={t("installDialog.selectAgents")}
              sharedSuffix={t("installDialog.sharedSuffix")}
            />
          )}
          {!flow.preview ? (
            <Button
              disabled={flow.preparing || disabled || !flow.agents.length}
              onClick={() =>
                void flow.prepare(() =>
                  preparePackInstall(scope, slug, flow.agents),
                )
              }
            >
              {flow.preparing
                ? t("installDialog.preparing")
                : t("installDialog.preview")}
            </Button>
          ) : (
            <>
              <p>
                {t("installDialog.targetsLine", {
                  scope: scopeLabel,
                  names: agentNames(flow.preview.snapshot.agents),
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
                    {flow.preview.items.map((item) => {
                      const member = flow.preview!.snapshot.members.find(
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
                              <small>{agentNames(item.missingAgents)}</small>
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
                    name: flow.preview.snapshot.workflowName,
                  })}
                </summary>
                <p className="text-sm text-muted-foreground">
                  {t("installDialog.workflowNote")}
                </p>
                <pre className="pack-document">
                  {flow.preview.snapshot.installedWorkflow}
                </pre>
              </details>
              <details>
                <summary>{t("installDialog.originalWorkflowLabel")}</summary>
                <pre className="pack-document">
                  {flow.preview.snapshot.originalWorkflow}
                </pre>
              </details>
              <CliCommandPreviewList entries={flow.preview.commands.entries} />
              <div className="flex gap-2">
                <Button
                  disabled={disabled || !!startError}
                  onClick={() => {
                    const current = flow.preview!;
                    void flow.mutation.start(
                      taskEventDriver({
                        total: current.items.length,
                        message: t("installDialog.startMessage"),
                        launch: (onEvent) =>
                          startPackInstall(
                            scope,
                            current.commands.id,
                            onEvent,
                          ),
                      }),
                    );
                  }}
                >
                  {t("installDialog.confirm")}
                </Button>
                <Button variant="outline" onClick={flow.resetPreview}>
                  {t("installDialog.repreview")}
                </Button>
              </div>
            </>
          )}
        </>
      )}
    </PreparedInstallShell>
  );
}
