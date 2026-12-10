export const update = {
  state: {
    current: "已是最新",
    update: "可更新",
    unknown: "未知",
    error: "检查失败",
    path_missing: "源路径缺失",
  },
  skip: {
    local_modified: "本地改动",
    local_unknown: "本地改动?",
    unknown: "未知",
    not_checked: "未检查",
    path_missing: "源路径缺失",
    error: "检查失败",
    copy_only: "仅副本",
  },
  localModification: {
    clean: "干净",
    modified: "本地改动",
    unknown: "本地改动?",
    noneDetected: "未检测到改动",
  },
  badge: {
    pathMissingNote: "来源中已找不到该 skill，可能已被删除或移动。",
    cached: "缓存结果",
    lastSuccess: "上次成功检查：{{time}}",
    prevResult: "上次结果：{{state}}",
  },
  detail: {
    copyOnly: "仅副本没有 canonical 目录，不可更新。",
    localModified: "检测到本地改动，需确认后单独更新。",
    localUnknown: "无法确认本地改动，需确认后单独更新。",
    pathMissing: "来源中已找不到该 skill，更新已禁用。",
    checkFailed: "检查失败，保留上次结果。",
    unableToCheck: "无法检查更新。",
  },
} as const;
