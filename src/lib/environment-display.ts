import { isLockError } from "./api";
import type { TFunction } from "i18next";
import type { LeafKeys } from "../i18n/catalog";
import type { environment } from "../i18n/locales/zh-CN/environment";
import type { EnvReport, LockHealth, PathSource, ToolState, ToolStatus } from "./types";

/** Render-time translator for the environment catalog. */
type Translate = TFunction<"environment">;

export const pathSourceKeys = {
  override: "pathSource.override",
  volta: "pathSource.volta",
  fnm: "pathSource.fnm",
  nvm: "pathSource.nvm",
  homebrew: "pathSource.homebrew",
  system: "pathSource.system",
  login_shell: "pathSource.login_shell",
  none: "pathSource.none",
} as const satisfies Record<PathSource, LeafKeys<typeof environment>>;

export type ChipTone = "success" | "warning" | "destructive" | "muted" | "outline";

/** `null` when there is no report to describe. */
export function pathSourceKey(report: EnvReport | undefined) {
  return report ? pathSourceKeys[report.pathSource] : null;
}

export function nodeLabel(
  node: ToolStatus | undefined,
  t: Translate,
): string {
  if (!node) return t("node.none");
  switch (node.status) {
    case "ok":
      return t("node.ok", { version: node.version ?? "—" });
    case "too_old":
      return t("node.tooOld", { version: node.version ?? "" });
    case "missing":
      return t("node.missing");
    case "error":
      return t("node.error");
    case "not_checked":
      return t("node.notChecked");
  }
}

export function npxLabel(
  npx: ToolStatus | undefined,
  t: Translate,
): string {
  if (!npx) return t("npx.none");
  switch (npx.status) {
    case "ok":
      return t("npx.ok", { version: npx.version ?? "" });
    case "missing":
      return t("npx.missing");
    case "too_old":
      return t("npx.tooOld");
    case "error":
      return t("npx.error");
    case "not_checked":
      return t("npx.notChecked");
  }
}

export function gitLabel(
  git: ToolStatus | undefined,
  t: Translate,
): string {
  if (!git) return t("git.none");
  switch (git.status) {
    case "ok":
      return t("git.ok", { version: git.version ?? "" });
    case "missing":
      return t("git.missing");
    case "too_old":
      return t("git.tooOld");
    case "error":
      return t("git.error");
    case "not_checked":
      return t("git.notChecked");
  }
}

export function cliLabel(
  report: EnvReport | undefined,
  t: Translate,
): string {
  if (!report) return t("cli.none");
  if (report.cli.status === "ok" && report.cli.version) {
    return t("cli.ok", { version: report.cli.version });
  }
  if (report.cli.status === "not_checked") return t("cli.notChecked");
  return t("cli.unavailable");
}

export function lockLabel(
  lock: LockHealth | undefined,
  t: Translate,
): string {
  if (!lock) return t("lock.none");
  switch (lock.status) {
    case "ok":
      return t("lock.ok", {
        version: lock.version ?? 3,
        num: lock.skillCount ?? 0,
      });
    case "missing":
      return t("lock.missing");
    case "corrupt":
      return t("lock.corrupt");
    case "unsupported":
      return t("lock.unsupported", { version: lock.version ?? "?" });
    case "unreadable":
      return t("lock.unreadable");
  }
}

export function agentsLabel(
  report: EnvReport | undefined,
  t: Translate,
): string {
  if (!report) return t("agents.none");
  if (report.agents.length === 0) return t("agents.empty");
  return t("agents.count", { num: report.agents.length });
}

export function toolTone(tool: { status: ToolState } | undefined): ChipTone {
  if (!tool) return "muted";
  switch (tool.status) {
    case "ok":
      return "success";
    case "missing":
    case "too_old":
    case "error":
      return "destructive";
    case "not_checked":
      return "muted";
  }
}

export function lockTone(lock: LockHealth | undefined): ChipTone {
  if (!lock) return "muted";
  switch (lock.status) {
    case "ok":
      return "success";
    case "missing":
      return "muted";
    case "corrupt":
    case "unsupported":
    case "unreadable":
      return "destructive";
  }
}

export function environmentSummary(
  report: EnvReport | undefined,
  t: Translate,
): {
  label: string;
  tone: "success" | "warning" | "destructive" | "muted";
} {
  if (!report) return { label: t("summary.none"), tone: "destructive" };
  if (report.mutationsEnabled) return { label: t("summary.ok"), tone: "success" };
  const onlyLockIssues =
    report.issues.length > 0 && report.issues.every((issue) => isLockError(issue));
  return onlyLockIssues
    ? { label: t("summary.limited"), tone: "warning" }
    : { label: t("summary.broken"), tone: "destructive" };
}
