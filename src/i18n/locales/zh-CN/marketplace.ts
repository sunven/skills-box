export const marketplace = {
  stats: {
    stars: "收藏",
    downloads: "下载量",
    unavailable: "平台未提供",
    description: "{{label}}：{{value}}",
  },
  summary: {
    search: "搜索「{{keyword}}」",
    default: "默认目录",
    page: " · {{sort}} · 共 {{total}} 项 · 第 {{page}} 页",
    suffix: " · {{label}}",
    noDescription: "平台未提供描述。",
    boardSearch: "搜索「{{keyword}}」 · 返回 {{num}} 项（最多 200 项）",
    board: "{{view}} · 榜单可浏览 {{total}} 项 · 第 {{page}} 页",
    metricSuffix: " · {{metric}}",
  },
  sort: {
    score: "全部",
    trending: "近期飙升",
    downloads: "下载量",
    updated_at: "最近上新",
  },
  apiKey: {
    all: "不限 API Key",
    required: "需要 API Key",
    none: "无需 API Key",
  },
  view: {
    allTime: "累计榜",
    trending: "24 小时趋势榜",
    hot: "热榜",
  },
  metric: {
    allTime: "累计安装量",
    trending: "24 小时安装量",
    hot: "最近一小时安装量",
  },
  clawhub: {
    sort: {
      recommended: "推荐",
      updated: "最近更新",
      downloads: "下载量",
    },
    version: "v{{version}}",
    versionLatest: "v{{version}}（latest）",
    metric: {
      downloads: "下载量",
      installs: "安装量",
      stars: "星标",
    },
  },
} as const;
