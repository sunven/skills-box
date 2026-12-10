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
  reason: {
    broken: "Broken link; resolve the anomaly first",
    native: "Shared canonical store; not attached separately",
    notDetachable: "This attachment cannot be detached",
    unmanaged: "Unmanaged skills cannot be attached",
    copyOnly: "Copy-only skills have no canonical directory",
    missingCanonical: "Canonical directory missing",
  },
} as const satisfies Catalog<typeof zhCN.attachment>;
