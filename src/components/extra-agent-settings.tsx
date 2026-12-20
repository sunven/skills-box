import { useMemo, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Plus, Trash2 } from "lucide-react";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { AgentLogo } from "./agent-logo";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { addExtraAgent, fallbackError, removeExtraAgent, updateExtraAgent } from "../lib/api";
import { promiseDriver, useMutation } from "../lib/mutation";
import { computeAgentOptions } from "../lib/inventory-view";
import i18n from "../i18n";
import type { AppError, InventoryAgent, InventorySkill } from "../lib/types";
import { GLOBAL_SCOPE } from "../lib/types";

interface ExtraAgentSettingsProps {
  agents: InventoryAgent[];
  skills: InventorySkill[];
  warnings: string[];
  onChanged: () => void;
}

function isAbsoluteSkillsDir(trimmed: string): boolean {
  return (
    trimmed.startsWith("~/") ||
    trimmed.startsWith("~\\") ||
    trimmed.startsWith("/") ||
    /^[A-Za-z]:[\\/]/.test(trimmed)
  );
}

/**
 * Client-side mirror of the backend's project-directory rules. An empty value
 * means "unconfigured"; anything else must be relative, traversal-free and not
 * the canonical store.
 */
function validateProjectSkillsDir(raw: string): AppError | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith("/") || trimmed.startsWith("\\") || /^[A-Za-z]:/.test(trimmed)) {
    return {
      message: i18n.t("extraAgent.validation.relative", { ns: "settings" }),
      hint: i18n.t("extraAgent.validation.relativeHint", { ns: "settings" }),
      retryable: false,
    };
  }
  if (trimmed.split(/[\\/]/).includes("..")) {
    return {
      message: i18n.t("extraAgent.validation.traversal", { ns: "settings" }),
      hint: i18n.t("extraAgent.validation.traversalHint", { ns: "settings" }),
      retryable: false,
    };
  }
  const normalized = trimmed
    .split(/[\\/]/)
    .filter((part) => part && part !== ".")
    .join("/");
  if (!normalized) {
    return {
      message: i18n.t("extraAgent.validation.notRoot", { ns: "settings" }),
      hint: i18n.t("extraAgent.validation.notRootHint", { ns: "settings" }),
      retryable: false,
    };
  }
  if (normalized === ".agents/skills") {
    return {
      message: i18n.t("extraAgent.validation.notCanonical", { ns: "settings" }),
      hint: i18n.t("extraAgent.validation.notCanonicalHint", { ns: "settings" }),
      retryable: false,
    };
  }
  return null;
}

/**
 * Extra-agent management. Builtin extras are read-only; user extras can be
 * added and deleted (deletion detaches every attached skill first). The JSON
 * file stays the source of truth and can be edited by hand.
 */
export function ExtraAgentSettings({
  agents,
  skills,
  warnings,
  onChanged,
}: ExtraAgentSettingsProps) {
  const { t } = useTranslation("settings");
  const [id, setId] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [skillsDir, setSkillsDir] = useState("");
  const [projectSkillsDir, setProjectSkillsDir] = useState("");
  const [addError, setAddError] = useState<AppError | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirming, setConfirming] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [editingProjectDir, setEditingProjectDir] = useState("");
  const [editError, setEditError] = useState<AppError | null>(null);
  const addMutation = useMutation({
    action: "manage_add",
    scope: GLOBAL_SCOPE,
    onEnvironmentRecheck: onChanged,
    fallbackFailure: t("extraAgent.fallbackAdd"),
    fallbackStart: t("extraAgent.fallbackAdd"),
  });
  const removeMutation = useMutation({
    action: "manage_remove",
    scope: GLOBAL_SCOPE,
    onEnvironmentRecheck: onChanged,
    fallbackFailure: t("extraAgent.fallbackRemove"),
    fallbackStart: t("extraAgent.fallbackRemove"),
  });
  const updateMutation = useMutation({
    action: "manage_add",
    scope: GLOBAL_SCOPE,
    onEnvironmentRecheck: onChanged,
    fallbackFailure: t("extraAgent.fallbackUpdate"),
    fallbackStart: t("extraAgent.fallbackUpdate"),
  });
  const adding = addMutation.state.running;
  const removing = removeMutation.state.running;

  const extras = useMemo(
    () => agents.filter((agent) => agent.origin !== "catalog"),
    [agents],
  );
  const attachmentCounts = useMemo(
    () =>
      new Map(
        computeAgentOptions(skills, agents).map((option) => [
          option.id,
          option.count,
        ]),
      ),
    [skills, agents],
  );

  const busy = adding || removeMutation.state.running || updateMutation.state.running;

  const resetAddForm = () => {
    setId("");
    setDisplayName("");
    setSkillsDir("");
    setProjectSkillsDir("");
    setAddError(null);
  };

  const handleAdd = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const trimmedId = id.trim();
    const trimmedName = displayName.trim();
    const trimmedDir = skillsDir.trim();
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(trimmedId)) {
      setAddError({
        message: t("extraAgent.validation.id"),
        hint: t("extraAgent.validation.idHint"),
        retryable: false,
      });
      return;
    }
    if (!trimmedName) {
      setAddError(fallbackError(t("extraAgent.validation.name")));
      return;
    }
    if (!isAbsoluteSkillsDir(trimmedDir)) {
      setAddError({
        message: t("extraAgent.validation.dir"),
        hint: t("extraAgent.validation.dirHint"),
        retryable: false,
      });
      return;
    }
    const trimmedProjectDir = projectSkillsDir.trim();
    const projectDirProblem = validateProjectSkillsDir(trimmedProjectDir);
    if (projectDirProblem) {
      setAddError(projectDirProblem);
      return;
    }
    setAddError(null);
    setNotice(null);
    await addMutation.start(
      promiseDriver({
        total: 0,
        message: t("extraAgent.saving"),
        indeterminate: true,
        run: async () => {
          const added = await addExtraAgent({
            id: trimmedId,
            displayName: trimmedName,
            skillsDir: trimmedDir,
            projectSkillsDir: trimmedProjectDir || null,
          });
          setNotice(
            added.projectSkillsDir
              ? t("extraAgent.addedWithProject", {
                  name: added.displayName,
                  dir: added.skillsDir,
                  projectDir: added.projectSkillsDir,
                })
              : t("extraAgent.added", {
                  name: added.displayName,
                  dir: added.skillsDir,
                }),
          );
          resetAddForm();
          return {
            rows: [
              {
                name: added.displayName,
                status: "success" as const,
                statusKey: "row.added",
              },
            ],
          };
        },
      }),
    );
  };

  const startEditing = (agent: InventoryAgent) => {
    setEditing(agent.id);
    setEditingProjectDir(agent.projectSkillsDir ?? "");
    setEditError(null);
    setConfirming(null);
    updateMutation.reset();
  };

  const handleEditSave = async (agent: InventoryAgent) => {
    const next = editingProjectDir.trim();
    const problem = validateProjectSkillsDir(next);
    if (problem) {
      setEditError(problem);
      return;
    }
    setEditError(null);
    setNotice(null);
    await updateMutation.start(
      promiseDriver({
        total: 0,
        message: t("extraAgent.savingProjectDir"),
        indeterminate: true,
        run: async () => {
          const updated = await updateExtraAgent(agent.id, next || null);
          setNotice(
            updated.projectSkillsDir
              ? t("extraAgent.updatedProjectDir", {
                  name: updated.displayName,
                  projectDir: updated.projectSkillsDir,
                })
              : t("extraAgent.clearedProjectDir", { name: updated.displayName }),
          );
          setEditing(null);
          return {
            rows: [
              {
                name: updated.displayName,
                status: "success" as const,
                statusKey: "row.updated",
              },
            ],
          };
        },
      }),
    );
  };

  const handleDelete = async (agentId: string) => {
    setNotice(null);
    await removeMutation.start(
      promiseDriver({
        total: 0,
        message: t("extraAgent.deleting"),
        indeterminate: true,
        run: async () => {
          const result = await removeExtraAgent(agentId);
          const projectDetached = result.projects.reduce(
            (count, project) => count + project.detached.length,
            0,
          );
          const totalDetached = result.detached.length + projectDetached;
          setNotice(
            totalDetached > 0
              ? result.projects.length > 0
                ? t("extraAgent.deletedDetachedWithProjects", {
                    name: result.displayName,
                    num: totalDetached,
                    projects: result.projects.length,
                  })
                : t("extraAgent.deletedDetached", {
                    name: result.displayName,
                    num: totalDetached,
                  })
              : t("extraAgent.deleted", { name: result.displayName }),
          );
          setConfirming(null);
          return {
            rows: [
              {
                name: result.displayName,
                status: "success" as const,
                statusKey: "row.deleted",
              },
            ],
          };
        },
      }),
    );
  };

  return (
    <div data-testid="extra-agent-settings">
      {warnings.length > 0 ? (
        <div className="notice mb-3" data-tone="warning">
          <div>
            <p className="font-medium">{t("extraAgent.configWarnings")}</p>
            <ul className="mt-0.5 list-disc pl-4">
              {warnings.map((warning) => (
                <li key={warning}>{warning}</li>
              ))}
            </ul>
          </div>
        </div>
      ) : null}

      {notice ? (
        <div
          role="status"
          data-testid="manage-agents-notice"
          className="notice mb-3"
          data-tone="positive"
        >
          {notice}
        </div>
      ) : null}

      {busy ? (
        <MutationProgress
          phase={null}
          label={t("extraAgent.running")}
          message={
            adding
              ? addMutation.state.message
              : updateMutation.state.running
                ? updateMutation.state.message
                : removeMutation.state.message
          }
          completed={0}
          total={0}
          indeterminate
          cancelling={false}
        />
      ) : null}

      <section className="detail-section">
        <h3 className="detail-section-title">
          {t("extraAgent.configured")}{" "}
          <span className="count">{t("extraAgent.countBadge", { num: extras.length })}</span>
        </h3>
        {extras.length === 0 ? (
          <p className="notice mt-2.5">{t("extraAgent.empty")}</p>
        ) : (
          <ul className="mt-2.5 space-y-1.5">
            {extras.map((agent) => {
              const count = attachmentCounts.get(agent.id) ?? 0;
              const confirmingThis = confirming === agent.id;
              const editingThis = editing === agent.id;
              return (
                <li
                  key={agent.id}
                  data-testid="manage-agent-row"
                  data-agent-id={agent.id}
                  className="attach-row extra-agent-row"
                >
                  <span className="agent-token" aria-hidden="true">
                    <AgentLogo
                      agentId={agent.id}
                      agentName={agent.displayName}
                    />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
                      <span className="attach-name">
                        {agent.displayName}
                      </span>
                      <span className="attach-mode">
                        {agent.origin === "builtin" ? t("extraAgent.builtin") : t("extraAgent.custom")}
                      </span>
                      {!agent.detected ? (
                        <span className="attach-mode">{t("extraAgent.notDetected")}</span>
                      ) : (
                        <span className="text-[12px] text-muted-foreground">
                          {t("extraAgent.attachCount", { num: count })}
                        </span>
                      )}
                    </div>
                    <p className="attach-path mono" title={agent.globalSkillsDir ?? ""}>
                      {agent.globalSkillsDir ?? "—"}
                    </p>
                    <p
                      className="attach-path mono"
                      data-testid="manage-agent-project-dir"
                      title={agent.projectSkillsDir ?? ""}
                    >
                      {agent.projectSkillsDir
                        ? t("extraAgent.projectDirSet", { path: agent.projectSkillsDir })
                        : t("extraAgent.projectDirUnset")}
                    </p>
                    {editingThis ? (
                      <div className="mt-1.5 space-y-1.5">
                        <Input
                          aria-label={t("extraAgent.editDirAria", { name: agent.displayName })}
                          value={editingProjectDir}
                          disabled={busy}
                          placeholder=".acme/skills"
                          autoComplete="off"
                          spellCheck={false}
                          className="font-mono"
                          onChange={(event) =>
                            setEditingProjectDir(event.target.value)
                          }
                        />
                        <div className="flex items-center gap-1">
                          <Button
                            size="sm"
                            className="h-7 px-2 text-[12px]"
                            disabled={busy}
                            onClick={() => void handleEditSave(agent)}
                          >
                            {t("extraAgent.save")}
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 px-2 text-[12px]"
                            disabled={busy}
                            onClick={() => {
                              setEditing(null);
                              setEditError(null);
                              updateMutation.reset();
                            }}
                          >
                            {t("extraAgent.cancel")}
                          </Button>
                        </div>
                        <MutationError
                          error={
                            editError ??
                            updateMutation.state.startError ??
                            updateMutation.state.error
                          }
                          testId="manage-agents-edit-error"
                          monoDetail
                        />
                      </div>
                    ) : null}
                    {confirmingThis ? (
                      <p className="mt-1 text-[12px] text-destructive">
                        {t("extraAgent.deleteWarn", { num: count })}
                      </p>
                    ) : null}
                  </div>
                  {agent.origin === "user" && !editingThis ? (
                    <div className="extra-agent-actions ml-auto flex shrink-0 items-center gap-1">
                      {confirmingThis ? (
                        <>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 px-2 text-[12px]"
                            disabled={removing}
                            onClick={() => {
                              setConfirming(null);
                              removeMutation.reset();
                            }}
                          >
                            {t("extraAgent.cancel")}
                          </Button>
                          <Button
                            variant="destructive"
                            size="sm"
                            className="h-7 px-2 text-[12px]"
                            disabled={removing}
                            onClick={() => void handleDelete(agent.id)}
                          >
                            {removing && confirming === agent.id
                              ? t("extraAgent.deletingRow")
                              : t("extraAgent.confirmDelete")}
                          </Button>
                        </>
                      ) : (
                        <>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 px-2 text-[12px]"
                            aria-label={t("extraAgent.editAria", { name: agent.displayName })}
                            disabled={busy}
                            onClick={() => startEditing(agent)}
                          >
                            {t("extraAgent.edit")}
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="h-7 px-2 text-[12px]"
                            aria-label={t("extraAgent.deleteAria", { name: agent.displayName })}
                            disabled={busy}
                            onClick={() => {
                              setConfirming(agent.id);
                              removeMutation.reset();
                            }}
                          >
                            <Trash2 aria-hidden="true" />
                            {t("extraAgent.delete")}
                          </Button>
                        </>
                      )}
                    </div>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}

        <MutationError
          error={
            removeMutation.state.startError ??
            removeMutation.state.error
          }
          testId="manage-agents-error"
          monoDetail
        />
      </section>

      <section className="detail-section mt-4">
        <h3 className="detail-section-title">{t("extraAgent.addHeading")}</h3>
        <form className="mt-2.5 space-y-2.5" onSubmit={handleAdd}>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <label className="block">
              <span className="field-label">{t("extraAgent.idLabel")}</span>
              <Input
                value={id}
                disabled={busy}
                placeholder="acme"
                autoComplete="off"
                spellCheck={false}
                onChange={(event) => setId(event.target.value)}
              />
            </label>
            <label className="block">
              <span className="field-label">{t("extraAgent.displayNameLabel")}</span>
              <Input
                value={displayName}
                disabled={busy}
                placeholder="Acme Agent"
                autoComplete="off"
                onChange={(event) => setDisplayName(event.target.value)}
              />
            </label>
          </div>
          <label className="block">
            <span className="field-label">{t("extraAgent.skillsDirLabel")}</span>
            <Input
              value={skillsDir}
              disabled={busy}
              placeholder="~/.acme/skills"
              autoComplete="off"
              spellCheck={false}
              className="font-mono"
              onChange={(event) => setSkillsDir(event.target.value)}
            />
          </label>
          <label className="block">
            <span className="field-label">{t("extraAgent.projectDirLabel")}</span>
            <Input
              value={projectSkillsDir}
              disabled={busy}
              placeholder=".acme/skills"
              autoComplete="off"
              spellCheck={false}
              className="font-mono"
              onChange={(event) => setProjectSkillsDir(event.target.value)}
            />
          </label>
          <p className="text-[12px] text-muted-foreground">
            {t("extraAgent.projectDirHelp")}
          </p>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-[12px] text-muted-foreground">
              {t("extraAgent.detectRule")}
            </p>
            <Button type="submit" size="sm" disabled={busy}>
              <Plus aria-hidden="true" />
              {adding ? t("extraAgent.savingButton") : t("extraAgent.add")}
            </Button>
          </div>
          <MutationError
            error={
              addError ??
              addMutation.state.startError ??
              addMutation.state.error
            }
            testId="manage-agents-add-error"
            monoDetail
          />
        </form>
      </section>
    </div>
  );
}
