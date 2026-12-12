import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const environment = {
  banner: {
    unknownError: "Unknown error",
    recheck: "Re-check",
    checking: "Checking the runtime environment…",
    checkFailed: "Environment check failed",
    readOnlyNote: "The read-only UI still works. Make sure the backend command is available, then re-check.",
    lockDisabled: "Skill lock is unhealthy; change actions are disabled",
    envDisabled: "The runtime environment is incomplete; change actions are disabled",
  },
} as const satisfies Catalog<typeof zhCN.environment>;
