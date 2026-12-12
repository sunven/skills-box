import type { DiscoveryInstallSeed } from "../lib/discovery";
import type { MarketplaceInstallSeed } from "../lib/skills-sh";
import { useCliCommandPreview } from "../hooks/use-cli-commands";
import { ActualCliCommands, CliPreviewHelp, CliPreviewStatus, CliRetryControl } from "./cli-command-display";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, Check, PackageOpen, X } from "lucide-react";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { MutationError } from "./mutation/mutation-error";
import { MutationProgress } from "./mutation/mutation-progress";
import { MutationResult } from "./mutation/mutation-result";
import { useModalFocus } from "../hooks/use-modal-focus";
import {
  fallbackError,
  invalidateDiscoverySource,
  startInstall,
  startPreview,
  openExternalUrl,
} from "../lib/api";
import type {
  DetectedAgent,
  InventoryAgent,
  InventorySkill,
  PreviewSkill,
  PreviewSummary,
  ProjectEntry,
  ScopeId,
  TaskEvent,
} from "../lib/types";
import { GLOBAL_SCOPE } from "../lib/types";
import { withoutLegacyTargets } from "../lib/agents";
import { projectCanonicalPath, projectScope } from "../lib/scope";
import { taskEventDriver, useMutation } from "../lib/mutation";
import { readInstallSourceHistory, rememberInstallSource } from "../lib/install-source-history";

interface InstallWizardProps {
  open: boolean;
  seed?: DiscoveryInstallSeed | MarketplaceInstallSeed | null;
  scope: ScopeId;
  /** Active project for project scope; null for global. */
  project?: ProjectEntry | null;
  /** Registered projects for the compact scope shortcut. */
  projects?: ProjectEntry[];
  inventorySkills: InventorySkill[];
  /** Globally detected catalog agents plus extras (global target set). */
  agents: DetectedAgent[];
  initialAgentIds?: string[];
  /** Explicit scope target set (project scope); missing dirs stay listed. */
  installTargets?: InventoryAgent[];
  /** Switch the app's active scope; the wizard resets to step 1. */
  onSelectScope?: (scope: ScopeId) => void;
  onClose: () => void;
}

type Step = 1 | 2 | 3 | 4 | 5;

const STEP_TITLE_KEYS = [
  "step.source",
  "step.skill",
  "step.agent",
  "step.confirm",
  "step.execute",
] as const;

type SeedIssueKey =
  | "seedIssue.marketMissing"
  | "seedIssue.discoveryMissing"
  | "seedIssue.discoveryInvalidatedFailed";

/** Minimal agent row shared by the global and project target sets. */
interface WizardAgent {
  id: string;
  displayName: string;
  universal: boolean;
  shared: boolean;
  globalSkillsDir: string | null;
}

interface AgentCount {
  managed: number;
  unmanaged: number;
}

function parseManualNames(input: string): string[] {
  const names = input
    .split(/[\s,，、;；]+/)
    .map((name) => name.trim())
    .filter(Boolean);
  return Array.from(new Set(names));
}

function managementKey(management: InventorySkill["management"]) {
  switch (management) {
    case "managed":
      return "management.managed" as const;
    case "copy_only":
      return "management.copyOnly" as const;
    case "unmanaged":
      return "management.unmanaged" as const;
  }
}

function conflictKey(skill: PreviewSkill) {
  if (!skill.conflict) return "management.installed" as const;
  return skill.conflict.management === "unmanaged"
    ? ("management.unmanaged" as const)
    : ("management.installed" as const);
}

function countAgentSkills(skills: InventorySkill[]): Map<string, AgentCount> {
  const counts = new Map<string, AgentCount>();
  for (const skill of skills) {
    for (const attachment of skill.attachments) {
      const current = counts.get(attachment.agentId) ?? {
        managed: 0,
        unmanaged: 0,
      };
      if (skill.management === "unmanaged") current.unmanaged += 1;
      else current.managed += 1;
      counts.set(attachment.agentId, current);
    }
  }
  return counts;
}

function defaultAgentSelection(
  agents: WizardAgent[],
  skills: InventorySkill[],
): Set<string> {
  const withManaged = new Set<string>();
  for (const skill of skills) {
    if (skill.management === "unmanaged") continue;
    for (const attachment of skill.attachments) {
      withManaged.add(attachment.agentId);
    }
  }
  return new Set(
    agents
      .filter((agent) => !agent.universal && withManaged.has(agent.id))
      .map((agent) => agent.id),
  );
}

export function InstallWizard({
  open,
  seed = null,
  scope,
  project = null,
  projects = [],
  inventorySkills,
  agents,
  initialAgentIds,
  installTargets = [],
  onSelectScope,
  onClose,
}: InstallWizardProps) {
  const { t } = useTranslation("install");
  const panelRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);
  const agentsTouchedRef = useRef(false);
  const lastInstallRef = useRef<string[] | null>(null);

  const seedRef = useRef(seed);
  const marketplaceSeed = seed && "origin" in seed ? seed : null;
  seedRef.current = seed;
  const [seedIssue, setSeedIssue] = useState<SeedIssueKey | null>(null);
  const [step, setStep] = useState<Step>(1);
  const [sourceInput, setSourceInput] = useState("");
  // Each distinct value would otherwise mint a preview IPC call and a cache
  // entry that is never evicted, so the command preview waits for a pause.
  const [debouncedSource, setDebouncedSource] = useState("");
  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSource(sourceInput), 300);
    return () => clearTimeout(timer);
  }, [sourceInput]);
  const [sourceHistory, setSourceHistory] = useState(readInstallSourceHistory);
  const previewSourceRef = useRef<string | null>(null);
  const [preview, setPreview] = useState<PreviewSummary | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [skillSearch, setSkillSearch] = useState("");
  const [manualInput, setManualInput] = useState("");
  const [selectedAgents, setSelectedAgents] = useState<Set<string>>(new Set());
  const retryAttemptRef = useRef(false);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  // Preview is read-only; only its completed summary drives the wizard steps.
  const handlePreviewEvent = useCallback((event: TaskEvent) => {
    if (event.phase === "completed") {
      const resultPreview = event.result?.preview ?? null;
      const source = previewSourceRef.current;
      previewSourceRef.current = null;
      if (source && event.result?.overall === "success" && resultPreview && !resultPreview.parseFailed) {
        setSourceHistory(rememberInstallSource(source));
      }
      setPreview(resultPreview);
      setSeedIssue(null);
      const intent = seedRef.current;
      if (intent && resultPreview) {
        const matches = resultPreview.skills.filter((s) => s.name.toLowerCase() === intent.name.toLowerCase());
        if (resultPreview.parseFailed || matches.length !== 1 || resultPreview.noSkills) {
          setSelected(new Set());
          setSeedIssue("origin" in intent
            ? "seedIssue.marketMissing"
            : "seedIssue.discoveryMissing");
          setStep(2);
          if (!("origin" in intent)) void invalidateDiscoverySource(intent.source).catch(() => {
            setSeedIssue("seedIssue.discoveryInvalidatedFailed");
          });
          return;
        }
        setSelected(new Set(matches[0].conflict ? [] : [matches[0].name]));
        setStep(("origin" in intent || resultPreview.skills.length === 1) && !matches[0].conflict ? 3 : 2);
        return;
      }
      if (resultPreview) {
        const installable = resultPreview.skills.filter(
          (skill) => !skill.conflict,
        );
        setSelected(new Set(installable.map((skill) => skill.name)));
        if (
          !resultPreview.parseFailed &&
          resultPreview.skills.length === 1 &&
          installable.length === 1
        ) {
          setStep(3);
        } else {
          setStep(2);
        }
      } else {
        setStep(2);
      }
      return;
    }
    if (event.phase === "failed") {
      previewSourceRef.current = null;
      setStep(1);
      return;
    }
    if (event.phase === "cancelled") {
      previewSourceRef.current = null;
      setStep(1);
    }
  }, []);

  const previewMutation = useMutation({
    action: "preview",
    scope,
    fallbackFailure: t("fallback.previewFailed"),
    fallbackStart: t("fallback.previewStartFailed"),
    onEvent: handlePreviewEvent,
  });
  const installMutation = useMutation({
    action: "install",
    scope,
    fallbackFailure: t("fallback.installFailed"),
    fallbackStart: t("fallback.installStartFailed"),
  });

  const previewState = previewMutation.state;
  const installState = installMutation.state;
  const previewRunning = previewState.running;
  const installRunning = installState.running;
  const previewPhase = previewState.phase;
  const installPhase = installState.phase;
  const previewCancelling = previewState.cancelling;
  const installCancelling = installState.cancelling;
  const installResult = installState.result;
  const installCancelled = installPhase === "cancelled";
  const cancelledNotice = previewPhase === "cancelled";

  const projectMode = scope !== GLOBAL_SCOPE;
  const canonicalPath = projectMode
      ? project
        ? projectCanonicalPath(project.root)
        : t("canonicalPlaceholder")
      : "~/.agents/skills";
  // The project target set comes from the scoped snapshot and includes
  // configured extras whose project directory does not exist yet.
  // Installing is always a new mount: never offer the pre-canonical Codex
  // directory, even when it still holds links that remain visible elsewhere.
  const targetAgents = useMemo<WizardAgent[]>(
    () => withoutLegacyTargets(
      projectMode
        ? installTargets.map((agent) => ({
            id: agent.id,
            displayName: agent.displayName,
            universal: agent.universal,
            shared: agent.shared,
            globalSkillsDir: agent.globalSkillsDir,
          }))
        : agents.map((agent) => ({
            id: agent.id,
            displayName: agent.displayName,
            universal: agent.universal,
            shared: false,
            globalSkillsDir: agent.globalSkillsDir,
          })),
    ),
    [agents, installTargets, projectMode],
  );
  const targetScopeLabel = projectMode
    ? t("targetScope.project", {
        name: project?.displayName ?? t("unnamedProject"),
      })
    : t("global");

  // Compute agent defaults when the step is first shown. Recompute if the
  // inventory arrives late, but never overwrite an explicit user choice.
  // Project installs default to no agent: canonical is always written and
  // every project mount is an explicit choice.
  useEffect(() => {
    if (!open || step !== 3 || agentsTouchedRef.current) return;
    setSelectedAgents(
      initialAgentIds ? new Set(initialAgentIds.filter((id) => targetAgents.some((a) => a.id === id))) : projectMode ? new Set() : defaultAgentSelection(targetAgents, inventorySkills),
    );
  }, [open, step, projectMode, targetAgents, inventorySkills, initialAgentIds]);

  const closeWizard = useCallback(() => {
    if (installMutation.requestClose([previewMutation])) onCloseRef.current();
  }, [installMutation.requestClose, previewMutation]);

  const resetPreviewSelection = useCallback(() => {
    installMutation.reset();
    previewSourceRef.current = null;
    setPreview(null);
    setSelected(new Set());
    setSkillSearch("");
    setSelectedAgents(new Set());
    lastInstallRef.current = null;
    agentsTouchedRef.current = false;
    setManualInput("");
    setSeedIssue(null);
    setStep(1);
  }, [installMutation.reset]);

  useEffect(() => {
    if (!open) return;
    previewMutation.reset();
    resetPreviewSelection();
    setSourceInput(seed?.source ?? "");
    if (seed) {
      void previewMutation.start(taskEventDriver({ total: 1, message: t("origin" in seed ? "progress.seedMarket" : "progress.seedDiscovery"),
        launch: (onEvent) => startPreview(seed.source, onEvent, scope) }));
    }
  }, [open, scope, seed?.source, seed?.name, resetPreviewSelection, previewMutation.reset, previewMutation.start]);

  useModalFocus({
    open,
    panelRef,
    initialFocusRef: closeRef,
    onClose: closeWizard,
  });

  const manualNames = useMemo(() => parseManualNames(manualInput), [manualInput]);
  const inventoryByName = useMemo(() => {
    const map = new Map<string, InventorySkill>();
    for (const skill of inventorySkills) map.set(skill.name, skill);
    return map;
  }, [inventorySkills]);
  const manualConflicts = useMemo(
    () =>
      manualNames
        .map((name) => inventoryByName.get(name))
        .filter((skill): skill is InventorySkill => Boolean(skill)),
    [manualNames, inventoryByName],
  );

  const normalSkills = marketplaceSeed
    ? seedIssue ? [] : (preview?.skills ?? []).filter((skill) => skill.name.toLowerCase() === marketplaceSeed.name.toLowerCase())
    : preview?.skills ?? [];
  const searchQuery = skillSearch.trim().toLowerCase();
  const visibleSkills = normalSkills.filter(
    (skill) =>
      skill.name.toLowerCase().includes(searchQuery) ||
      skill.description.toLowerCase().includes(searchQuery),
  );
  const installableNames = normalSkills
    .filter((skill) => !skill.conflict)
    .map((skill) => skill.name);
  const normalSkillsAllConflicted =
    normalSkills.length > 0 && normalSkills.every((skill) => Boolean(skill.conflict));
  const selectedNames = useMemo(() => Array.from(selected), [selected]);
  const effectiveNames = preview?.parseFailed ? manualNames : selectedNames;
  const nextDisabled =
    Boolean(seedIssue) ||
    !preview ||
    preview.noSkills ||
    (preview.parseFailed
      ? manualNames.length === 0 || manualConflicts.length > 0
      : selected.size === 0 || normalSkillsAllConflicted);

  const editableAgents = useMemo(
    () => targetAgents.filter((agent) => !agent.universal),
    [targetAgents],
  );
  const sharedAgents = useMemo(
    () => targetAgents.filter((agent) => agent.universal),
    [targetAgents],
  );
  const agentCounts = useMemo(
    () => countAgentSkills(inventorySkills),
    [inventorySkills],
  );
  const selectedAgentObjects = useMemo(
    () => editableAgents.filter((agent) => selectedAgents.has(agent.id)),
    [editableAgents, selectedAgents],
  );

  const writingLocked = !installMutation.canClose();
  const sourceCommandPreview = useCliCommandPreview(scope, open && step === 1 && debouncedSource.trim() ? { action: "preview", source: debouncedSource.trim() } : null);
  const installCommandPreview = useCliCommandPreview(scope, open && step === 4 && preview && effectiveNames.length > 0 ? {
    action: "install", request: { source: preview.source, skills: effectiveNames, agents: Array.from(selectedAgents) },
  } : null);
  useEffect(() => {
    if ((installState.startError ?? installState.error)?.code === "cli.command_changed" && !retryAttemptRef.current) setStep(4);
  }, [installState.startError, installState.error]);

  const handlePreview = () => {
    if (previewRunning || installRunning) return;
    const source = sourceInput.trim();
    if (!source) {
      previewMutation.setStartError(
        fallbackError(t("fallback.sourceRequired")),
      );
      return;
    }
    if (!sourceCommandPreview.data || sourceCommandPreview.isFetching || sourceCommandPreview.isError) return;
    resetPreviewSelection();
    previewSourceRef.current = seed ? null : source;
    void previewMutation.start(
      taskEventDriver({
        total: 1,
        message: t("progress.preparingPreview"),
        launch: (onEvent) => startPreview(source, onEvent, scope),
      }),
    );
  };

  const handleStartInstall = (names: string[], retry = false, commandPreviewId = installCommandPreview.data?.id) => {
    if (seedIssue || !preview || !commandPreviewId || installRunning || previewRunning || names.length === 0) {
      return;
    }
    const requestAgents = Array.from(selectedAgents);
    retryAttemptRef.current = retry;
    lastInstallRef.current = names;
    setStep(5);
    // `retry` is only set by the explicit retry buttons. A plain install
    // still rejects every same-name managed/stale/copy-only row.
    void installMutation.start(
      taskEventDriver({
        total: names.length,
        message: t("progress.preparingInstall"),
        launch: (onEvent) =>
          startInstall(
            {
              source: preview.source,
              skills: names,
              agents: requestAgents,
              retry,
            },
            onEvent,
            scope,
            commandPreviewId,
          ),
      }),
    );
  };

  const handleCancel = () => {
    if (installRunning) {
      void installMutation.cancel(t("fallback.taskFinished"));
    } else {
      void previewMutation.cancel(t("fallback.taskFinished"));
    }
  };

  const toggleSkill = (name: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  };

  const toggleAgent = (id: string) => {
    agentsTouchedRef.current = true;
    setSelectedAgents((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleNext = () => {
    if (nextDisabled) return;
    // Agent defaults were computed when the preview completed; going back to
    // this step must not discard the user's changes.
    setStep(3);
  };

  const lastInstall = lastInstallRef.current;
  const universalLabel = projectMode
    ? t("universal.project")
    : t("universal.shared");
  const agentSummary = [
    ...selectedAgentObjects.map((agent) => agent.displayName),
    ...sharedAgents.map((agent) => agent.displayName),
    universalLabel,
  ].join(t("sep.clause"));
  const targetPaths = [
    {
      label: projectMode
        ? t("targetPath.projectCanonical")
        : t("targetPath.sharedCanonical"),
      path: canonicalPath,
    },
    ...selectedAgentObjects.map((agent) => ({
      label: agent.displayName,
      path: agent.globalSkillsDir ?? "—",
    })),
  ];

  if (!open) return null;

  const stepTitle = t(STEP_TITLE_KEYS[step - 1]);

  return (
    <div
      className="modal-overlay"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) closeWizard();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="install-wizard-title"
        data-testid="install-wizard"
        className="modal-panel max-w-2xl"
      >
        {seedIssue ? <p role="alert" className="notice m-4" data-tone="error">{t(seedIssue)}</p> : null}
        {marketplaceSeed ? <div className="marketplace-install-context">
          <p>{t("market.listedIn", { name: marketplaceSeed.name })}</p>
          <p>{t("market.installNote")}</p>
          <Button variant="ghost" size="sm" onClick={() => void openExternalUrl(marketplaceSeed.officialUrl)}>{t("market.officialPage")}</Button>
          <Button variant="ghost" size="sm" onClick={() => void openExternalUrl(`https://github.com/${marketplaceSeed.source}`)}>{t("market.githubRepo")}</Button>
        </div> : null}
        <div className="modal-head">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
              <h2 id="install-wizard-title" className="modal-title">
                {t("title", { step: stepTitle })}
              </h2>
              <span role="status" className="whitespace-nowrap text-[12px] text-muted-foreground">
                {t("step.counter", { current: step, total: STEP_TITLE_KEYS.length })}
              </span>
            </div>
            <p className="modal-sub">
              {t("subtitle")}
            </p>
            <p
              data-testid="install-target-scope"
              className="mt-1 text-[12px] text-muted-foreground"
            >
              {t("targetScope.line", { scope: targetScopeLabel })}{" "}
              <span className="mono">{canonicalPath}</span>
            </p>
            <label className="mt-1 flex items-center gap-1.5 text-[12px] text-muted-foreground">
              {t("targetScope.label")}
              <select
                aria-label={t("targetScope.aria")}
                data-testid="install-scope-select"
                value={scope}
                disabled={writingLocked || !onSelectScope}
                onChange={(event) => {
                  const next = event.target.value as ScopeId;
                  if (next !== scope) onSelectScope?.(next);
                }}
                className="h-7 rounded-md border border-border-strong bg-card px-1.5 text-[12px] text-foreground"
              >
                <option value={GLOBAL_SCOPE}>{t("global")}</option>
                {projects.map((entry) => (
                  <option
                    key={entry.id}
                    value={projectScope(entry.id)}
                    disabled={!entry.available}
                  >
                    {entry.displayName}
                    {entry.available ? "" : t("targetScope.unavailable")}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <Button
            ref={closeRef}
            variant="ghost"
            size="icon"
            aria-label={t("dialog.close")}
            onClick={closeWizard}
            disabled={writingLocked}
            title={writingLocked ? t("dialog.writingLocked") : undefined}
            className="size-7 shrink-0"
          >
            <X className="size-4" aria-hidden="true" />
          </Button>
        </div>
        <ol aria-label={t("step.label")} className="grid shrink-0 grid-cols-2 gap-x-3 gap-y-2 px-5 pb-4 sm:grid-cols-5">
          {STEP_TITLE_KEYS.map((titleKey, index) => {
            const number = index + 1;
            const current = number === step;
            const completed = number < step;
            return (
              <li
                key={titleKey}
                aria-current={current ? "step" : undefined}
                className={`flex items-center gap-1.5 whitespace-nowrap text-[12px] ${current ? "font-medium text-foreground" : "text-muted-foreground"}`}
              >
                <span
                  aria-hidden="true"
                  className={`flex size-5 shrink-0 items-center justify-center rounded-full border text-[12px] ${current ? "border-foreground bg-foreground text-background" : "border-border-strong"}`}
                >
                  {completed ? <Check className="size-3" /> : number}
                </span>
                <span className="sr-only">{t(completed ? "step.itemDone" : "step.item", { number })}</span>
                {t(titleKey)}
              </li>
            );
          })}
        </ol>
        <div className="modal-body">
          {step === 1 ? (
            <>
              <div className="flex items-center gap-2">
                <Input
                  aria-label={t("source.label")}
                  placeholder={t("source.placeholder")}
                  value={sourceInput}
                  readOnly={Boolean(seed)}
                  onChange={(event) => setSourceInput(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") void handlePreview();
                  }}
                  disabled={previewRunning || installRunning}
                />
                <Button
                  onClick={() => void handlePreview()}
                  disabled={previewRunning || installRunning || (Boolean(sourceInput.trim()) && (!sourceCommandPreview.data || sourceCommandPreview.isFetching || sourceCommandPreview.isError))}
                  className="shrink-0"
                >
                  {t("source.previewButton")}
                </Button>
                <CliPreviewHelp preview={sourceCommandPreview} emptyMessage={t("source.previewHelpEmpty")} />
              </div>
              {!seed && sourceHistory.length > 0 ? (
                <label className="mt-2 flex items-center gap-2 text-[12px] text-muted-foreground">
                  <span className="shrink-0">{t("history.label")}</span>
                  <select
                    aria-label={t("history.label")}
                    value=""
                    disabled={previewRunning || installRunning}
                    onChange={(event) => setSourceInput(event.target.value)}
                    className="h-7 min-w-0 flex-1 rounded-md border border-border-strong bg-card px-1.5 text-foreground"
                  >
                    <option value="" disabled>{t("history.placeholder")}</option>
                    {sourceHistory.map((source) => (
                      <option key={source} value={source}>{source}</option>
                    ))}
                  </select>
                </label>
              ) : null}
              <p className="mt-2 text-[12px] text-muted-foreground">
                {t("source.exampleNote")}
              </p>

              <MutationError error={previewState.startError} showCode />
              <MutationError error={previewState.error} />
              <CliPreviewStatus preview={sourceCommandPreview} />
              {!previewRunning ? <ActualCliCommands taskId={previewState.taskId} /> : null}

              {previewRunning ? (
                <MutationProgress
                  phase={previewState.phase}
                  message={previewState.message}
                  completed={previewState.completed}
                  total={previewState.total}
                  cancelling={previewCancelling}
                  canCancel={Boolean(previewState.taskId) && !previewCancelling}
                  cancelLabel={t("cancelPreview")}
                  onCancel={handleCancel}
                  actions={previewState.taskId ? <ActualCliCommands taskId={previewState.taskId} /> : null}
                />
              ) : null}

              {cancelledNotice ? (
                <p
                  role="status"
                  className="mt-3 text-[12px] text-muted-foreground"
                >
                  {t("previewCancelled")}
                </p>
              ) : null}
            </>
          ) : null}

          {step > 1 && step < 5 && previewState.taskId ? (
            <div className="mb-3"><ActualCliCommands taskId={previewState.taskId} /></div>
          ) : null}
          {step === 2 && preview ? (
            <>
              <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1 text-[13px]">
                <span className="font-medium">{preview.source}</span>
                <span className="text-muted-foreground">
                  {t("skillCount", { count: normalSkills.length })}
                </span>
                <span
                  role="status"
                  className="ml-auto num text-[12px] text-muted-foreground"
                >
                  {previewState.message} · {previewState.completed}/{previewState.total}
                </span>
              </div>

              {!marketplaceSeed && !preview.noSkills && !preview.parseFailed ? (
                <div className="mt-3 flex flex-wrap items-center gap-1">
                  <Input
                    type="search"
                    aria-label={t("search.label")}
                    placeholder={t("search.placeholder")}
                    className="mr-2 min-w-40 flex-1"
                    value={skillSearch}
                    onChange={(event) => setSkillSearch(event.target.value)}
                  />
                  <Button
                    variant="ghost"
                    size="sm"
                    title={t("selectAll.title")}
                    disabled={selected.size === installableNames.length}
                    onClick={() => setSelected(new Set(installableNames))}
                  >
                    {t("selectAll.label")}
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    title={t("clearSelection.title")}
                    disabled={selected.size === 0}
                    onClick={() => setSelected(new Set())}
                  >
                    {t("clearSelection.label")}
                  </Button>
                </div>
              ) : null}

              {preview.noSkills ? (
                <div
                  data-testid="preview-empty"
                  className="mt-4 flex flex-col items-center justify-center rounded-md border border-dashed border-border bg-raised px-6 py-10 text-center"
                >
                  <PackageOpen
                    className="size-6 text-muted-foreground"
                    aria-hidden="true"
                  />
                  <p className="mt-2 text-[13px] font-medium">{t("empty.title")}</p>
                  <p className="mt-1 max-w-md text-[12px] leading-relaxed text-muted-foreground">
                    {t("empty.hint")}
                  </p>
                </div>
              ) : null}

              {preview.parseFailed && !seed ? (
                <>
                  <div
                    role="alert"
                    className="notice mt-3" data-tone="warning"
                  >
                    <AlertTriangle
                      className="mt-0.5 size-4 shrink-0"
                      aria-hidden="true"
                    />
                    <div>
                      <p className="font-medium">{t("parseFailed.title")}</p>
                      <p className="mt-0.5">
                        {t("parseFailed.hint")}
                      </p>
                    </div>
                  </div>
                  <pre
                    aria-label={t("parseFailed.rawLabel")}
                    className="md-raw mt-2 max-h-52"
                  >
                    {preview.rawOutput || t("parseFailed.noOutput")}
                  </pre>
                  <div className="mt-3">
                    <label
                      htmlFor="manual-skill-names"
                      className="field-label"
                    >
                      {t("manual.label")}
                    </label>
                    <Input
                      id="manual-skill-names"
                      aria-label={t("manual.label")}
                      className="mt-1.5"
                      placeholder={t("manual.placeholder")}
                      value={manualInput}
                      onChange={(event) => setManualInput(event.target.value)}
                    />
                    {manualNames.length > 0 ? (
                      <p className="mt-1 text-[12px] text-muted-foreground">
                        {t("manual.toInstall", {
                          list: manualNames.join(t("sep.clause")),
                        })}
                      </p>
                    ) : null}
                    {manualConflicts.map((skill) => (
                      <p
                        key={skill.name}
                        className="mt-1 text-[12px] text-destructive"
                      >
                        {t("manual.conflict", {
                          name: skill.name,
                          management: t(managementKey(skill.management)),
                          source: skill.source ?? t("unknownSource"),
                        })}
                      </p>
                    ))}
                  </div>
                </>
              ) : null}

              {!preview.noSkills && !preview.parseFailed ? (
                <p role="status" className="mt-2 text-[12px] text-muted-foreground">
                  {visibleSkills.length === 0
                    ? t("filter.noMatch")
                    : t("filter.showing", {
                        shown: visibleSkills.length,
                        total: normalSkills.length,
                      })}
                  {t("filter.selected", { num: selected.size })}
                </p>
              ) : null}

              {!preview.noSkills && !preview.parseFailed ? (
                <ul className="mt-3 space-y-1.5">
                  {visibleSkills.map((skill, index) => {
                    const previousGroup =
                      index > 0 ? visibleSkills[index - 1]!.group : undefined;
                    const showGroup =
                      Boolean(skill.group) && skill.group !== previousGroup;
                    const conflict = skill.conflict;
                    return (
                      <li key={skill.name}>
                        {showGroup ? (
                          <p className="mb-1 mt-2 text-[12px] font-medium text-muted-foreground">
                            {skill.group}
                          </p>
                        ) : null}
                        <div
                          data-testid="preview-skill"
                          data-skill-name={skill.name}
                          className={
                            conflict
                              ? "flex items-start gap-2.5 rounded-md border border-border bg-raised px-3 py-2.5 opacity-70"
                              : "flex items-start gap-2.5 rounded-md border border-border px-3 py-2.5 transition-colors hover:border-border-strong aria-[checked=true]:border-border-strong aria-[checked=true]:bg-active"
                          }
                          aria-checked={selected.has(skill.name)}
                        >
                          <input
                            id={`preview-skill-${index}`}
                            type="checkbox"
                            className="mt-0.5"
                            checked={selected.has(skill.name)}
                            disabled={Boolean(conflict)}
                            onChange={() => toggleSkill(skill.name)}
                            aria-label={t("selectSkill", { name: skill.name })}
                          />
                          <div className="relative min-w-0 flex-1">
                            <label
                              htmlFor={`preview-skill-${index}`}
                              className={`flex min-h-5 flex-wrap items-center gap-1.5 break-all pr-24 leading-5 ${conflict ? "cursor-not-allowed" : "cursor-pointer"}`}
                            >
                              <span className="text-[13px] font-medium">
                                {skill.name}
                              </span>
                              {conflict ? (
                                <Badge variant="muted">{t(conflictKey(skill))}</Badge>
                              ) : null}
                            </label>
                            <details className="group text-[12px] text-muted-foreground">
                              <summary className="absolute right-0 top-0 w-fit cursor-pointer select-none leading-5">
                                <span className="group-open:hidden">{t("expandDescription")}</span>
                                <span className="hidden group-open:inline">{t("collapseDescription")}</span>
                              </summary>
                              <p className="mt-1 leading-relaxed">
                                {skill.description || t("noDescription")}
                              </p>
                            </details>
                            {conflict ? (
                              <span className="mt-0.5 block text-[12px] text-muted-foreground">
                                {t("existingSource", {
                                  source: conflict.source ?? t("unknownSource"),
                                })}
                              </span>
                            ) : null}
                          </div>
                        </div>
                      </li>
                    );
                  })}
                </ul>
              ) : null}

              {normalSkillsAllConflicted ? (
                <p className="notice mt-2" data-tone="warning">
                  {t("allConflicted")}
                </p>
              ) : null}
            </>
          ) : null}

          {step === 3 ? (
            <>
              <p className="text-[13px] leading-relaxed text-muted-foreground">
                {projectMode ? t("agentsNote.project") : t("agentsNote.global")}
              </p>
              <ul className="mt-3 space-y-1.5">
                {editableAgents.map((agent) => {
                  const counts = agentCounts.get(agent.id);
                  const managed = counts?.managed ?? 0;
                  const unmanaged = counts?.unmanaged ?? 0;
                  const onlyUnmanaged = managed === 0 && unmanaged > 0;
                  return (
                    <li key={agent.id}>
                      <label
                        data-testid="agent-option"
                        data-agent-id={agent.id}
                        data-only-unmanaged={onlyUnmanaged ? "true" : "false"}
                        className="flex cursor-pointer items-start gap-2.5 rounded-md border border-border px-3 py-2.5 transition-colors hover:border-border-strong aria-[checked=true]:border-border-strong aria-[checked=true]:bg-active"
                        aria-checked={selectedAgents.has(agent.id)}
                      >
                        <input
                          type="checkbox"
                          className="mt-0.5"
                          checked={selectedAgents.has(agent.id)}
                          onChange={() => toggleAgent(agent.id)}
                          aria-label={t("selectAgent", { name: agent.displayName })}
                        />
                        <span className="min-w-0 flex-1">
                          <span className="flex flex-wrap items-center gap-1.5">
                            <span className="text-[13px] font-medium">
                              {agent.displayName}
                            </span>
                            {onlyUnmanaged ? (
                              <Badge variant="warning" className="ml-auto">
                                {t("badge.onlyUnmanaged")}
                              </Badge>
                            ) : managed > 0 ? (
                              <Badge variant="muted">{t("badge.hasManaged")}</Badge>
                            ) : null}
                          </span>
                          <span className="mt-0.5 block font-mono text-[12px] text-muted-foreground">
                            {agent.globalSkillsDir ?? "—"}
                          </span>
                          {onlyUnmanaged ? (
                            <span className="mt-0.5 block text-[12px] text-muted-foreground">
                              {t("onlyUnmanagedNote")}
                            </span>
                          ) : null}
                        </span>
                      </label>
                    </li>
                  );
                })}
              </ul>

              <div
                data-testid="shared-agents"
                className="panel-well mt-3 text-[13px]"
              >
                <p className="font-medium">
                  {projectMode
                    ? t("targetPath.projectCanonical")
                    : t("targetPath.sharedCanonical")}
                </p>
                <p className="mt-1 leading-relaxed text-muted-foreground">
                  Universal · {canonicalPath}
                  {projectMode
                    ? t("universal.projectSuffix")
                    : t("universal.sharedSuffix")}
                </p>
                {sharedAgents.length > 0 ? (
                  <p className="mt-0.5 leading-relaxed text-muted-foreground">
                    {t("universal.sharedNote", {
                      list: sharedAgents
                        .map((agent) => agent.displayName)
                        .join(t("sep.clause")),
                    })}
                  </p>
                ) : null}
              </div>

              {targetAgents.length === 0 ? (
                <p className="mt-3 text-[12px] text-muted-foreground">
                  {projectMode ? t("noTargets.project") : t("noTargets.global")}
                </p>
              ) : null}

              <p className="mt-2 text-[12px] leading-relaxed text-muted-foreground">
                {t("flagNote.prefix")}<span className="font-mono">-a universal</span>
                {projectMode ? t("flagNote.project") : t("flagNote.global")}
              </p>
            </>
          ) : null}

          {step === 4 && preview ? (
            <div data-testid="install-confirm">
              <MutationError error={installState.startError ?? installState.error} testId="install-start-error" />
              <CliPreviewStatus preview={installCommandPreview} />
              <dl className="panel-well summary-list">
                <dt>{t("confirm.scope")}</dt>
                <dd>
                  {targetScopeLabel} · <span className="mono">{canonicalPath}</span>
                </dd>
                <dt>{t("confirm.source")}</dt>
                <dd className="font-mono">{preview.source}</dd>
                <dt>Skill</dt>
                <dd>
                  {t("confirm.skills", {
                    num: effectiveNames.length,
                    list: effectiveNames.join(t("sep.clause")) || "—",
                  })}
                </dd>
                <dt>Agents</dt>
                <dd>{agentSummary}</dd>
              </dl>

              <div className="panel-well mt-3 text-[13px]">
                <p className="text-[13px] font-medium">{t("confirm.targetPaths")}</p>
                <ul className="mt-1.5 space-y-1">
                  {targetPaths.map((target) => (
                    <li
                      key={`${target.label}-${target.path}`}
                      className="flex justify-between gap-4"
                    >
                      <span className="text-muted-foreground">{target.label}</span>
                      <span className="mono">{target.path}</span>
                    </li>
                  ))}
                </ul>
                {sharedAgents.length > 0 ? (
                  <p className="mt-1.5 text-[12px] text-muted-foreground">
                    {t("confirm.sharedAgentsNote", {
                      list: sharedAgents
                        .map((agent) => agent.displayName)
                        .join(t("sep.clause")),
                    })}
                  </p>
                ) : projectMode ? (
                  <p className="mt-1.5 text-[12px] text-muted-foreground">
                    {t("confirm.projectNote")}
                  </p>
                ) : null}
              </div>

              <p
                data-testid="writing-warning"
                className="notice mt-3" data-tone="warning"
              >
                {t("confirm.writingWarning")}
              </p>
            </div>
          ) : null}

          {step === 5 ? (
            <>
              {!installRunning ? <ActualCliCommands taskId={installState.taskId} /> : null}
              {installRunning ? (
                <>
                  <MutationProgress
                    phase={installState.phase}
                    message={installState.message}
                    completed={installState.completed}
                    total={installState.total}
                    cancelling={installCancelling}
                    canCancel={
                      Boolean(installState.taskId) &&
                      installPhase === "preparing" &&
                      !installCancelling
                    }
                    cancelLabel={t("cancelInstall")}
                    onCancel={handleCancel}
                    actions={installState.taskId ? <ActualCliCommands taskId={installState.taskId} /> : null}
                  />
                  <p
                    data-testid="install-lock-note"
                    className="mt-2 text-[12px] text-muted-foreground"
                  >
                    {installPhase === "preparing"
                      ? t("progress.preparingWrite")
                      : t("dialog.writingLockedSentence")}
                  </p>
                </>
              ) : null}

              {installCancelled ? (
                <p
                  role="status"
                  data-testid="install-cancelled"
                  className="mt-3 text-[12px] text-muted-foreground"
                >
                  {t("installCancelled")}
                </p>
              ) : null}

              <MutationError
                error={installState.startError}
                testId="install-start-error"
              />
              <MutationError error={installState.error} testId="install-error" />
              {!installResult && (installState.startError || installState.error) && lastInstall && preview ? <CliRetryControl scope={scope} request={{ action: "install", request: { source: preview.source, skills: lastInstall, agents: Array.from(selectedAgents), retry: true } }} label={t("retry")} disabled={installRunning} onExecute={(id) => handleStartInstall(lastInstall, true, id)} /> : null}

              {installResult ? (
                <MutationResult
                  action="install"
                  result={installResult}
                  message={installState.message}
                  testIdPrefix="install"
                  backupLabel={t("confirm.backupLabel")}
                  showLog={false}
                  retryMode="incomplete"
                  onRetry={(names) => handleStartInstall(names, true)}
                  onRetryRow={(name) => handleStartInstall([name], true)}
                  warningsTestId="install-warnings"
                  disabled={installRunning}
                  renderRetry={(names, label) => <CliRetryControl scope={scope} request={{ action: "install", request: { source: preview!.source, skills: names, agents: Array.from(selectedAgents), retry: true } }} label={label} disabled={installRunning} onExecute={(id) => handleStartInstall(names, true, id)} />}
                />
              ) : null}
            </>
          ) : null}
        </div>

        <div className="modal-foot">
          <div className="modal-foot-note">
            {step === 5 && writingLocked
              ? t("dialog.writingLocked")
              : t("footNote.default")}
          </div>
          <div className="flex items-center gap-2">
            {step === 2 || step === 3 ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setStep((step - 1) as Step)}
              >
                {t("prev")}
              </Button>
            ) : null}
            {step === 2 ? (
              <Button size="sm" onClick={handleNext} disabled={nextDisabled}>
                {t("next")}
              </Button>
            ) : null}
            {step === 3 ? (
              <Button
                size="sm"
                onClick={() => setStep(4)}
                disabled={preview === null}
              >
                {t("next")}
              </Button>
            ) : null}
            {step === 4 ? (
              <>
                <Button variant="ghost" size="sm" onClick={() => setStep(3)}>
                  {t("prev")}
                </Button>
                <Button
                  size="sm"
                  onClick={() => void handleStartInstall(effectiveNames)}
                  disabled={installRunning || effectiveNames.length === 0 || !installCommandPreview.data || installCommandPreview.isFetching || installCommandPreview.isError}
                >
                  {t("startInstall")}
                </Button>
                <CliPreviewHelp preview={installCommandPreview} />
              </>
            ) : null}
            {step === 5 && !installRunning ? (
              <>
                {installState.error || installCancelled ? (
                  <Button variant="ghost" size="sm" onClick={() => setStep(4)}>
                    {t("backToConfirm")}
                  </Button>
                ) : null}
                <Button size="sm" onClick={closeWizard}>
                  {installResult?.outcome === "success" ? t("done") : t("close")}
                </Button>
              </>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}
