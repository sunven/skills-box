# 挂载矩阵（Attachment matrix）

Status: accepted design (2026-12-07); implementation pending.
日期：2026-12-07。

来源：[功能脑暴 #1](../feature-ideas-2026-12-07/brainstorm.md) 与三轮 grill 决策。术语见 [GLOSSARY](../../GLOSSARY.md)：**Attachment matrix**、**Attachable agent**、**Universal agent**。

**目标**

在一个视图里看清当前 Scope 内每个 Skill 在哪些 Agent 上已挂载、以什么模式存在、哪些可挂载 Agent 缺失，并直接对单个单元格执行挂载或断开。矩阵是 Skills 页的第二个视图，不改变现有 attach／detach 语义。

**已确认决策**

- 只覆盖 Skills；MCP 与原生 Plugin 不进入矩阵。
- 只显示当前 Scope（Global 或一个 Project），跟随顶部 Scope 切换。
- Skills 页工具栏提供「列表／矩阵」切换；矩阵只替换中间列表，保留左侧筛选、搜索、右侧详情。
- 行 = 当前库存（包括 unmanaged、copy-only、path-missing/error）；不可操作行只读并解释原因。
- 列 = 当前 Scope 的挂载目标，与「挂载到…」对话框同源；排除 universal/shared，保留未挂载 Agent。
- 单元格操作：已挂载→断开，未挂载→挂载；每次写入显式确认；不做单击直接切换。
- 不做多选批量挂载／断开；矩阵视图隐藏批量工具栏，批量操作留在列表视图。
- 默认按 Skill 名称升序，可切换按更新时间；首列与表头吸顶，列多时横向滚动。
- 增加「只看缺口」开关。
- 术语：中文「挂载矩阵」，英文 **Attachment matrix**；不使用 “mount matrix”。

**非目标**

- 跨 Scope 或跨 Project 对照。
- MCP／Plugin 的覆盖矩阵。
- 矩阵内多选批量操作、行／列全选。
- 列自定义、排序、隐藏、密度切换、拖拽、虚拟滚动。
- 修改 attach／detach 的后端协议或资格规则。
- 替换现有 Agent 页。

**数据来源**

矩阵不新增后端命令，使用 Skills 页已有的 `get_inventory` 快照与当前过滤结果：

- `skills: UpdateViewSkill[]`：当前 Scope 的库存行，已包含 update 状态与异常。
- `installTargets: InventoryAgent[]`：当前 Scope 的挂载目标；Project Scope 下可包含目录尚未创建的 catalog Agent。
- `attachments[{ agentId, agentName, path, mode, detachable }]`：每行已有的挂载事实。

派生逻辑放在前端纯函数中，纯函数必须可单测；最终写入仍由 `attach_agent`／`detach_agent` 后端重新校验。

**行集合**

- 使用 Skills 页当前搜索与筛选后的行；切换视图不清空筛选、搜索或已选 Skill。
- 默认排序：名称升序，使用 `Intl.Collator`（大小写不敏感）；可切换为 `updatedAt` 降序，缺少更新时间的行排最后。
- 行显示：名称、单行描述（窄列截断）、现有异常徽章（path-missing、error、unmanaged、copy-only 等）；不新增徽章类型。
- 行点击选中 Skill，右侧详情保持；单元格点击不改变选中行。

**列集合**

- 候选来自 `snapshot.installTargets`（缺失时回退 `snapshot.agents`）。
- 过滤条件：`detected === true && universal === false && shared === false`。
- Codex 旧目录折叠：同时存在 `codex` 与 `codex-legacy` 时只保留 `codex` 列，并把 `codex-legacy` 并入该列的 `attachmentAgentIds`；只有 `codex-legacy` 时保留「Codex（旧目录）」列。规则与 AgentView 的 `attachment_ids` 一致。
- 列顺序：`displayName` 升序；列头显示 AgentLogo + `displayName`，悬停显示 `globalSkillsDir`。
- Project Scope 下目录尚未创建的列仍显示；挂载由后端创建目录或返回明确错误。

**单元格语义**

对每行按列的 `attachmentAgentIds` 顺序查找：

- 命中 `link`：已挂载（链接），可断开。
- 命中 `copy`：已挂载（副本），可断开；断开沿用现有 copy 备份与依赖检查。
- 命中 `native`：共享 canonical，只读；正常列已排除 universal/shared，此项为防御性显示。
- 命中 `broken`：断链，只读，显示异常原因，不提供断开。
- 未命中：未挂载。

前端可操作性与原因（最终以后端为准）：

| 情况 | 单元格 | 原因 |
|---|---|---|
| 行 `management === "unmanaged"` | 只读 | 未受管 Skill 不能挂载 |
| 行 `management === "copy_only"` | 只读 | 仅副本 Skill 缺少 canonical |
| 行 `canonicalPath === null` | 只读 | 缺少 canonical 目录 |
| 单元格 `broken` | 只读 | 断链；先处理异常 |
| 单元格 `native` | 只读 | 共享 canonical |
| 单元格 `copy` | 可断开 | 断开前备份并检查其他 Agent 依赖 |
| 行 `update === "path_missing"` / `error` | 按上述规则 | 不阻止挂载／断开本身；行显示现有异常徽章 |

断开资格只读后端 `detachable` 字段，矩阵不自行推断 copy 依赖或 universal 规则。

**缺口视图**

- 「只看缺口」显示至少一个列满足「单元格未挂载且行可挂载」的行。
- 行可挂载 = `management === "managed" && canonicalPath !== null`。
- unmanaged、copy-only、缺少 canonical 的行不计入缺口。
- 无缺口时显示空态，而不是空表。

**交互**

- 切换：工具栏 segmented control「列表／矩阵」；默认列表。矩阵视图隐藏批量工具栏；筛选、搜索、Scope、详情不变。
- 挂载：点击未挂载且可操作的单元格，打开确认框，显示 Skill、Agent、目标目录和「将创建符号链接、不调用 CLI」；确认后调用 `attachAgent(skillId, agentId, scope)`，复用现有 mutation surface（运行、错误、结果、刷新）。
- 断开：点击已挂载且 `detachable` 的单元格；link 走现有断开确认；copy 复用现有 detach 对话框的备份与依赖提示；确认后调用 `detachAgent(...)`。
- 不做乐观更新；成功后刷新 inventory，失败保留矩阵并显示归一化错误。
- 单元格点击必须 `stopPropagation`，不得同时触发行选中。
- 键盘：矩阵使用表格语义；行与单元格可聚焦；Enter/Space 打开当前单元格操作；Esc 关闭确认并把焦点还给原单元格。
- 图例：工具栏 popover 展示 链接／副本／共享／断链／未挂载／不可操作 的图标与含义；不占矩阵主体空间。

**空态**

- 无可挂载 Agent：说明当前 Scope 没有检测到可挂载 Agent，并提供进入 Agents／设置的入口。
- 筛选无结果：沿用列表现有空态。
- 无缺口：「当前没有挂载缺口」。

**布局与性能**

- 首列固定宽度并 sticky；表头 sticky；Agent 列约 64px；列多时矩阵容器横向滚动。
- 目标 100 个 Skill 以内不做虚拟滚动；派生在一次 inventory 变化内完成，避免每行重复扫描全部 Agent。
- 窄窗口下保持可横向滚动，不压缩单元格到不可点击。

**一致性**

- 矩阵与列表共用过滤后的行集合与计数；不新增异常类型。
- Attach／detach 仍由后端校验 managed、canonical、universal、路径包含、copy 依赖。
- Agent 页保持不变；矩阵不是 Agent 页的替代品。
- codex-legacy 折叠只影响列展示与单元格匹配；断开时使用实际 attachment 的 `agentId`。

**测试与验收**

- 纯函数：列派生（含 codex legacy 折叠）、单元格模式、缺口过滤、名称／时间排序、不可操作原因。
- 组件：视图切换、行选中、单元格确认传入正确 skillId／agentId、copy 断开提示、失败展示、矩阵中批量工具栏不可见。
- App／fake backend：attach 与 detach 成功、失败、inventory 刷新；Project Scope 未创建目录。
- 手工：3 个以上 Agent、缺口筛选、codex legacy、100 Skill 性能、键盘操作。

**Out of scope**

- 矩阵内批量选择与批量写入。
- 跨 Scope 对照、MCP／Plugin 列。
- 列自定义、密度、拖拽、虚拟滚动。
- 修改 attach／detach 的 CLI 或路径协议。

**References**

- [GLOSSARY](../../GLOSSARY.md)
- [attach.rs](../../src-tauri/src/attach.rs)、[detach.rs](../../src-tauri/src/detach.rs)、[attachment_target.rs](../../src-tauri/src/attachment_target.rs)
- [detail-view.ts](../../src/lib/detail-view.ts)、[agents-page.tsx](../../src/components/agents-page.tsx)、[skill-list-pane.tsx](../../src/components/skill-list-pane.tsx)
- [batch 规格](../batch-operation-flow/spec.md)
