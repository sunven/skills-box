import type { LeafKeys } from "../i18n/catalog";
import type { mutation } from "../i18n/locales/zh-CN/mutation";
import type { TaskPhase, TaskSkillStatus } from "./types";

export const TASK_PHASE_LABELS = {
  preparing: "phase.preparing",
  cloning: "phase.cloning",
  backup: "phase.backup",
  running_cli: "phase.running_cli",
  verifying: "phase.verifying",
  completed: "phase.completed",
  failed: "phase.failed",
  cancelled: "phase.cancelled",
} as const satisfies Record<TaskPhase, LeafKeys<typeof mutation>>;

export const TASK_SKILL_STATUS_KEYS = {
  installed: "row.installed",
  updated: "row.updated",
  removed: "row.removed",
  skipped: "row.skipped",
  failed: "row.failed",
} as const satisfies Record<TaskSkillStatus, LeafKeys<typeof mutation>>;
