export const plugin = {
  action: {
    add_market: "添加市场",
    sync_market: "同步市场",
    remove_market: "移除市场",
    install: "安装",
    enable: "启用",
    disable: "禁用",
    update: "更新",
    reinstall: "重新安装",
    uninstall: "卸载",
  },
  host: {
    codex: "Codex",
    claude: "Claude Code",
  },
  outcome: {
    succeeded: "已完成并核对",
    conflict: "确认已失效",
    partial: "部分完成",
    failed: "执行失败",
    needs_host: "需要宿主处理",
    unconfirmed: "结果待核对",
  },
  layer: {
    user: "全局",
    project: "项目共享",
    local: "仅自己在此项目",
  },
} as const;
