import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const batch = {
  action: {
    clean_records: "Clean stale records",
    restore: "Restore skill",
    update: "Update",
    uninstall: "Uninstall",
    uninstall_agents: "Remove from Agents",
    attach: "Attach to Agent",
    detach: "Detach from Agent",
    copy_to_project: "Copy to project",
    copy_to_global: "Copy to global",
  },
  target: {
    copyTag: "Copy to project",
  },
  actionLabelFull: "Uninstall",
  title: "Batch {{action}}",
  batchAction: "Batch {{action}}",
  dialog: {
    close: "Close the batch operation",
  },
  global: "Global",
  project: "Project",
  unavailable: " (unavailable)",
  sub: {
    copyToProject: "Global → Project",
    copyToGlobal: "{{project}} → Global",
    selected: "{{num}} {{unit}} selected",
    records: "records",
    skills: "skills",
    agents_one: " · {{count}} agent",
    agents_other: " · {{count}} agents",
  },
  note: {
    cleanRecords:
      "Only the listed lock entries and their baselines are cleaned; skill files, attachments and discovery history are kept. A backup is taken first; there is no automatic rollback.",
    restore:
      "Restores same-named skills from the recorded source's specified branch or tag, or the default branch when no ref was recorded. By default only the shared canonical store is restored; agents can be attached in addition. A backup is taken first; there is no automatic rollback.",
    agentRemoval:
      "Removes the attachments of the selected Agents while keeping the shared skill bodies and existing lock entries. For symbolic links only the link itself is deleted; a backup is created first.",
    lastCopy:
      "This run deletes the last copy of the flagged skills; backups are kept and existing lock entries are not cleaned automatically.",
    uninstall:
      "Deletes the listed skills' directories, all Agent attachments, and the existing lock entries and local baselines. Unmanaged skills can be uninstalled too; for symbolic links only the link itself is deleted. A backup is created first; there is no automatic rollback.",
    update:
      "Only skills that are locally clean and have an available update are updated; targets are re-checked before writing and backed up first. Existing copy attachments become symbolic links to the shared canonical store.",
  },
  uninstallMode: {
    legend: "Uninstall mode",
    byAgents: "Remove from Agents",
    all: "Uninstall",
  },
  attachTarget: {
    legend: "Attachment location",
  },
  copy: {
    selectProjectAria: "Select the target project",
    chooseExisting: "Choose an existing project",
    newProject: "New project · {{name}}",
    picking: "Choosing…",
    chooseDir: "Choose directory",
    note:
      "Copies the current content; the project is managed independently. Shared Agents such as Codex read the project's shared directory directly and need no separate attachment; copying to the project alone is also possible.",
    noProject: "Choose a project or project directory first.",
    globalNote: "Universal agents such as Codex read the global copy directly. Separate Agent attachments are optional for Managed copies.",
    copyModified:
      "Current local modifications will be copied. Update checks may show content differences from upstream.",
    copyUnknown:
      "The current content will be copied. The source's local modification state is unknown.",
  },
  agents: {
    legend: "Select agents",
    selectAria: "Select agent {{name}}",
    sharedRemove: "Shared directory; cannot be removed on its own",
    shared: "Shared; cannot be operated on independently",
    notDetected: "Not detected",
    additionalAttach: "Additional attach",
    opCount_one: "{{count}} skill available",
    opCount_other: "{{count}} skills available",
    none: "No agent is available.",
    noneSelected: "Choose the agents to operate on first.",
  },
  changedNotice: "The target state changed and the list was refreshed; please confirm again.",
  loading: "Checking operation targets…",
  summary: {
    candidates_one: "{{count}} target can run",
    candidates_other: "{{count}} targets can run",
    skipped_one: "{{count}} target skipped",
    skipped_other: "{{count}} targets skipped",
    copySplit: "{{copies}} copies · {{attaches}} attaches",
  },
  status: {
    executable: "Executable",
    skipped: "Skipped",
  },
  restore: {
    defaultBranch: "Default branch",
  },
  uninstallWarn: {
    modified: "Local modifications exist; the uninstall will delete them.",
    unknown: "Local modifications could not be confirmed; the uninstall will delete the existing content.",
  },
  deleteWarn: {
    lastCopy: "This is the last copy; it will be backed up before deletion.",
    copy: "The copy directory will be backed up before deletion.",
  },
  noTargets: "No runnable targets; check the skip reasons or adjust the selection.",
  confirm: {
    removeAria: "Confirm Remove from Agents",
    uninstallAria: "Confirm batch uninstall",
    removeText:
      "I confirm removing the attachments of the Agents selected above, and understand there is no automatic rollback.",
    deleteText:
      "I confirm deleting everything listed above, including the flagged local modifications, and understand there is no automatic rollback.",
    copiesAria: "Confirm deleting copy attachments",
    lastCopyText:
      "I confirm backing up and then deleting the listed copies, including the last copy of the flagged skills.",
    copiesText: "I confirm backing up and then deleting the listed copy attachment directories.",
  },
  reloadPreview: "Preview again",
  runningLabel: "{{action}} in progress",
  stopFurther: "Stop remaining operations",
  stopNote: "Remaining operations stop after the current target finishes; completed results are kept.",
  resultCopyNote: "Completed operations are kept; there is no automatic rollback.",
  historyNote_one:
    "{{count}} successful target from before is kept; this run only retries unfinished targets.",
  historyNote_other:
    "{{count}} successful targets from before are kept; this run only retries unfinished targets.",
  foot: {
    running: "Executed serially per target",
    retrying: "Re-checking the retry targets",
    previewFirst: "Preview first, then confirm",
  },
  viewProject: "View project",
  viewGlobal: "View global",
  retryFailed: "Retry failed and unexecuted items",
  done: "Done",
  cancelling: "Waiting for the current target to finish…",
  cancel: "Cancel",
  submit: {
    clean_one: "Clean {{count}} record",
    clean_other: "Clean {{count}} records",
    restore_one: "Restore {{count}} skill",
    restore_other: "Restore {{count}} skills",
    confirm: "Confirm {{action}} ({{num}})",
  },
  commandHelp: "View the commands that will run",
  noTargetSelected: "Choose operation targets first.",
  noCliReason: "Handled directly by the app; no CLI command runs.",
  fallbackFailure: "The batch operation did not complete.",
  fallbackStart: "Could not start the batch operation; preview again.",
  previewFailed: "Could not preview the operation.",
  previewExpired: "The preview expired; preview again.",
  preparingMessage: "Preparing the batch operation…",
  error: {
    pickFolderFailed: "Could not choose the project directory.",
  },
  staleRecords: {
    title: "Handle stale install records",
    sub: "{{label}} · {{records}} records · {{chosen}} selected",
    closeAria: "Close stale records",
    intro:
      "Cleaning records removes leftover install records; restoring a skill reinstalls it from its original source. Select records to preview the operation.",
    loading: "Reading the full list…",
    readError: "Could not read stale records.",
    reload: "Reload",
    selectAllAria: "Select all stale records",
    selectAll: "Select all {{num}} records",
    selectRecordAria: "Select record {{name}}",
    sourceMissing: "Source not recorded",
    cleanBlocked: "Cannot clean: {{reason}}",
    restoreBlocked: "Cannot restore: {{reason}}",
    empty: "This scope has no stale install records.",
    foot: "{{num}} selected · preview first, then confirm",
  },
} as const satisfies Catalog<typeof zhCN.batch>;
