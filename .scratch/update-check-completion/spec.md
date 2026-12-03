# Update check：集中完成观察

Status: implemented and verified
Date: 2026-12-03
Review baseline: `f826707`

## 目标与范围

用户完成并提交前两个架构候选后，选择继续原报告候选 03：让 Check attempt
的完成观察由现有 Update check module 承担。沿用保持现有行为的重构方向。

目前 `use-skill-row-actions.ts` 同时读取 run 与 report 缓存，知道通知可能滞后、
快速完成可能合并状态，并用 Scope/revision/name 拼出错误结果。这些知识属于
Update check module；行操作应只表达“开始检查此 Skill”和“显示检查结果”。

本轮保持局部：前端完成观察及调用链整理，不扩展后端混合来源调度（候选 04），
不增加 UI 功能，不建立全局 UI store，不改 IPC 或 Query 缓存发布规则。
采用 GLOSSARY 已有的 Update check、Check attempt、Invalidated check、Scope、
Project 和 Last check；遵守 ADR-0007/0010/0015，检查保持只读且独立于
ADR-0008 的 Mutation surface。没有新增领域词汇或 ADR 的需要。

## 职责与 interface

| 所有者 | 职责 |
| --- | --- |
| `lib/update-check-lifecycle.ts` | 保留去重、revision 判断、原 Scope 发布与失效；新增完成观察，统一解释 pending、请求错误与报告中同名 Skill 错误 |
| `hooks/use-updates.ts` | 保留共享检查入口；在同一 module 内封装 React 订阅与通知时序，向行操作交付完成结果 |
| `hooks/use-skill-row-actions.ts` | 保留目录操作、当前检查名称、开始检查、局部错误提示与关闭；不再理解 Query key、报告合并或完成通知时序 |
| `SkillListPane` / `App` | 保留 Scope/revision 列表身份、操作禁用、菜单和页面状态；删除仅为行操作解释完成所传递的状态依赖 |

设计方向：

1. `start` / `mutate` 继续同步返回 boolean。忙碌或 revision 无效时拒绝启动，
   调用方不会创建局部“正在检查”状态。
2. lifecycle 提供完成观察：输入 Scope、revision、Skill name，返回 pending
   或已结束及其错误。规则从现有行操作原样收回，不把缓存槽暴露给调用方。
3. React adapter 负责订阅现有 run/report 数据，并在判断完成时读取当前
   同步状态，处理 pending 通知尚未到达和快速完成被合并的情形。
   行操作只收到所观察 Skill 的完成通知，再清理局部忙碌状态并显示错误。
4. 完成观察注册于当前列表生命周期；卸载、Scope/revision 更换与停止观察
   后不再更新旧行状态。继续保留现有列表以 Scope/revision 为 key 的机制。
5. 自动检查、页头、详情、Agent view、Restore 后检查仍使用既有共享 lifecycle。
   本轮只迁移已存在的行内完成提示，不为其他入口新增提示行为。

具体 TypeScript 类型名、订阅实现与私有辅助函数留作实现细节。
选择的 seam 是现有 Update check module 的完成观察 interface；现有 Tauri
和 Fake backend adapter 继续提供外部检查结果，无需新增网络 adapter。

## 必须保留的行为

- 同一 QueryClient、Scope、revision 至多一个运行中的检查；不同 Scope 或
  新 revision 可以独立启动。触发检查仍发送完整 Skill ID，报告仍按 name 匹配。
- 全局 revision 使用 undefined，未显式提供 revision 的项目入口使用 initial。
  不改变生命周期对缺失 Project 列表、已移除项目和持久 revision 的判断。
- 检查完成先按既有规则发布报告，再结束 pending。全量报告替换，单 Skill
  报告合并；仅全量检查更新 Last check/Last full attempt 与持久摘要查询。
  全量请求失败仍记录本次尝试时间，单 Skill 失败不改变全量检查时间。
- 结果 Scope/revision 不匹配、后端 invalidated 或已 Relocate/Forget 的回应
  不发布报告；旧回应不清理新 revision 的 pending。切换当前 Scope 本身不
  使检查无效，合法迟到回应仍发布到原 Scope。
- 行内观察先检查当前 run 是否 pending，再取 run.error，最后按 Skill name
  从当前合并报告中取 error。没有错误时结束局部忙碌状态，不显示成功提示。
  不改为只读取本次 response 的 report，也不改为按 Skill ID 查报告。
- 这是保持现有缓存观察语义的重构，**不新增“每次检查独有的 Promise 结果”**。
  空报告未覆盖的旧行、当前缓存被后续检查/刷新改写等情况，继续遵循现有
  merged report 与 run 槽的规则；本轮不顺带修复或重新定义这些行为。
  后端 invalidated/不匹配回应而前端 revision 尚未失效时，也保留旧报告的
  name 错误观察。若新检查在完成 effect 消费结果前启动，仍等新 pending
  结束；不从 lifecycle 的 finally 同步通知行操作。
- React 通知延迟或快速完成合并状态时，不能提前把刚启动的检查判定为结束，
  也不能因为没有渲染到 pending 就遗漏失败提示。
- 目录打开、菜单交互、当前行名称、错误优先级、提示关闭和下一次操作清除
  提示等行为保持一致。
- 行被筛选隐藏时，观察仍针对完整 Scope 报告；列表以 Scope 与 revision
  为 key 重新挂载时，旧局部提示丢弃。共享 pending 继续供按钮禁用与 spinner
  使用，不因移除完成 effect 的唤醒参数而改变展示规则。

## 测试与实施计划

1. 在生产与调用方共用的 lifecycle interface 上补完成观察测试：pending、
   请求错误优先、单 Skill 报告错误、空报告保留合并结果、成功和无匹配项。
2. 在 React adapter / 行操作调用路径覆盖立即成功/失败、通知延迟、连续检查、
   重复拒绝启动、过滤隐藏发起行、观察停止与卸载。Fake backend 控制响应，
   使用真实 QueryClient。
3. 复用既有共享 hook 的去重、原 Scope 发布、Relocate/Forget、新 revision 和
   Invalidated check 测试；补齐错误观察所需断言，不维护另一套缓存实现。
4. 保留 App 行操作集成测试，新增立即完成且 report 内含单 Skill error 的场景，
   以及检查期间切换 Scope 后旧失败不出现在新列表的场景。
5. 移除行操作对 QueryClient、CheckRunState、run/report key 的直接依赖；删除
   列表调用链中纯粹用于唤醒完成 effect 的参数。
6. 运行相关测试、完整前端测试、TypeScript / production build 与 diff 检查。
   本轮无 Rust 改动时不重复后端全量测试。

验收不以新增文件或缩短行数衡量。删除加深后的完成观察能力，会使缓存组合、
错误解释与 React 通知规则重新散回调用方，说明 module 提供 depth；行操作
以更小 interface 获得 leverage，规则与测试的 locality 更集中。只包一层
getter、仍让行操作理解两个缓存槽和通知时序，不符合本轮目标。

## 实施结果

用户整体确认方案后完成实施：

- `UpdateCheckLifecycle.readSkillCheck` 集中解释当前 run 与合并报告中的
  同名 Skill 错误，保持请求错误优先和 pending 判断。
- `useSkillCheckCompletion` 持有 run/report 订阅，在 effect 内重新读取当前
  状态后通知调用方。与 `useCheckUpdates` 共用 revision 归一化和 run 订阅。
- 行操作通过完成回调清理 checkingName、显示错误，移除了 QueryClient、
  Query key 和报告类型依赖；列表调用链删除 checkError 等完成唤醒参数。
- 新增 16 项回归测试，包括通知延迟、快速完成、合并报告旧错误、无效或
  不匹配回应、连续检查、停止观察与卸载、过滤隐藏行和切换 Scope 后迟到失败。
  测试使用真实 QueryClient 与现有 Fake backend，显式控制通知交付时机。
- 最终差异复核确认后端、IPC、检查发布与失效逻辑未变。

## 验证结果

- 实施前相关基线：4 files、36 tests passed。
- `pnpm test src/hooks/use-updates.test.tsx src/App.row-actions.test.tsx
  src/App.project-check-lifecycle.test.tsx src/hooks/use-auto-update-check.test.tsx`：
  4 files、52 tests passed。
- `pnpm test`：54 files、563 tests passed。
- `pnpm build`：TypeScript 与 Vite production build 通过；Vite 提示主 bundle
  超过 500 kB 的体积警告。
- `git diff --check`：通过。
- 本轮没有 Rust 改动，未重复后端测试。
