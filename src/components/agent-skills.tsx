import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useQueryClient } from "@tanstack/react-query";
import { useInventoryQuery } from "../hooks/use-inventory";
import { useEnvironmentQuery } from "../hooks/use-environment";
import { useCheckUpdates, useUpdateReportQuery } from "../hooks/use-updates";
import {
  applyUpdateReport,
  computeUpdateSummary,
  selectUpdateDialog,
} from "../lib/update-view";
import { joinNames } from "../i18n/format";
import type { AgentView } from "../lib/agents";
import { hidesLegacyMountTargets, withoutLegacyIds } from "../lib/agents";
import type { ScopeId, ProjectEntry, UpdateViewSkill } from "../lib/types";
import { Button } from "./ui/button";
import { BatchDialog, type BatchSelection } from "./batch-dialog";
import { InstallWizard } from "./install-wizard";
import { DetailPane } from "./detail-pane";
import { UpdateDialog } from "./update-dialog";
import { UninstallDialog } from "./uninstall-dialog";
import { ExpertPackProvider } from "./expert-pack-context";

interface Props {
  agent: AgentView;
  scope: ScopeId;
  project?: ProjectEntry;
  projects: ProjectEntry[];
  disabled: boolean;
  onCopyToGlobal: (skillId: string) => void;
}
export function AgentSkills(props: Props) {
  return (
    <>
      {props.scope !== "global" && <SkillScope {...props} />}
      <ExpertPackProvider scope="global">
        <SkillScope
          {...props}
          scope="global"
          inherited={props.scope !== "global"}
        />
      </ExpertPackProvider>
    </>
  );
}
function SkillScope({
  agent,
  scope,
  project,
  projects,
  disabled,
  onCopyToGlobal,
  inherited = false,
}: Props & { inherited?: boolean }) {
  const { t } = useTranslation("app");
  const client = useQueryClient();
  const inventory = useInventoryQuery(
    scope,
    scope === "global" || !!project?.available,
  );
  const environment = useEnvironmentQuery();
  const report = useUpdateReportQuery(scope);
  const check = useCheckUpdates(
    scope,
    scope === "global" ? undefined : project?.checkRevision,
  );
  const [showAvailable, setShowAvailable] = useState(false);
  const [install, setInstall] = useState(false);
  const [batch, setBatch] = useState<BatchSelection | null>(null);
  const [detailId, setDetailId] = useState<string>();
  const [updateId, setUpdateId] = useState<string>();
  const [uninstall, setUninstall] = useState<UpdateViewSkill | null>(null);
  const [running, setRunning] = useState(false);
  const skills = applyUpdateReport(
    inventory.data?.skills ?? [],
    report.data ?? undefined,
  );
  const belongs = (skill: UpdateViewSkill) =>
    skill.attachments.some((a) => agent.attachmentIds.includes(a.agentId));
  const visible = skills.filter((s) => showAvailable || belongs(s));
  const detail = skills.find((s) => s.id === detailId);
  const agents = inventory.data?.installTargets ?? inventory.data?.agents ?? [];
  // Idempotent guard at the call site; dialogs also filter internally. Removal
  // actions keep the legacy id so existing links remain selected by default.
  const initialAgentIds = (action?: BatchSelection["action"]) =>
    action && !hidesLegacyMountTargets(action)
      ? agent.attachmentIds
      : withoutLegacyIds(agent.attachmentIds);
  const scopeLabel =
    scope === "global"
      ? t("globalScope")
      : t("projectScope", { name: project?.displayName ?? "" });
  const blocked = disabled || running || inventory.isError;
  function batchAction(
    action: BatchSelection["action"],
    skill: UpdateViewSkill,
  ) {
    setBatch({ action, skills: [skill] });
  }
  function remove(skill: UpdateViewSkill) {
    if (
      skill.attachments.some(
        (a) =>
          agent.attachmentIds.includes(a.agentId) &&
          a.mode === "native" &&
          agents.some((agent) => agent.id === a.agentId && agent.shared),
      )
    )
      setUninstall(skill);
    else batchAction("uninstall_agents", skill);
  }
  return (
    <section
      className="agent-skill-scope"
      aria-label={t("agentSkills.scopeAria", { label: scopeLabel })}
    >
      <div className="agent-resource-toolbar">
        <h3>
          {scopeLabel}
          {inherited ? t("agentSkills.headingSource") : t("agentSkills.headingSkills")}
        </h3>
        <div className="flex flex-wrap gap-2">
          <Button
            size="sm"
            variant="ghost"
            disabled={blocked || check.isPending}
            onClick={() => check.mutate()}
          >
            {check.isPending ? t("agentSkills.checkBusy") : t("agentSkills.check")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            disabled={blocked}
            onClick={() => setShowAvailable(!showAvailable)}
          >
            {showAvailable
              ? t("agentSkills.toggleAvailable")
              : t("agentSkills.toggleAttached")}
          </Button>
          <Button
            size="sm"
            disabled={blocked || !environment.data?.cli.available}
            onClick={() => setInstall(true)}
          >
            {inherited ? t("agentSkills.installGlobal") : t("agentSkills.install")}
          </Button>
        </div>
      </div>
      {inherited && (
        <p className="notice">{t("agentSkills.inheritedNote")}</p>
      )}
      {inventory.isError && (
        <p role="alert">
          {t("agentSkills.readError", { label: scopeLabel })}
          <Button variant="ghost" onClick={() => void inventory.refetch()}>
            {t("agentSkills.retry")}
          </Button>
        </p>
      )}
      {inventory.isPending && <p role="status">{t("agentSkills.loading")}</p>}
      {check.error && <p role="alert">{check.error.message}</p>}
      {visible.map((skill) => {
        const attached = belongs(skill);
        const attachments = skill.attachments.filter((a) =>
          agent.attachmentIds.includes(a.agentId),
        );
        const shared = attachments.some(
          (a) =>
            a.mode === "native" &&
            agents.some((agent) => agent.id === a.agentId && agent.shared),
        );
        return (
          <article className="agent-resource" key={skill.id}>
            <div className="min-w-0">
              <button
                className="agent-resource-name"
                onClick={() => setDetailId(skill.id)}
              >
                {skill.name}
              </button>
              {skill.description && <p>{skill.description}</p>}
              {attachments.map((a) => (
                <p className="mono break-all" key={`${a.agentId}:${a.path}`}>
                  {a.path}
                </p>
              ))}
              {shared && (
                <p>
                  {t("agentSkills.sharedNote", {
                    names: joinNames(
                      skill.attachments.map((a) => a.agentName),
                    ),
                  })}
                </p>
              )}
              {skill.management === "managed" &&
                skill.attachments.length > 1 && (
                  <p>
                    {t("agentSkills.multiNote", {
                      names: joinNames(
                        skill.attachments.map((a) => a.agentName),
                      ),
                    })}
                  </p>
                )}
            </div>
            <div className="agent-resource-actions">
              {!attached && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={blocked}
                  onClick={() => batchAction("attach", skill)}
                >
                  {t("agentSkills.attachTo", { name: agent.displayName })}
                </Button>
              )}
              {inherited && attached && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={blocked}
                  onClick={() => batchAction("copy_to_project", skill)}
                >
                  {t("agentSkills.copyToProject")}
                </Button>
              )}
              {skill.management === "managed" && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={blocked}
                  onClick={() => setUpdateId(skill.name)}
                >
                  {inherited ? t("agentSkills.updateGlobal") : t("agentSkills.update")}
                </Button>
              )}
              {attached && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={blocked}
                  onClick={() => remove(skill)}
                >
                  {shared
                    ? t("agentSkills.uninstallAll")
                    : t("agentSkills.removeFrom", { name: agent.displayName })}
                </Button>
              )}
            </div>
          </article>
        );
      })}
      {!inventory.isPending && visible.length === 0 && (
        <p className="empty-state">
          {t("agentSkills.empty", { name: agent.displayName })}
        </p>
      )}
      {detail && (
        <div className="agent-skill-detail">
          <DetailPane
            scope={scope}
            skill={detail}
            agents={agents}
            actionsDisabled={blocked}
            onClose={() => setDetailId(undefined)}
            onCheckUpdates={(ids) => check.mutate(ids)}
            checkingUpdates={check.isPending}
            onUpdate={() => setUpdateId(detail.name)}
            onUninstall={() => remove(detail)}
            onCopyToGlobal={onCopyToGlobal}
          />
        </div>
      )}
      {batch && (
        <BatchDialog
          selection={batch}
          scope={scope}
          scopeLabel={scopeLabel}
          agents={agents}
          projects={projects}
          initialAgentIds={initialAgentIds(batch?.action)}
          initialProjectRoot={inherited ? project?.root : undefined}
          disabled={disabled}
          onRunningChange={setRunning}
          onCompleted={() => {
            void client.invalidateQueries({ queryKey: ["inventory"] });
          }}
          onClose={() => setBatch(null)}
        />
      )}
      {updateId && (
        <UpdateDialog
          open
          scope={scope}
          view={selectUpdateDialog({
            mode: "single",
            skills,
            agents,
            summary: computeUpdateSummary(skills),
            singleName: updateId,
          })}
          onClose={() => setUpdateId(undefined)}
        />
      )}
      <UninstallDialog
        open={!!uninstall}
        scope={scope}
        scopeLabel={scopeLabel}
        skill={uninstall}
        onClose={() => setUninstall(null)}
      />
      <InstallWizard
        open={install}
        scope={scope}
        project={scope === "global" ? null : project}
        projects={projects}
        inventorySkills={inventory.data?.skills ?? []}
        agents={agents}
        installTargets={agents}
        initialAgentIds={initialAgentIds()}
        onClose={() => setInstall(false)}
      />
    </section>
  );
}
