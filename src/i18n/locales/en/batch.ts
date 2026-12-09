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
  },
} as const satisfies Catalog<typeof zhCN.batch>;
