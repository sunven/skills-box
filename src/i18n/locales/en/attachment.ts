import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const attachment = {
  mode: {
    link: "Symlink",
    copy: "Copy",
    native: "Shared",
    broken: "Broken link",
  },
  cell: {
    link: "Attached (symlink)",
    copy: "Attached (copy)",
    native: "Shared canonical",
    broken: "Broken link",
    missing: "Not attached",
    missing_attachable: "Not attached, can attach",
  },
  row: {
    brokenNote: "Link target missing; read-only notice, no automatic repair.",
    nativeNote: "Shared canonical store; no separate attachment.",
    detachAria: "Detach {{name}}",
    detach: "Detach",
  },
} as const satisfies Catalog<typeof zhCN.attachment>;
