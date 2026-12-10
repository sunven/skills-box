import type { LeafKeys } from "../i18n/catalog";
import type { marketplace as marketplaceCatalog } from "../i18n/locales/zh-CN/marketplace";
import type { AppError, InventorySkill } from "./types";
import type { CliCommandPreview } from "./cli-commands";

/** Sort/filter picks; `labelKey` is translated by the view at render. */
export const marketplaceSortOptions = [
  { value: "score", labelKey: "sort.score" },
  { value: "trending", labelKey: "sort.trending" },
  { value: "downloads", labelKey: "sort.downloads" },
  { value: "updated_at", labelKey: "sort.updated_at" },
] as const satisfies readonly {
  value: string;
  labelKey: LeafKeys<typeof marketplaceCatalog>;
}[];
export type MarketplaceSort = (typeof marketplaceSortOptions)[number]["value"];

export const marketplaceApiKeyOptions = [
  { value: "all", labelKey: "apiKey.all" },
  { value: "required", labelKey: "apiKey.required" },
  { value: "none", labelKey: "apiKey.none" },
] as const satisfies readonly {
  value: string;
  labelKey: LeafKeys<typeof marketplaceCatalog>;
}[];
export type MarketplaceApiKeyFilter = (typeof marketplaceApiKeyOptions)[number]["value"];

export interface MarketplaceCategory {
  key: string;
  name: string;
}

export interface MarketplaceCoordinate {
  source: "skillhub" | "clawhub";
  namespace: string;
  slug: string;
}
export interface MarketplaceSkill {
  coordinate: MarketplaceCoordinate;
  name: string;
  publisher: string;
  description: string;
  version: string;
  officialUrl: string;
  stars: number | null;
  downloads: number | null;
}
export interface MarketplaceListing {
  skills: MarketplaceSkill[];
  total: number;
  page: number;
  pageSize: number;
}
export interface MarketplaceDetail extends MarketplaceSkill {
  markdown: string;
  originalName: string | null;
  installError: AppError | null;
  requirements: string[];
}
export interface MarketplaceFileEntry {
  path: string;
  sizeBytes: number;
}
export interface MarketplaceFiles {
  coordinate: MarketplaceCoordinate;
  version: string;
  files: MarketplaceFileEntry[];
}
export interface MarketplaceCli {
  available: boolean;
  path: string | null;
  version: string | null;
  error: AppError | null;
  installCommand: string;
  instructionsUrl: string;
}
export interface MarketplacePreview {
  detail: MarketplaceDetail;
  commands: CliCommandPreview;
}
export const marketplaceKey = (coordinate: MarketplaceCoordinate) =>
  `${coordinate.source}:@${coordinate.namespace}/${coordinate.slug}`;
export const marketplaceAddress = (coordinate: MarketplaceCoordinate) =>
  `@${coordinate.namespace}/${coordinate.slug}`;

/** The installed row for one marketplace coordinate, if any. */
export function findInstalledSkill(
  skills: InventorySkill[] | undefined,
  sourceType: "skillhub" | "clawhub",
  address: string,
): InventorySkill | undefined {
  return skills?.find(
    (skill) => skill.sourceType === sourceType && skill.source === address,
  );
}

/** Sources whose installations are app-owned marketplace records with a pinned reference. */
export const isMarketplaceRecordSource = (sourceType?: string | null) =>
  sourceType === "skillhub" || sourceType === "clawhub";

/** Sources removed natively without a CLI: marketplace records and pack workflows. */
export const isNativeSkillSource = (sourceType?: string | null) =>
  isMarketplaceRecordSource(sourceType) || sourceType === "skillhub-pack";
