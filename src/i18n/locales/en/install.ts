import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const install = {
  step: {
    source: "Choose source",
    skill: "Choose skills",
    agent: "Choose agents",
    confirm: "Confirm",
    execute: "Install",
    counter: "Step {{current}} of {{total}}",
    item: "Step {{number}}:",
    itemDone: "Step {{number}}, completed:",
    label: "Install steps",
  },
  management: {
    // zh labels 「已安装」 for both managed and installed; English keeps the
    // glossary terms apart (Managed skill vs. Install).
    managed: "Managed",
    copyOnly: "Copy-only",
    unmanaged: "Unmanaged",
    installed: "Installed",
  },
  seedIssue: {
    marketMissing:
      "This marketplace entry does not exist in the Git preview, has been renamed, or cannot be uniquely identified by name. Preview again or check upstream.",
    discoveryMissing:
      "This discovery item no longer exists in the actual preview or cannot be identified by name. Close the wizard and check upstream again.",
    discoveryInvalidatedFailed:
      "This discovery item cannot be installed, and saving the catalog invalidation mark failed. Fix the discovery record and check upstream again.",
  },
  fallback: {
    previewFailed: "Preview failed; please retry.",
    previewStartFailed: "Could not start the preview; please retry later.",
    installFailed: "Install failed; please retry.",
    installStartFailed: "Could not start the install; please retry later.",
    taskFinished: "The task already finished and cannot be cancelled.",
    sourceRequired: "Enter a public HTTPS Git repository, or a GitHub owner/repo.",
  },
  progress: {
    seedMarket: "Verifying the marketplace skill's Git source…",
    seedDiscovery: "Verifying the discovery item…",
    preparingPreview: "Preparing the preview…",
    preparingInstall: "Preparing the install…",
    preparingWrite: "Preparing before writing; cancelling now will not call the CLI.",
  },
  canonicalPlaceholder: "<project>/.agents/skills",
  unnamedProject: "Unnamed project",
  global: "Global",
  targetScope: {
    project: "Project “{{name}}”",
    line: "Install target: {{scope}} · canonical",
    label: "Switch install target",
    aria: "Install target",
    unavailable: " (unavailable)",
  },
  universal: {
    project: "Universal (project canonical)",
    shared: "Universal (shared canonical)",
    projectSuffix: " (project shared directory)",
    sharedSuffix: " (shared directory)",
    sharedNote: "{{list}} · Read the shared directory directly; no separate attachment needed",
  },
  targetPath: {
    projectCanonical: "Project canonical",
    sharedCanonical: "Shared canonical",
  },
  market: {
    listedIn: "Listed on skills.sh · {{name}}",
    installNote:
      "Installed from the Git default branch; the actual installed content may differ from the marketplace snapshot.",
    officialPage: "Official page",
    githubRepo: "GitHub repository",
  },
  title: "Install skill · {{step}}",
  subtitle: "Public HTTPS Git root repositories are supported; only the default branch is installed.",
  dialog: {
    close: "Close the install wizard",
    writingLocked: "The writing phase cannot be cancelled",
    writingLockedSentence: "The writing phase cannot be cancelled.",
  },
  source: {
    label: "Repository source",
    placeholder: "GitHub owner/repo or an HTTPS Git repository URL",
    previewButton: "Install preview",
    previewHelpEmpty:
      "Enter a repository source first; afterwards you can see the full command that will run.",
    exampleNote:
      "Example: mattpocock/skills · Reads the repository's SKILL.md list. Subdirectories, #ref, SSH, local paths and Notion are not supported.",
  },
  history: {
    label: "Input history",
    placeholder: "Choose a source that previewed successfully",
  },
  cancelPreview: "Cancel preview",
  previewCancelled: "Preview cancelled; you can start again.",
  skillCount_one: "· {{count}} skill",
  skillCount_other: "· {{count}} skills",
  search: {
    label: "Search skills to install",
    placeholder: "Search name or description",
  },
  selectAll: {
    title: "Select every installable skill in the repository",
    label: "Select all",
  },
  clearSelection: {
    title: "Clear the selection of all skills in the repository",
    label: "Deselect all",
  },
  empty: {
    title: "No skills available to install",
    hint: "No SKILL.md was found in the repository (or name/description is missing), so the install cannot continue.",
  },
  parseFailed: {
    title: "Preview output could not be parsed",
    hint: "The raw text has been kept. You can enter skill names manually to continue.",
    rawLabel: "Raw preview output",
    noOutput: "(The CLI returned no output to show)",
  },
  manual: {
    label: "Enter skill names manually",
    placeholder: "Separate multiple names with commas, spaces or newlines",
    toInstall: "Will install: {{list}}",
    conflict: "Name conflict: {{name}} ({{management}}) · Existing source: {{source}}",
  },
  unknownSource: "Unknown",
  filter: {
    noMatch: "No matching skills",
    showing: "Showing {{shown}}/{{total}} skills",
    selected: " · {{num}} selected",
  },
  selectSkill: "Select {{name}}",
  selectAgent: "Select {{name}}",
  expandDescription: "Expand description",
  collapseDescription: "Collapse description",
  noDescription: "(no description)",
  existingSource: "Existing source: {{source}}",
  allConflicted:
    "Every skill in the repository shares a name with an existing skill; nothing can be installed.",
  agentsNote: {
    project:
      "Project scope: only the catalog agents detected globally and the extra agents with a configured project directory are listed. None are checked by default; a missing directory is created during the install.",
    global:
      "Only agents detected on this machine are shown. Agents that already contain managed skills are checked by default; agents with only unmanaged directories are not.",
  },
  badge: {
    onlyUnmanaged: "Only unmanaged skills",
    hasManaged: "Contains managed skills",
  },
  onlyUnmanagedNote: "The directory contains only unmanaged skills; unchecked by default",
  noTargets: {
    project: "No agents are available; the install will only write the project canonical store.",
    global: "No agent was detected; the install will only write the shared canonical store.",
  },
  flagNote: {
    prefix: "The command always appends ",
    project:
      ", writing the project canonical store; checked catalog agents are attached by the CLI, and the app creates in-project links for extra agents.",
    global:
      ", ensuring the shared canonical store is written and avoiding the single-agent default copy.",
  },
  confirm: {
    scope: "Scope",
    source: "Source",
    skills: "{{num}} · {{list}}",
    targetPaths: "Target paths",
    sharedAgentsNote:
      "Agents of the shared canonical store ({{list}}) read the shared directory directly.",
    projectNote:
      "With no agent checked, only the project canonical store is written; the app creates project links for extra agents.",
    writingWarning:
      "The writing phase cannot be cancelled. The lock is snapshotted before installing; the CLI runs once per source; afterwards the canonical store, agent attachments and lock are verified item by item.",
    backupLabel: "lock snapshot",
  },
  cancelInstall: "Cancel install",
  installCancelled: "Install cancelled; no files were written.",
  retry: "Retry",
  footNote: {
    default: "Esc to close · Public HTTPS Git · Default branch only",
  },
  prev: "Back",
  next: "Next",
  startInstall: "Install",
  backToConfirm: "Back to confirm",
  done: "Done",
  close: "Close",
  sep: {
    clause: ", ",
  },
} as const satisfies Catalog<typeof zhCN.install>;
