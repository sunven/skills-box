import { describe, expect, it } from "vitest";
import { en } from "./locales/en";
import { zhCN } from "./locales/zh-CN";

type LeafMap = Map<string, string>;

function collectLeaves(value: unknown, prefix: string, into: LeafMap): void {
  if (typeof value === "string") {
    into.set(prefix, value);
    return;
  }
  if (value && typeof value === "object") {
    for (const [key, child] of Object.entries(value)) {
      collectLeaves(child, prefix ? `${prefix}.${key}` : key, into);
    }
  }
}

function leavesOf(catalog: unknown): LeafMap {
  const into: LeafMap = new Map();
  collectLeaves(catalog, "", into);
  return into;
}

const zhLeaves = leavesOf(zhCN);
const enLeaves = leavesOf(en);

/**
 * ADR-0045: "English coverage comes from catalog parity checks and direct
 * catalog assertions." Parity is also enforced at compile time by
 * `satisfies Catalog<typeof zhCN.X>`; these assertions pin the runtime shape
 * and the glossary wording that review found drifting.
 */
describe("en catalog", () => {
  it("mirrors every reference key at runtime", () => {
    expect([...enLeaves.keys()].sort()).toEqual([...zhLeaves.keys()].sort());
  });

  it("gives every key non-empty copy", () => {
    for (const [key, value] of enLeaves) {
      expect(value.trim(), key).not.toBe("");
    }
  });

  it("uses the glossary canonical terms where the Chinese label deliberately differs", () => {
    expect(en.discovery.installation.stale).toBe("Stale lock entry");
    expect(en.detail.hash.collapseAria).toBe("Collapse full fingerprint");
    expect(en.detail.hash.expandAria).toBe("View full fingerprint");
    expect(en.detail.meta.installationBaseline).toBe("Baseline fingerprint");
    expect(en.attachment.row.nativeNote).toBe(
      "Shared canonical store; no separate attachment.",
    );
    // 「安装记录」 translates to the canonical "lock entry", never a literal rendering.
    for (const [key, value] of enLeaves) {
      expect(value, key).not.toMatch(/installation records?/i);
    }
  });

  it("does not drift to glossary avoid terms", () => {
    for (const [key, value] of enLeaves) {
      // Baseline fingerprint avoids "hash"; Install target avoids "target agents".
      expect(value, key).not.toMatch(/\bhash\b/i);
      expect(value, key).not.toMatch(/\btarget agents?\b/i);
    }
  });
});
