# 源路径缺失技能的一键清理

Status: resolved
Design: approved
Implementation: complete
Validation: passed
Date: 2026-12-01

## 目标

更新检查会把「上游来源还在、但记录的 skillPath 已不存在」的受管技能标为「源路径缺失」。这些技能本地仍可正常使用，但永远无法再更新，目前只能在列表中手动勾选卸载。提供一个一键清理入口，把当前 Scope 的全部源路径缺失技能一次卸载。

## 已确定的范围

- 只处理源路径缺失（`path_missing`）的受管技能。断链、本地改动、未受管、检查失败等其他异常不改变现有行为。
- 「清理」采用 Uninstall 语义：删除技能本体（canonical 或副本）、全部 Agent 挂载与 Lock 记录。它不是「清理记录」（后者保留技能文件）。
- 限定当前 Scope（全局或当前项目），不跨 Scope。
- 入口在异常弹窗的「源路径缺失」卡片：「处理」按钮，与「失效 lock 条目」卡片同构。
- 目标集合是当前 Scope 更新检查结果中的全部源路径缺失技能，全部预选，直接交接给共享的批量卸载对话框（`BatchDialog`，`action=uninstall`）；不新建中间选择对话框。
- 保留 `BatchDialog` 的「完全卸载 / 按 Agent 移除」切换，默认完全卸载；用户显式切换属于知情选择。
- 不额外重检缺失状态：预览与执行由既有服务端版本化预览、重规划与 revision 校验兜底；来源路径恢复不阻止用户已确认的卸载。
- 本地改动不阻止清理：既有批量卸载预览会展示本地改动警告，备份快照照常生成。
- 零后端改动：复用 `preview_batch` / `start_batch` 的 uninstall 动作；无新 IPC 命令、无原生 Lock 写入。

## 交互与交接

- 异常弹窗新增 `onProcessPathMissing` 回调：关闭异常弹窗，构造 `BatchSelection{action:"uninstall", skills: 全部缺失技能 id}`，交给 App 级 `BatchDialog`。
- 只在 `pathMissing.count > 0` 时提供「处理」按钮。
- `BatchDialog` 展示当前 Scope 标签、目标清单与既有预览、确认、备份、结果、重试、停止能力，行为与列表工具栏的批量卸载完全一致。

## 验收清单

1. 异常弹窗「源路径缺失」卡片有「处理」；点击后异常弹窗关闭，`BatchDialog` 以 `action=uninstall`、全部缺失技能预选打开，Scope 标签正确。
2. 预览列出全部目标，含「本地改动」警告；需勾选删除确认；执行结果、备份、重试、停止与既有批量卸载一致。
3. 仅副本（copy-only）的行在更新投影中恒为「未知」，不会成为源路径缺失目标；它们仍可通过常规批量卸载处理，本功能不改变该行为。
4. 预览/执行期间目标已变化（消失、被外部修改）由既有 revision 校验与服务端重规划跳过或拒绝并要求重新预览；来源路径恢复不额外拦截。
5. Global 与 Project 各自只清理自己 Scope 的缺失技能。
6. 前端新增一条 App 级测试覆盖 异常弹窗 → 处理 → 预览 → 确认 → 卸载成功；全量前端测试通过；Rust 无改动。
7. GLOSSARY 区分「清理缺失技能」与「清理记录」；ADR-0041 记录语义选择。

## 设计树

- 清理语义：已确定，Uninstall（否决：断来源保留文件、仅静默提示）。
- 作用范围：已确定，当前 Scope。
- 入口与交接：已确定，异常弹窗卡片「处理」直通共享 `BatchDialog`，全量预选。
- 对话框内模式切换：已确定，保留，默认完全卸载。
- 状态漂移：已确定，不额外重检，沿用 revision 与服务端重规划。
- 本地改动：已确定，列出并警告，不阻止。
- 文档：已确定，spec + GLOSSARY + ADR-0041。
- 共享理解与最终设计确认：已完成，用户两轮均回答「按推荐」。

## 现有约束

- [ADR-0001](../../docs/adr/0001-cli-mutations-native-reads.md)：变更走 CLI；卸载沿用 CLI，不新增原生写入。
- [ADR-0021](../../docs/adr/0021-batch-operation-lifecycle.md)：批量任务的注册、单写许可、项间停止语义照旧。
- [ADR-0022](../../docs/adr/0022-unmanaged-uninstall.md) / [ADR-0023](../../docs/adr/0023-uninstall-dependency-boundary.md)：卸载资格不因源路径缺失受限，已有批量卸载测试覆盖（`batch/tests.rs`、`App.batch.test.tsx`）。
- [ADR-0027](../../docs/adr/0027-stale-record-cleanup-boundary.md)：清理记录是记录级异常的原生锁写例外；本功能复用常规卸载写入路径，不扩大该例外。

## 访谈记录

### Round 1

用户回答「按推荐」：清理 = 卸载语义；只作用于当前 Scope；入口在异常弹窗；走预览确认与标准备份；本地改动一并清理但列出标注。

### Round 2

用户回答「按推荐」：「处理」直通共享 `BatchDialog` 全量预选；保留 Agent 移除切换；不额外重检状态漂移；交付 spec + glossary + ADR；新增 App 级测试并手测真实流程。

### 最终设计确认

设计树已空，用户确认按推荐进入文档与实现；文档先行，实现待确认。

## Implementation result

2026-12-01：用户确认后完成实现。

- `src/components/anomaly-panel.tsx`：「源路径缺失」卡片新增「处理」按钮（无障碍名「清理源路径缺失技能」），仅 `pathMissing.count > 0` 时渲染；更新弹窗副标题与底部说明。
- `src/App.tsx`：`onProcessPathMissing` 关闭异常弹窗并以 `{action:"uninstall", skills: 当前 Scope 全部 path_missing 技能}` 打开共享 `BatchDialog`；Scope 标签、预览、确认、备份、结果、重试、停止全部复用既有实现。
- 零后端改动：无新 IPC 命令、无 Rust 变更。
- 测试：新增 `src/App.path-missing-cleanup.test.tsx`（预选、局部改动警告、确认卸载、计数刷新；无缺失时隐藏入口）。全量前端 542 项测试与 `tsc --noEmit` 通过。
- 手动验证：`preview.html` 异常 7 → 处理 → 批量卸载（已选 1）→ 确认 → 「卸载完成 / 已卸载」+ 备份路径，横幅异常数降为 6。
