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
} as const;
