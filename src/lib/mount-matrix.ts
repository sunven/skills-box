import type { LeafKeys } from "../i18n/catalog";
import type { attachment } from "../i18n/locales/zh-CN/attachment";
import type {
  AgentAttachment,
  InventoryAgent,
  InventorySkill,
  UpdateViewSkill,
} from "./types";

export type MatrixSort = "name" | "recent";

export interface MatrixColumn {
  /** Primary agent id used for a new attach. */
  agentId: string;
  displayName: string;
  globalSkillsDir: string | null;
  /** Primary id first; folds the legacy Codex directory into the Codex column. */
  attachmentAgentIds: string[];
}

export type MatrixCellMode = AgentAttachment["mode"] | "missing";

/** The `reason.*` half of the attachment catalog, which a cell may name. */
export type AttachmentReasonKey = Extract<
  LeafKeys<typeof attachment>,
  `reason.${string}`
>;

export interface MatrixCell {
  mode: MatrixCellMode;
  attachment: AgentAttachment | null;
  action: "attach" | "detach" | "none";
  /** Catalog key for the read-only tooltip; the view translates it at render. */
  reasonKey: AttachmentReasonKey | null;
}

export interface MatrixRow {
  skill: UpdateViewSkill;
  cells: MatrixCell[];
  /** True when the row can attach and at least one attachable column is empty. */
  gap: boolean;
}

export interface MatrixModel {
  columns: MatrixColumn[];
  rows: MatrixRow[];
  gapCount: number;
}

const LEGACY_CODEX = "codex-legacy";
const CODEX = "codex";

/**
 * Columns are the Scope's attachable agents. Universal/shared agents read the
 * canonical store directly and never get a column. The legacy Codex directory
 * is folded into the Codex column, matching AgentView.attachment_ids.
 */
export function matrixColumns(agents: InventoryAgent[]): MatrixColumn[] {
  const byId = new Map<string, InventoryAgent>();
  for (const agent of agents) {
    if (agent.id === "universal" || agent.universal || agent.shared) continue;
    if (!agent.detected) continue;
    if (!byId.has(agent.id)) byId.set(agent.id, agent);
  }

  const codex = byId.get(CODEX);
  const legacy = byId.get(LEGACY_CODEX);
  const columns: MatrixColumn[] = [];
  for (const agent of byId.values()) {
    if (agent.id === LEGACY_CODEX && codex) continue;
    const attachmentAgentIds =
      agent.id === CODEX && legacy
        ? [agent.id, LEGACY_CODEX]
        : [agent.id];
    columns.push({
      agentId: agent.id,
      displayName: agent.displayName,
      globalSkillsDir: agent.globalSkillsDir,
      attachmentAgentIds,
    });
  }
  return columns.sort((left, right) =>
    left.displayName.localeCompare(right.displayName),
  );
}

export function canAttachSkill(skill: InventorySkill): boolean {
  return skill.management === "managed" && skill.canonicalPath !== null;
}

function findAttachment(
  byAgentId: ReadonlyMap<string, AgentAttachment>,
  agentIds: string[],
): AgentAttachment | null {
  for (const agentId of agentIds) {
    const found = byAgentId.get(agentId);
    if (found) return found;
  }
  return null;
}

function cellFor(
  skill: InventorySkill,
  byAgentId: ReadonlyMap<string, AgentAttachment>,
  column: MatrixColumn,
): MatrixCell {
  const attachment = findAttachment(byAgentId, column.attachmentAgentIds);
  if (attachment) {
    if (attachment.mode === "broken") {
      return {
        mode: "broken",
        attachment,
        action: "none",
        reasonKey: "reason.broken",
      };
    }
    if (attachment.mode === "native") {
      return {
        mode: "native",
        attachment,
        action: "none",
        reasonKey: "reason.native",
      };
    }
    if (attachment.detachable) {
      return {
        mode: attachment.mode,
        attachment,
        action: "detach",
        reasonKey: null,
      };
    }
    return {
      mode: attachment.mode,
      attachment,
      action: "none",
      reasonKey: "reason.notDetachable",
    };
  }

  if (skill.management === "unmanaged") {
    return {
      mode: "missing",
      attachment: null,
      action: "none",
      reasonKey: "reason.unmanaged",
    };
  }
  if (skill.management === "copy_only") {
    return {
      mode: "missing",
      attachment: null,
      action: "none",
      reasonKey: "reason.copyOnly",
    };
  }
  if (!skill.canonicalPath) {
    return {
      mode: "missing",
      attachment: null,
      action: "none",
      reasonKey: "reason.missingCanonical",
    };
  }
  return {
    mode: "missing",
    attachment: null,
    action: "attach",
    reasonKey: null,
  };
}

export function buildMatrix(
  skills: UpdateViewSkill[],
  agents: InventoryAgent[],
): MatrixModel {
  const columns = matrixColumns(agents);
  const rows = skills.map((skill) => {
    const byAgentId = new Map<string, AgentAttachment>();
    for (const attachment of skill.attachments) {
      if (!byAgentId.has(attachment.agentId)) {
        byAgentId.set(attachment.agentId, attachment);
      }
    }
    const cells = columns.map((column) => cellFor(skill, byAgentId, column));
    const gap =
      canAttachSkill(skill) && cells.some((cell) => cell.mode === "missing");
    return { skill, cells, gap };
  });
  return {
    columns,
    rows,
    gapCount: rows.filter((row) => row.gap).length,
  };
}

export function sortMatrixRows(
  rows: MatrixRow[],
  sort: MatrixSort,
): MatrixRow[] {
  return [...rows].sort((left, right) => {
    if (sort === "name") {
      return left.skill.name.localeCompare(right.skill.name);
    }
    const leftUpdated = left.skill.updatedAt;
    const rightUpdated = right.skill.updatedAt;
    if (leftUpdated && rightUpdated) {
      const byUpdated = rightUpdated.localeCompare(leftUpdated);
      if (byUpdated !== 0) return byUpdated;
    } else if (leftUpdated) {
      return -1;
    } else if (rightUpdated) {
      return 1;
    }
    return left.skill.name.localeCompare(right.skill.name);
  });
}

export function filterGapRows(
  rows: MatrixRow[],
  gapsOnly: boolean,
): MatrixRow[] {
  return gapsOnly ? rows.filter((row) => row.gap) : rows;
}

const MODE_KEYS = {
  link: "cell.link",
  copy: "cell.copy",
  native: "cell.native",
  broken: "cell.broken",
  missing: "cell.missing",
} as const satisfies Record<MatrixCellMode, LeafKeys<typeof attachment>>;

export function matrixCellKey(cell: MatrixCell) {
  if (cell.mode === "missing" && cell.action === "attach") {
    return "cell.missing_attachable" as const;
  }
  return MODE_KEYS[cell.mode];
}
