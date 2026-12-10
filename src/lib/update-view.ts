//! Frontend projection of `UpdateCheckReport` onto inventory rows.
//!
//! Rust reports per-skill upstream states. This module keeps update state
//! orthogonal to management/local-modification state, forces copy-only and
//! unmanaged rows to `unknown`, and derives the "Update all" candidate/skip view.

import type { TFunction } from "i18next";
import type { LeafKeys } from "../i18n/catalog";
import type { update } from "../i18n/locales/zh-CN/update";
import { formatEpochDateTime } from "../i18n/format";
import type {
  AnomalyGroup,
  AnomalySummary,
  AnomalyView,
  AttachmentMode,
  InventoryAgent,
  InventorySkill,
  ScopeId,
  UpdateCheckOutcome,
  UpdateCheckReport,
  UpdateCheckState,
  UpdateViewSkill,
} from "./types";
import { UPDATE_STATE_KEYS } from "./inventory-view";

export const updateReportQueryKey = (scope: ScopeId) =>
  ["updateReport", scope] as const;

export type UpdateSkipReason =
  | "local_modified"
  | "local_unknown"
  | "unknown"
  | "not_checked"
  | "path_missing"
  | "error"
  | "copy_only";

export const UPDATE_SKIP_KEYS = {
  local_modified: "skip.local_modified",
  local_unknown: "skip.local_unknown",
  unknown: "skip.unknown",
  not_checked: "skip.not_checked",
  path_missing: "skip.path_missing",
  error: "skip.error",
  copy_only: "skip.copy_only",
} as const satisfies Record<UpdateSkipReason, LeafKeys<typeof update>>;

/** Every leaf of the update catalog; the badge composes several of them. */
export type UpdateLabelKey = LeafKeys<typeof update>;
/** The `skip.*` half of the update catalog, which names a skip reason. */
export type UpdateSkipLabelKey = Extract<UpdateLabelKey, `skip.${string}`>;
/** The `detail.*` half of the update catalog, used as skip-item fallback copy. */
export type UpdateDetailKey = Extract<UpdateLabelKey, `detail.${string}`>;
type Translate = TFunction<"update">;

export interface UpdateSkipItem {
  name: string;
  reason: UpdateSkipReason;
  labelKey: UpdateSkipLabelKey;
  /** Upstream note/error text as produced; wins over `detailKey` at render. */
  detail: string | null;
  /** Catalog fallback used when the upstream sent no text. */
  detailKey: UpdateDetailKey;
}

export interface UpdateSummary {
  candidates: UpdateViewSkill[];
  skipped: UpdateSkipItem[];
}

export type UpdateMode = "single" | "all";

export const UPDATE_REASON_ORDER: UpdateSkipReason[] = [
  "local_modified",
  "local_unknown",
  "unknown",
  "not_checked",
  "path_missing",
  "error",
  "copy_only",
];

export interface UpdateDialogView {
  mode: UpdateMode;
  summary: UpdateSummary;
  grouped: Map<UpdateSkipReason, UpdateSkipItem[]>;
  initialNames: string[];
  singleSkill?: UpdateViewSkill;
  singleEligible: boolean;
  singleNeedsConfirmation: boolean;
  singleCopyAgents: string[];
  singleAffectedAgents: string[];
  copyCandidates: Set<string>;
}

export function selectUpdateDialog(input: {
  mode: UpdateMode;
  skills: UpdateViewSkill[];
  agents: InventoryAgent[];
  summary: UpdateSummary;
  singleName: string | null;
}): UpdateDialogView {
  const universalIds = new Set(
    input.agents.filter((agent) => agent.universal).map((agent) => agent.id),
  );
  const singleSkill =
    input.mode === "single"
      ? input.skills.find((skill) => skill.name === input.singleName)
      : undefined;
  const singleEligible = Boolean(
    singleSkill &&
      singleSkill.management === "managed" &&
      singleSkill.update === "update",
  );
  const singleNeedsConfirmation = Boolean(
    singleSkill &&
      (singleSkill.localModification === "modified" ||
        singleSkill.localModification === "unknown"),
  );
  const singleCopyAgents = singleSkill
    ? agentNamesForModes(singleSkill, universalIds, ["copy"])
    : [];
  const singleAffectedAgents = singleSkill
    ? agentNamesForModes(singleSkill, universalIds, ["copy", "link"])
    : [];
  const initialNames =
    input.mode === "single"
      ? singleEligible && singleSkill
        ? [singleSkill.name]
        : []
      : input.summary.candidates.map((skill) => skill.name);
  const grouped = new Map<UpdateSkipReason, UpdateSkipItem[]>();
  for (const item of input.summary.skipped) {
    const list = grouped.get(item.reason) ?? [];
    list.push(item);
    grouped.set(item.reason, list);
  }
  const copyCandidates = new Set(
    input.summary.candidates
      .filter((skill) =>
        skill.attachments.some(
          (attachment) =>
            attachment.mode === "copy" &&
            !universalIds.has(attachment.agentId),
        ),
      )
      .map((skill) => skill.name),
  );

  return {
    mode: input.mode,
    summary: input.summary,
    grouped,
    initialNames,
    singleSkill,
    singleEligible,
    singleNeedsConfirmation,
    singleCopyAgents,
    singleAffectedAgents,
    copyCandidates,
  };
}

function agentNamesForModes(
  skill: UpdateViewSkill,
  universalIds: Set<string>,
  modes: AttachmentMode[],
): string[] {
  return skill.attachments
    .filter(
      (attachment) =>
        modes.includes(attachment.mode) &&
        !universalIds.has(attachment.agentId),
    )
    .map((attachment) => attachment.agentName);
}

export function applyUpdateReport(
  skills: InventorySkill[],
  report?: UpdateCheckReport | null,
): UpdateViewSkill[] {
  const byName = new Map(
    (report?.skills ?? []).map((result) => [result.name, result]),
  );
  return skills.map((skill) => {
    if (skill.management !== "managed" || skill.sourceType === "skillhub-pack") {
      // Copy-only and unmanaged rows can never be update candidates.
      return { ...skill, update: "unknown" };
    }
    const result = byName.get(skill.name);
    return {
      ...skill,
      update: result?.state ?? "unknown",
      updateResult: result,
    };
  });
}

export function mergeUpdateReports(
  base: UpdateCheckReport | undefined,
  patch: UpdateCheckReport,
): UpdateCheckReport {
  if (!base) return patch;
  const skills = new Map(base.skills.map((skill) => [skill.name, skill]));
  for (const skill of patch.skills) skills.set(skill.name, skill);

  const sources = new Map(
    base.sources.map((source) => [sourceKey(source.source, source.ref), source]),
  );
  for (const source of patch.sources) {
    const key = sourceKey(source.source, source.ref);
    const previous = sources.get(key);
    sources.set(key, {
      ...source,
      skillCount: Math.max(previous?.skillCount ?? 0, source.skillCount),
    });
  }

  const mergedSkills = [...skills.values()].sort((left, right) =>
    left.name.localeCompare(right.name),
  );
  const mergedSources = [...sources.values()].sort(
    (left, right) =>
      left.source.localeCompare(right.source) ||
      (left.ref ?? "").localeCompare(right.ref ?? ""),
  );
  const lastSuccessAtEpochMs = maxNullable(
    base.lastSuccessAtEpochMs,
    patch.lastSuccessAtEpochMs,
  );
  return {
    skills: mergedSkills,
    sources: mergedSources,
    checkedAtEpochMs: patch.checkedAtEpochMs,
    lastSuccessAtEpochMs,
    skippedSourceCount: mergedSources.filter(
      (source) => source.status === "skipped",
    ).length,
    cachedSourceCount: mergedSources.filter(
      (source) => source.status === "cached",
    ).length,
    warnings: [...new Set([...base.warnings, ...patch.warnings])],
  };
}

function sourceKey(source: string, reference: string | null): string {
  return `${source.toLocaleLowerCase()}\n${reference ?? "HEAD"}`;
}

function maxNullable(
  left: number | null | undefined,
  right: number | null | undefined,
): number | null {
  if (left == null) return right ?? null;
  if (right == null) return left;
  return Math.max(left, right);
}

export interface LastCheckSummary {
  lastAttemptAt: number;
  lastSuccessAt: number | null;
  outcome: UpdateCheckOutcome;
  failedSourceCount: number;
  cachedSourceCount: number;
  skippedSourceCount: number;
  warnings: string[];
}

export function summarizePersistedState(
  state: UpdateCheckState,
): LastCheckSummary {
  return {
    lastAttemptAt: state.lastAttemptAt,
    lastSuccessAt: state.lastSuccessAt,
    outcome: state.lastOutcome,
    failedSourceCount: state.failedSourceCount,
    cachedSourceCount: state.cachedSourceCount,
    skippedSourceCount: state.skippedSourceCount,
    warnings: [],
  };
}

/**
 * After an update task succeeds, mark the patched skills as current without
 * an automatic network check. Failed/skipped rows keep their previous state so
 * a retry still sees them as candidates.
 */
export function markSkillsCurrent(
  report: UpdateCheckReport | undefined,
  updatedNames: string[],
): UpdateCheckReport | undefined {
  if (!report || updatedNames.length === 0) return report;
  const names = new Set(updatedNames);
  return {
    ...report,
    skills: report.skills.map((skill) =>
      names.has(skill.name)
        ? {
            ...skill,
            state: "current",
            lockHash: skill.remoteHash ?? skill.lockHash,
            previousState: null,
            error: null,
            note: null,
            cached: false,
          }
        : skill,
    ),
  };
}

export function updateBadgeTitle(
  skill: UpdateViewSkill,
  t: Translate,
): string | undefined {
  const result = skill.updateResult;
  if (!result) return undefined;
  const parts: string[] = [];
  if (result.error) parts.push(result.error.message);
  if (result.note) parts.push(result.note);
  if (result.state === "path_missing" && !result.note) {
    parts.push(t("badge.pathMissingNote"));
  }
  if (result.cached) parts.push(t("badge.cached"));
  if (result.lastSuccessAtEpochMs) {
    parts.push(
      t("badge.lastSuccess", {
        time: formatEpochDateTime(result.lastSuccessAtEpochMs),
      }),
    );
  }
  if (result.previousState && result.previousState !== "current") {
    parts.push(
      t("badge.prevResult", {
        state: t(UPDATE_STATE_KEYS[result.previousState]),
      }),
    );
  }
  return parts.length > 0 ? parts.join(" · ") : undefined;
}

export function withUpdateAnomalies(
  anomalies: AnomalySummary,
  skills: UpdateViewSkill[],
): AnomalyView {
  const pathMissing = anomalyGroup(
    skills
      .filter((skill) => skill.update === "path_missing")
      .map((skill) => skill.name),
  );
  const checkFailed = anomalyGroup(
    skills
      .filter((skill) => skill.update === "error")
      .map((skill) => skill.name),
  );
  return {
    ...anomalies,
    total: anomalies.total + pathMissing.count + checkFailed.count,
    pathMissing,
    checkFailed,
  };
}

export function computeUpdateSummary(skills: UpdateViewSkill[]): UpdateSummary {
  const candidates: UpdateViewSkill[] = [];
  const skipped: UpdateSkipItem[] = [];

  for (const skill of skills) {
    if (skill.management === "unmanaged" || skill.sourceType === "skillhub-pack") continue;
    if (skill.management === "copy_only") {
      skipped.push(skip(skill, "copy_only", "detail.copyOnly"));
      continue;
    }
    if (skill.localModification === "modified") {
      skipped.push(skip(skill, "local_modified", "detail.localModified"));
      continue;
    }
    if (skill.localModification === "unknown") {
      skipped.push(skip(skill, "local_unknown", "detail.localUnknown"));
      continue;
    }
    switch (skill.update) {
      case "update":
        candidates.push(skill);
        break;
      case "path_missing":
        skipped.push(
          skip(
            skill,
            "path_missing",
            "detail.pathMissing",
            skill.updateResult?.note ?? null,
          ),
        );
        break;
      case "error":
        skipped.push(
          skip(
            skill,
            "error",
            "detail.checkFailed",
            skill.updateResult?.error?.message ?? null,
          ),
        );
        break;
      case "unknown": {
        const reason =
          skill.updateResult?.unknownReason === "not_checked"
            ? "not_checked"
            : "unknown";
        skipped.push(
          skip(
            skill,
            reason,
            "detail.unableToCheck",
            skill.updateResult?.note ?? null,
          ),
        );
        break;
      }
      case "current":
        break;
    }
  }

  return { candidates, skipped };
}

function skip(
  skill: UpdateViewSkill,
  reason: UpdateSkipReason,
  detailKey: UpdateDetailKey,
  detail: string | null = null,
): UpdateSkipItem {
  return {
    name: skill.name,
    reason,
    labelKey: UPDATE_SKIP_KEYS[reason],
    detail,
    detailKey,
  };
}

export function anomalyGroup(examples: string[]): AnomalyGroup {
  return { count: examples.length, examples: examples.slice(0, 3) };
}
