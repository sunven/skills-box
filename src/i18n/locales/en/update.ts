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
} as const satisfies Catalog<typeof zhCN.update>;
