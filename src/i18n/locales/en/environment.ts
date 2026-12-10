import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const environment = {
  pathSource: {
    override: "User specified",
    // Version managers are product names and stay as they are.
    volta: "Volta",
    fnm: "fnm",
    nvm: "nvm",
    homebrew: "Homebrew",
    system: "System path",
    login_shell: "Login shell",
    none: "Unresolved",
  },
  node: {
    none: "Node —",
    ok: "Node {{version}}",
    tooOld: "Node {{version}} (version too old)",
    missing: "Node not found",
    error: "Node probe failed",
    notChecked: "Node not checked",
  },
  npx: {
    none: "npx —",
    ok: "npx {{version}}",
    missing: "npx not found",
    tooOld: "npx version too old",
    error: "npx unavailable",
    notChecked: "npx not checked",
  },
  git: {
    none: "git —",
    ok: "git {{version}}",
    missing: "git not found",
    tooOld: "git version too old",
    error: "git unavailable",
    notChecked: "git not checked",
  },
  cli: {
    none: "skills —",
    ok: "skills {{version}}",
    notChecked: "skills not checked",
    unavailable: "skills CLI unavailable",
  },
  lock: {
    none: "Lock —",
    ok: "Lock v{{version}} · {{num}} entries",
    missing: "Lock missing",
    corrupt: "Lock corrupt",
    unsupported: "Lock v{{version}} (unsupported)",
    unreadable: "Lock unreadable",
  },
  agents: {
    none: "Agents —",
    empty: "No agents detected",
    count: "Agents {{num}}",
  },
  summary: {
    checking: "Checking",
    none: "Environment broken",
    ok: "Environment OK",
    limited: "Environment limited",
    broken: "Environment broken",
  },
  banner: {
    unknownError: "Unknown error",
    recheck: "Re-check",
    checking: "Checking the runtime environment…",
    checkFailed: "Environment check failed",
    readOnlyNote: "The read-only UI still works. Make sure the backend command is available, then re-check.",
    lockDisabled: "Skill lock is unhealthy; change actions are disabled",
    envDisabled: "The runtime environment is incomplete; change actions are disabled",
  },
  statusAria: "Environment status",
} as const satisfies Catalog<typeof zhCN.environment>;
