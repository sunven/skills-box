export const attachment = {
  mode: {
    link: "链接",
    copy: "副本",
    native: "共享",
    broken: "断链",
  },
  cell: {
    link: "已挂载（链接）",
    copy: "已挂载（副本）",
    native: "共享 canonical",
    broken: "断链",
    missing: "未挂载",
    missing_attachable: "未挂载，可挂载",
  },
  row: {
    brokenNote: "链接目标缺失；只读提示，不自动修复。",
    nativeNote: "共享 canonical store，不产生独立挂载。",
    detachAria: "断开 {{name}}",
    detach: "断开",
  },
} as const;
