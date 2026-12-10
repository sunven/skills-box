import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const update = {
  state: {
    current: "Up to date",
    update: "Update available",
    unknown: "Unknown",
    error: "Check failed",
    path_missing: "Source path missing",
  },
  skip: {
    local_modified: "Local modification",
    local_unknown: "Local modification?",
    unknown: "Unknown",
    not_checked: "Not checked",
    path_missing: "Source path missing",
    error: "Check failed",
    copy_only: "Copy-only",
  },
  localModification: {
    clean: "Clean",
    modified: "Local modification",
    unknown: "Local modification?",
    noneDetected: "No modifications detected",
  },
  badge: {
    pathMissingNote:
      "The skill can no longer be found at its source; it may have been deleted or moved.",
    cached: "Cached result",
    lastSuccess: "Last upstream success: {{time}}",
    prevResult: "Previous result: {{state}}",
  },
  detail: {
    copyOnly: "Copy-only skills have no canonical directory and cannot be updated.",
    localModified:
      "Local modifications detected; confirm to update this skill individually.",
    localUnknown:
      "Local modifications could not be confirmed; confirm to update this skill individually.",
    pathMissing: "The skill can no longer be found at its source; updating is disabled.",
    checkFailed: "Check failed; the previous result is kept.",
    unableToCheck: "Updates could not be checked.",
  },
} as const satisfies Catalog<typeof zhCN.update>;
