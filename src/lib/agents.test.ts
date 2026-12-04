import { describe, expect, it } from "vitest";
import {
  LEGACY_COMPAT_AGENT_ID,
  hidesLegacyMountTargets,
  withoutLegacyIds,
  withoutLegacyTargets,
} from "./agents";

describe("legacy compatibility mount target", () => {
  it("hides the legacy target only for actions that create new mounts", () => {
    for (const action of ["attach", "restore", "copy_to_project"] as const) {
      expect(hidesLegacyMountTargets(action)).toBe(true);
    }
    for (const action of [
      "detach",
      "uninstall_agents",
      "uninstall",
      "update",
      "clean_records",
    ] as const) {
      expect(hidesLegacyMountTargets(action)).toBe(false);
    }
  });

  it("filters the legacy target out of agent lists without dropping others", () => {
    const agents = [
      { id: "codex", displayName: "Codex" },
      { id: LEGACY_COMPAT_AGENT_ID, displayName: "Codex（旧目录）" },
      { id: "claude-code", displayName: "Claude Code" },
    ];
    expect(withoutLegacyTargets(agents).map((agent) => agent.id)).toEqual([
      "codex",
      "claude-code",
    ]);
    expect(withoutLegacyTargets([])).toEqual([]);
  });

  it("filters the legacy id out of initial selections", () => {
    expect(withoutLegacyIds(["codex", LEGACY_COMPAT_AGENT_ID, "claude-code"])).toEqual([
      "codex",
      "claude-code",
    ]);
    expect(withoutLegacyIds([LEGACY_COMPAT_AGENT_ID])).toEqual([]);
  });
});
