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
} as const satisfies Catalog<typeof zhCN.environment>;
