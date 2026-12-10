import type { LeafKeys } from "../i18n/catalog";
import type { marketplace } from "../i18n/locales/zh-CN/marketplace";
import type { InventorySnapshot } from "./types";

/** Board picks; `labelKey`/`metricKey` are translated by the view at render. */
export const skillsShViews = [
  { value: "all-time", labelKey: "view.allTime", metricKey: "metric.allTime" },
  { value: "trending", labelKey: "view.trending", metricKey: "metric.trending" },
  { value: "hot", labelKey: "view.hot", metricKey: "metric.hot" },
] as const satisfies readonly {
  value: string;
  labelKey: LeafKeys<typeof marketplace>;
  metricKey: LeafKeys<typeof marketplace>;
}[];
export type SkillsShView = (typeof skillsShViews)[number]["value"];
export interface SkillsShCoordinate { source: string; skillId: string }
export interface SkillsShSkill {
  coordinate: SkillsShCoordinate;
  name: string;
  installs: number | null;
  gitSource: string | null;
  officialUrl: string;
}
export interface SkillsShListing { skills: SkillsShSkill[]; total: number; page: number; hasMore: boolean }
export interface SkillsShFile { path: string; contents: string | null; sizeBytes: number }
export interface SkillsShSnapshot { files: SkillsShFile[] | null; hash: string | null }
export interface MarketplaceInstallSeed { source: string; name: string; origin: "skills-sh"; officialUrl: string }
export const skillsShKey = (coordinate: SkillsShCoordinate) => `${coordinate.source}/${coordinate.skillId}`;

function gitIdentity(source: string) {
  return source.replace(/^https:\/\/(?:www\.)?github\.com\//i, "").replace(/\/+$/, "").replace(/\.git$/i, "").toLowerCase();
}
export function skillsShInstallation(skill: SkillsShSkill, snapshot?: InventorySnapshot) {
  const sameName = snapshot?.skills.find((entry) => entry.name.toLowerCase() === skill.name.toLowerCase());
  const installed = sameName && sameName.management !== "unmanaged" && skill.gitSource &&
    ["github", "git"].includes(sameName.sourceType ?? "") && sameName.source &&
    gitIdentity(sameName.source) === gitIdentity(skill.gitSource) ? sameName : undefined;
  return { installed, collision: installed ? undefined : sameName };
}

export type MarketplaceSourceId = "skillhub" | "skills-sh" | "clawhub";
const SOURCE_KEY = "skills-box.marketplace-source";
export function readMarketplaceSource(): MarketplaceSourceId {
  try {
    const saved = localStorage.getItem(SOURCE_KEY);
    return saved === "skills-sh" || saved === "clawhub" ? saved : "skillhub";
  } catch { return "skillhub"; }
}
export function rememberMarketplaceSource(source: MarketplaceSourceId) {
  try { localStorage.setItem(SOURCE_KEY, source); } catch { /* Session selection still works. */ }
}
