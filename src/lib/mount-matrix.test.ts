import { describe, expect, it } from "vitest";
import {
  buildMatrix,
  canAttachSkill,
  filterGapRows,
  matrixCellKey,
  matrixColumns,
  sortMatrixRows,
} from "./mount-matrix";
import type { InventoryAgent } from "./types";
import {
  attachment,
  claudeAgent,
  codexAgent,
  makeUpdateViewSkill,
} from "../test/inventory-fixtures";

const qoderAgent: InventoryAgent = {
  id: "qoder",
  displayName: "Qoder",
  universal: false,
  shared: false,
  globalSkillsDir: "~/.qoder/skills",
  origin: "catalog",
  detected: true,
};

const legacyCodexAgent: InventoryAgent = {
  id: "codex-legacy",
  displayName: "Codex（旧目录）",
  universal: false,
  shared: false,
  globalSkillsDir: "~/.codex/skills",
  origin: "builtin",
  detected: true,
};

const attachableCodexAgent: InventoryAgent = {
  id: "codex",
  displayName: "Codex",
  universal: false,
  shared: false,
  globalSkillsDir: "~/.codex/skills",
  origin: "catalog",
  detected: true,
};

const undetectedAgent: InventoryAgent = {
  id: "undetected",
  displayName: "Undetected",
  universal: false,
  shared: false,
  globalSkillsDir: "~/.undetected/skills",
  origin: "user",
  detected: false,
};

describe("matrixColumns", () => {
  it("keeps only detected attachable agents and sorts by display name", () => {
    const columns = matrixColumns([
      claudeAgent,
      qoderAgent,
      codexAgent,
      undetectedAgent,
    ]);
    expect(columns.map((column) => column.agentId)).toEqual([
      "claude-code",
      "qoder",
    ]);
  });

  it("folds the legacy Codex directory into the Codex column", () => {
    const columns = matrixColumns([
      claudeAgent,
      attachableCodexAgent,
      legacyCodexAgent,
    ]);
    const codex = columns.find((column) => column.agentId === "codex");
    expect(codex?.attachmentAgentIds).toEqual(["codex", "codex-legacy"]);
    expect(columns.some((column) => column.agentId === "codex-legacy")).toBe(
      false,
    );
  });

  it("keeps a standalone legacy column when Codex itself is not attachable", () => {
    const columns = matrixColumns([legacyCodexAgent]);
    expect(columns).toHaveLength(1);
    expect(columns[0]?.agentId).toBe("codex-legacy");
    expect(columns[0]?.attachmentAgentIds).toEqual(["codex-legacy"]);
  });
});

describe("buildMatrix", () => {
  it("derives attach, detach and read-only cells", () => {
    const skill = makeUpdateViewSkill({
      name: "alpha",
      attachments: [
        attachment("claude-code", "link"),
        attachment("qoder", "copy"),
      ],
    });
    const model = buildMatrix([skill], [claudeAgent, qoderAgent]);
    expect(model.columns.map((column) => column.agentId)).toEqual([
      "claude-code",
      "qoder",
    ]);
    expect(model.rows[0]?.cells[0]).toMatchObject({
      mode: "link",
      action: "detach",
    });
    expect(model.rows[0]?.cells[1]).toMatchObject({
      mode: "copy",
      action: "detach",
    });
    expect(model.rows[0]?.gap).toBe(false);
    expect(model.gapCount).toBe(0);
  });

  it("marks missing cells as attachable only for managed skills with canonical", () => {
    const managed = makeUpdateViewSkill({ name: "managed" });
    const unmanaged = makeUpdateViewSkill({
      name: "unmanaged",
      management: "unmanaged",
      canonicalPath: null,
    });
    const copyOnly = makeUpdateViewSkill({
      name: "copy-only",
      management: "copy_only",
      canonicalPath: null,
      attachments: [attachment("claude-code", "copy")],
    });
    const noCanonical = makeUpdateViewSkill({
      name: "no-canonical",
      canonicalPath: null,
    });
    const model = buildMatrix(
      [managed, unmanaged, copyOnly, noCanonical],
      [qoderAgent],
    );
    expect(model.rows[0]?.cells[0]).toMatchObject({
      mode: "missing",
      action: "attach",
      reasonKey: null,
    });
    expect(model.rows[1]?.cells[0]).toMatchObject({
      action: "none",
      reasonKey: "reason.unmanaged",
    });
    expect(model.rows[2]?.cells[0]).toMatchObject({
      action: "none",
      reasonKey: "reason.copyOnly",
    });
    expect(model.rows[3]?.cells[0]).toMatchObject({
      action: "none",
      reasonKey: "reason.missingCanonical",
    });
  });

  it("treats broken and native attachments as read-only", () => {
    const broken = makeUpdateViewSkill({
      name: "broken",
      attachments: [attachment("qoder", "broken", undefined, false)],
    });
    const shared = makeUpdateViewSkill({
      name: "shared",
      attachments: [attachment("qoder", "native", undefined, false)],
    });
    const model = buildMatrix([broken, shared], [qoderAgent]);
    expect(model.rows[0]?.cells[0]).toMatchObject({
      mode: "broken",
      action: "none",
      reasonKey: "reason.broken",
    });
    expect(model.rows[1]?.cells[0]).toMatchObject({
      mode: "native",
      action: "none",
      reasonKey: "reason.native",
    });
  });

  it("matches a legacy Codex attachment through the Codex column", () => {
    const skill = makeUpdateViewSkill({
      name: "alpha",
      attachments: [attachment("codex-legacy", "link")],
    });
    const model = buildMatrix([skill], [attachableCodexAgent, legacyCodexAgent]);
    const cell = model.rows[0]?.cells[0];
    expect(cell?.mode).toBe("link");
    expect(cell?.action).toBe("detach");
    expect(cell?.attachment?.agentId).toBe("codex-legacy");
  });

  it("counts gaps only for rows that can attach", () => {
    const gap = makeUpdateViewSkill({ name: "gap" });
    const unmanaged = makeUpdateViewSkill({
      name: "unmanaged",
      management: "unmanaged",
      canonicalPath: null,
    });
    const model = buildMatrix([gap, unmanaged], [qoderAgent]);
    expect(model.gapCount).toBe(1);
    expect(model.rows[0]?.gap).toBe(true);
    expect(model.rows[1]?.gap).toBe(false);
  });
});

describe("sorting and filtering", () => {
  const rows = buildMatrix(
    [
      makeUpdateViewSkill({ name: "beta", updatedAt: "2026-01-01T00:00:00.000Z" }),
      makeUpdateViewSkill({ name: "alpha", updatedAt: "2026-02-01T00:00:00.000Z" }),
      makeUpdateViewSkill({ name: "gamma" }),
    ],
    [qoderAgent],
  ).rows;

  it("sorts by name by default", () => {
    expect(sortMatrixRows(rows, "name").map((row) => row.skill.name)).toEqual([
      "alpha",
      "beta",
      "gamma",
    ]);
  });

  it("sorts by update time with missing timestamps last", () => {
    expect(
      sortMatrixRows(rows, "recent").map((row) => row.skill.name),
    ).toEqual(["alpha", "beta", "gamma"]);
  });

  it("filters to gap rows", () => {
    const attached = makeUpdateViewSkill({
      name: "attached",
      attachments: [attachment("qoder", "link")],
    });
    const model = buildMatrix(
      [makeUpdateViewSkill({ name: "gap" }), attached],
      [qoderAgent],
    );
    expect(filterGapRows(model.rows, true).map((row) => row.skill.name)).toEqual(
      ["gap"],
    );
    expect(filterGapRows(model.rows, false)).toHaveLength(2);
  });
});

describe("helpers", () => {
  it("requires managed and canonical for attach", () => {
    expect(
      canAttachSkill(
        makeUpdateViewSkill({ name: "ok", canonicalPath: "~/.agents/skills/ok" }),
      ),
    ).toBe(true);
    expect(
      canAttachSkill(
        makeUpdateViewSkill({
          name: "copy",
          management: "copy_only",
          canonicalPath: null,
        }),
      ),
    ).toBe(false);
  });

  it("labels cells for accessibility", () => {
    const model = buildMatrix([makeUpdateViewSkill({ name: "alpha" })], [qoderAgent]);
    expect(matrixCellKey(model.rows[0]!.cells[0]!)).toBe("cell.missing_attachable");
  });
});
