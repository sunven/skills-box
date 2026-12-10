import type { Catalog } from "../../catalog";
import type { zhCN } from "../zh-CN";

export const marketplace = {
  stats: {
    stars: "Stars",
    downloads: "Downloads",
    unavailable: "Not provided by the platform",
    description: "{{label}}: {{value}}",
  },
  summary: {
    search: "Search \"{{keyword}}\"",
    default: "Default catalog",
    page: " · {{sort}} · {{total}} items · Page {{page}}",
    suffix: " · {{label}}",
    noDescription: "No description provided by the platform.",
    boardSearch: "Search \"{{keyword}}\" · {{num}} results (up to 200)",
    board: "{{view}} · {{total}} browsable entries · Page {{page}}",
    metricSuffix: " · {{metric}}",
  },
  sort: {
    score: "All",
    trending: "Trending",
    downloads: "Downloads",
    updated_at: "Recently added",
  },
  apiKey: {
    all: "Any API key status",
    required: "API key required",
    none: "No API key needed",
  },
  view: {
    allTime: "All-time board",
    trending: "24-hour trending board",
    hot: "Hot board",
  },
  metric: {
    allTime: "All-time installs",
    trending: "24-hour installs",
    hot: "Installs in the last hour",
  },
  clawhub: {
    sort: {
      recommended: "Recommended",
      updated: "Recently updated",
      downloads: "Downloads",
    },
    version: "v{{version}}",
    versionLatest: "v{{version}} (latest)",
    metric: {
      downloads: "Downloads",
      installs: "Installs",
      stars: "Stars",
    },
  },
} as const satisfies Catalog<typeof zhCN.marketplace>;
