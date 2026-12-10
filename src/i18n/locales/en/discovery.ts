import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const discovery = {
  installation: {
    installed: "Installed",
    not_installed: "Not installed",
    conflict: "Name conflict",
    stale: "Stale lock entry",
    unknown: "Installation status unknown",
  },
  installationsHeading: "Install status per scope",
} as const satisfies Catalog<typeof zhCN.discovery>;
