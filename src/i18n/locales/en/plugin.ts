import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const plugin = {
  action: {
    add_market: "Add marketplace",
    sync_market: "Sync marketplace",
    remove_market: "Remove marketplace",
    install: "Install",
    enable: "Enable",
    disable: "Disable",
    update: "Update",
    reinstall: "Reinstall",
    uninstall: "Uninstall",
  },
  host: {
    // Product names stay as they are in both catalogs.
    codex: "Codex",
    claude: "Claude Code",
  },
  outcome: {
    succeeded: "Completed and verified",
    conflict: "Confirmed stale",
    partial: "Partially completed",
    failed: "Failed",
    needs_host: "Needs host action",
    unconfirmed: "Result unverified",
  },
  layer: {
    user: "Global",
    project: "Project shared",
    local: "Only me in this project",
  },
} as const satisfies Catalog<typeof zhCN.plugin>;
