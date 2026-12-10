import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const detail = {
  title: "Details",
  close: "Close details",
  tabsLabel: "Detail sections",
  warningsLabel: "Detail warnings",
  tab: {
    actions: "Actions",
    content: "Content",
  },
  collapse: "Collapse",
  expand: "Expand",
  hash: {
    full: "Full",
    collapseAria: "Collapse full fingerprint",
    expandAria: "View full fingerprint",
  },
  loading: "Loading details…",
  loadingContent: "Loading the content view…",
  management: {
    managed: "Managed",
    copyOnly: "Copy-only",
    unmanaged: "Unmanaged",
  },
  unattached: "Not attached",
  brokenBadge: "Broken link",
  warningBadge: "Warning",
  warn: {
    modifiedTitle:
      "The current files differ from the baseline fingerprint; confirm and back up before updating or uninstalling.",
    unknownTitle:
      "The first scan found no comparable fingerprint in the baseline or the lock entry; confirm before updating or uninstalling.",
  },
  packNote:
    "Pack workflows use the confirmed install snapshot; no upstream updates are offered.",
  copyOnlyNote: "Copy-only skills have no update check.",
  unmanagedNote: "Unmanaged skills have no update check.",
  cachedSuffix: " (cached)",
  notChecked: "Not checked yet",
  action: {
    update: "Update",
    checkUpdates: "Check for updates",
    uninstall: "Uninstall",
    uninstallHint:
      "Deletes the canonical store, all agent attachments, lock entries and baselines; backed up first, no automatic rollback",
  },
  error: {
    detachFailed: "Detachment failed; refresh and retry.",
    readFailed: "Could not load details",
    retry: "Retry loading",
    checkFailed: "Check failed: {{message}}",
    lastSuccess: "Last successful check: {{time}}{{suffix}}",
    prevResult: " · Previous result: {{state}}",
    neverSucceeded:
      "This source has never been checked successfully; it will not be shown as up to date.",
    pathMissing:
      "The skill can no longer be found in the source; it may have been deleted or moved; updates are disabled.",
  },
  alert: {
    unmanaged:
      "Unmanaged: this directory has no lock entry, so updates and attachment management are unavailable; back it up and uninstall completely if needed.",
    copyOnly:
      "Copy-only: there is no canonical directory; updates and detaching are unavailable, complete uninstall is possible.",
    localModified:
      "Local modifications detected: the shared copy differs from the recorded baseline. An update overwrites them; back up first.",
    localUnknown:
      "Local modifications could not be confirmed: the first scan found no comparable baseline fingerprint, and the lock entry's fingerprint cannot be compared either. Confirm before updating or uninstalling.",
  },
  progress: {
    detaching: "Detaching {{name}}…",
  },
  detach: {
    done: "Detached from {{name}}; the canonical store and lock were kept.",
    noAttachments: "No agent attachments remain; showing “Not attached”.",
    backup: "Backup: {{path}}",
  },
  attachments: {
    title: "Agent attachments",
    count: "({{num}})",
    disabledScope: "The current scope is unavailable; attaching is disabled",
    noneAttachable:
      "No attachable agent (it must be detected, not yet attached, and not share the canonical store)",
    addHint: "Add one agent attachment for this skill",
    button: "Attach to…",
    emptyNote:
      "No agent is attached. The shared copy is kept and can be attached again in the install wizard.",
  },
  meta: {
    overview: "Overview",
    lastCheck: "Last check",
    source: "Source",
    sourceUnknown: "Source unknown",
    marketplaceVersion: "Marketplace version",
    installedAt: "Installed at",
    updatedAt: "Updated at",
    agentPath: "agent path",
    canonicalPath: "canonical path",
    directoryMtime: "Directory modified",
    installationBaseline: "Baseline fingerprint",
    versionFingerprint: "Baseline fingerprint",
    localModification: "Local modification",
    updateState: "Update state",
    management: "Management state",
  },
  sourceType: {
    github: " · Public GitHub",
  },
} as const satisfies Catalog<typeof zhCN.detail>;
