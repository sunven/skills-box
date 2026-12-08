# Skill 自动更新策略（Skill auto-update policy）

Status: accepted design (2026-12-07); implementation pending.
日期：2026-12-07。

来源：[功能脑暴 #4](../feature-ideas-2026-12-07/brainstorm.md) 与三轮 grill 决策。策略身份与无交互写入路径的记录见 [ADR-0044](../../docs/adr/0044-skill-auto-update-identity-and-unattended-execution.md)。术语见 [GLOSSARY](../../GLOSSARY.md)：**Skill auto-update**、**Skill auto-update policy**、**Auto-update run summary**。

**目标**

允许用户按 Skill 授权：在自动检查发现更新后，若来源支持固定目标且没有阻塞条件，由应用自动执行更新；保留手动入口；所有结果可在应用内查看。自动更新复用现有“准备固定目标 → 执行 → 核验”的保证，不新增绕过预览的写入路径。

**已确认决策**

- 按 Skill 配置，默认关闭；首版只允许 Global Scope。
- 只跟随自动检查触发；手动检查保持只读。
- 任一阻塞条件都跳过并报告；不自动把 copy 挂载转 symlink。
- 结果放在应用内：更新状态徽章 + 设置页的最近一次摘要；不引入系统通知，不做多轮历史。
- 来源资格：Git（`github`／`git`／`gitlab`，skills.sh 安装后转为 Git）、SkillHub、ClawHub；Expert Pack（`skillhub-pack`）、unmanaged、copy-only、unknown／error／path_missing 不可开启或运行时跳过。
- 策略身份 = 来源坐标 + 条目坐标，不是显示名称；改名不丢策略，来源不可解析时惰性失效并报告，卸载时删除。
- 单 Skill 详情页提供「Skill 自动更新」开关；设置页新增「Skill 自动更新」区域，列出已开启策略和最近一次摘要；启用需要一次性确认。
- 自动检查结束后串行执行：准备固定目标 preview → 立即执行；同一时间只处理一个 Skill；忙碌或失败跳过并继续。
- 失败不自动回滚、不自动禁用策略；保留备份；下一次自动检查可再次尝试；连续失败只在摘要与策略行累计展示。
- 存在启用策略时，应用启动后与每 6 小时额外自动检查 Global（无论当前 Scope）；没有策略时保持现有调度不变。

**非目标**

- Project Scope 的自动更新。
- Source 级或 Scope 级的批量策略。
- Expert Pack 自动更新。
- 同一轮运行内的重试、回滚、选择性文件更新。
- 系统通知、未读提醒、多轮运行历史。
- 应用退出后的后台更新或后台检查。
- 改变手动检查、手动更新或应用自动更新的语义。

**领域模型**

**策略身份**

策略由以下四项唯一确定，写入持久化文件：

```
(scope, sourceType, sourceCoordinate, itemCoordinate)
```

- `scope`：首版固定 `"global"`。
- Git：`sourceType ∈ {github, git, gitlab}`；`sourceCoordinate` 使用更新目标解析后的规范化仓库身份（不是原始输入字符串）；`itemCoordinate` 使用规范化 `skillPath`。`ref`／tag／commit 不进入身份，避免分支或 tag 变化导致策略丢失。
- Marketplace：`sourceType ∈ {skillhub, clawhub}`；`sourceCoordinate` 使用 Marketplace 规范化坐标（例如 `@publisher/skill`）；`itemCoordinate` 使用该条目的规范化路径（通常为 `SKILL.md`）。
- `skillhub-pack`、未知来源、无法解析为更新目标的来源不具备身份，不能启用策略。
- 显示名称、锁中的本地 `name`、`skillName` 只作为展示元数据，不参与匹配。
- 卸载成功时删除匹配策略；改名时身份不变；锁条目消失但策略仍在时，状态为 `unresolved`，不执行并允许在设置页删除。
- 同一身份匹配到多个当前 Skill（异常情况）时，状态为 `ambiguous`，不执行并报告。

**资格**

永久不合格（不显示可开启开关）：

- Scope 不是 Global。
- `management !== "managed"` 或 canonical 目录不存在。
- 来源类型不受支持，或无法构造更新目标。
- 策略身份不完整（Git 缺少 `skillPath`，Marketplace 缺少规范化坐标）。
- 策略文件损坏／不可读（全局暂停自动更新，设置页显示错误）。

临时阻塞（允许开启，运行时跳过并显示原因）：

- 本地改动为 `modified` 或 `unknown`。
- 任一 attachment 为 `copy`（自动模式无法确认转换）或 `broken`。
- 检查结果的 update 状态不是 `update`（`current`／`unknown`／`error`／`path_missing`），或来源检查失败。
- 自动更新运行开始时存在其他写入任务。
- 应用更新进入安装／重启交接。
- 目标准备失败、preview 过期或执行前漂移。
- 策略为 `unresolved` 或 `ambiguous`。

Native／shared attachment 不阻塞；没有 attachment 的 managed Skill 可正常更新。

**持久化**

新增应用数据文件：

```
~/Library/Application Support/com.sunven.skills-box/skill-auto-update.json
```

- 版本 1；原子写入；Unix `0600`；不跟随 symlink。
- 与 `update-check.json` 一样属于用户可见状态，不放在 `cache/`；应用数据清理必须保留该文件，不提供清理入口。
- 读取失败、JSON 损坏或版本未知时：不执行自动更新，不覆盖原文件，设置页显示文件路径与错误；手动检查／更新不受影响。
- 策略文件写入失败时，启用／停用操作报错且不改变内存状态；运行摘要写入失败只产生 warning，不改变任务结果。

建议结构（字段可按实现微调，但语义固定）：

```json
{
  "version": 1,
  "policies": [
    {
      "scope": "global",
      "sourceType": "github",
      "sourceCoordinate": "owner/repo",
      "itemCoordinate": "skills/foo/SKILL.md",
      "skillName": "foo",
      "consecutiveFailures": 0,
      "createdAtEpochMs": 1765000000000,
      "updatedAtEpochMs": 1765000000000
    }
  ],
  "lastRun": {
    "startedAtEpochMs": 1765000000000,
    "finishedAtEpochMs": 1765000100000,
    "outcome": "ok",
    "entries": []
  },
  "lastDeferred": {
    "atEpochMs": 1765000200000,
    "reason": "task_busy"
  }
}
```

- `lastRun.outcome`：`ok`／`partial`／`failed`；`ok` 表示没有失败项，`partial` 表示有失败且其他项未全部失败，`failed` 表示所有实际执行项都失败。跳过项不计入失败。
- `lastDeferred.reason`：`task_busy`／`app_update_handoff`。延迟不是一次运行，不覆盖 `lastRun`。
- 每个 entry：`skillId`、`skillName`、`state`（`updated`／`skipped`／`failed`）、`reason`、`target`、`command`、`backupPath`、`logPath`。
- 跳过原因至少覆盖：`no_update`、`local_modified`、`local_unknown`、`copy_attachment`、`broken_attachment`、`path_missing`、`check_error`、`source_unsupported`、`policy_unresolved`、`ambiguous_identity`、`preview_failed`、`preview_expired`、`preview_drift`。
- 只保留最近一次 `lastRun` 与最近一次延迟；不做多轮历史。

**启用与停用**

- 详情页开关只对永久合格的 Global managed Skill 显示；临时阻塞不阻止开启，但开关旁显示当前阻塞原因和「条件满足后才会执行」。
- 启用：后端从锁条目派生策略身份，校验永久资格，写入策略；重复启用幂等。前端先显示一次性确认，说明：
  - 不会逐次展示 preview；
  - 本地改动、copy、断链、路径缺失、检查失败等会跳过；
  - 手动检查只读，自动更新只在自动检查后执行；
  - 结果在设置页查看，可随时关闭。
- 停用：删除策略并立即持久化；若自动更新正在运行，当前正在写入的 Skill 继续完成，后续 Skill 不再执行。
- 卸载成功：删除匹配策略；手动更新成功：保留策略并重置失败计数。
- 策略为 `unresolved`／`ambiguous` 时，详情页显示暂停原因；设置页允许删除。

**调度**

- 现有自动检查仍按当前 Scope 执行。
- 当且仅当存在已启用策略时，额外增加 Global 自动检查：应用启动后与每 6 小时，无论当前激活 Scope；没有策略时完全保持现状。
- 若 Global 正是当前激活 Scope，现有自动检查已覆盖，不得重复触发；如果已有检查在运行，复用它，不并发。
- 只有自动检查（包括上述额外 Global 检查）完成后才触发自动更新；手动检查、手动更新、应用更新检查都不触发。
- 手动完整检查会推进该 Scope 的 6 小时锚点，因此可能顺延下一次自动检查；这是现有检查语义，保持不变。
- 自动更新仍需库存已加载且没有进行中的写入；跳过时记录延迟，不排队。

**运行**

- 运行由后端协调器串行驱动；每个 Skill 复用现有单 Skill update task，按既有协议持有单写者、备份、校验、baseline、退出保护与中断标记。协调器本身不是 mutation task：两个 Skill 之间不持有写入槽，用户可发起其他写入；协调器遇到忙碌时记录并停止剩余项。
- 运行开始：
  - 若策略文件不可用：不运行，设置页显示错误。
  - 若存在其他写入任务：写 `lastDeferred(task_busy)`，结束。
  - 若应用更新处于安装／重启交接：写 `lastDeferred(app_update_handoff)`，结束。
- 读取策略并匹配当前库存；按 Skill 名称升序逐个处理。对每个策略：
  1. 重新读取锁、canonical、attachment 与 baseline，重新校验永久与临时资格；不信任上一次检查结果。
  2. 复用现有 command preview 与 change preview 准备能力，固定目标：Git 固定 commit；SkillHub／ClawHub 使用已暂存的完整目标。不得调用 `skills update`／`skills check`，不得以裸 `start_update` 绕过 preview。
  3. 如果固定目标与当前内容一致，记 `no_update` 并跳过。
  4. 以单 Skill 执行更新，使用本次 `command_preview_id` + `change_preview_id`；写后核验，记录 baseline。
  5. 记录 entry：目标证据（commit／version）、实际命令、备份路径、日志路径。
- 目标准备失败、preview 过期或执行前漂移：跳过，记对应原因；本轮不重试，下一次自动检查再试。
- 单个 Skill 失败不阻断后续；失败沿用现有更新语义：不自动回滚，保留备份与日志。
- 运行中不提供取消按钮；停用策略只影响后续 Skill。应用退出沿用现有 mutation 退出确认。
- 运行结束后原子写入 `lastRun`；若进程中断，不写摘要，保留备份／日志与中断标记，下一次自动检查重试。
- 失败计数：`failed` 增加 `consecutiveFailures`；`updated` 或手动更新成功清零；`skipped` 与延迟不改变计数。不自动禁用策略。

**手动入口**

- 手动检查保持只读，不触发自动更新；更新对话框中，已开启策略的候选显示「已开启自动更新；手动检查不会触发写入，将在下次自动检查执行」。
- 用户仍可手动更新；成功后策略保留、失败计数清零。
- 自动更新完成后，现有更新徽章、候选计数与设置页摘要刷新；不新增未读计数或系统通知。

**界面**

- **详情页**：新增「Skill 自动更新」开关与状态行。永久不合格不显示开关；临时阻塞显示原因；`unresolved`／`ambiguous` 显示暂停与设置页入口。
- **设置页**：新增「Skill 自动更新」区域（新 SettingsSection），包含：
  - 已开启策略列表：Skill 名称、来源、状态（active／blocked + 原因／unresolved／ambiguous）、连续失败次数、删除按钮。
  - 最近一次运行摘要：时间、outcome、逐项结果（updated／skipped／failed）、原因、目标证据、实际命令、备份与日志路径。只展示最近一次。
  - 最近一次延迟（若有）：时间与原因，与最近一次运行分开显示。
  - 无策略空态：说明从 Skill 详情页开启。
  - 策略文件错误：显示路径与错误，说明自动更新已暂停。
- **运行指示**：复用现有 active mutation 指示，不新增弹窗或通知。
- **更新对话框**：仅增加上述说明／徽章，不改变手动更新的确认与执行。

**IPC 与类型**

新增命令：

| 命令 | 输入 | 输出 |
|---|---|---|
| `get_skill_auto_update_state` | `scope` | `SkillAutoUpdateState` |
| `set_skill_auto_update` | `scope`, `skillId`, `enabled` | `SkillAutoUpdateState` |
| `start_skill_auto_update` | `scope`, `Channel<TaskEvent>` | `TaskId` |

- `SkillAutoUpdateState`：`policies[]`、`lastRun`、`lastDeferred`、`suspended`、`warnings[]`。
- 每个策略视图：身份字段、`skillName`、`source` 展示、`status`、`blockers[]`、`consecutiveFailures`。
- `SkillDetail` 增加 `autoUpdate`：`policyEnabled`、`permanentEligible`、`permanentReason?`、`blockers[]`。
- `TaskAction` 增加 `auto_update`；`MutationKind` 增加 `SkillAutoUpdate`；前端 API 统一放在 `src/lib/api.ts`。
- 自动运行复用现有 `TaskEvent`；详细结果以持久化摘要为准，任务事件用于进度与刷新。

**测试与验收**

- Rust：
  - 策略身份派生（Git 与 Marketplace、改名、ref 变化、缺失 skillPath）。
  - 永久／临时资格矩阵。
  - 启用、停用、幂等、卸载删除、`unresolved`／`ambiguous`。
  - 调度触发（Global 活跃／非活跃、无策略、手动检查不触发）。
  - 运行：串行顺序、no_update、local modified、copy、broken、path_missing、check error、preview 失败／过期／漂移、单失败继续、忙碌延迟、应用更新交接。
  - 摘要与策略文件原子写入、损坏文件不覆盖、清理保留、失败计数。
- 前端：
  - 详情页开关的永久／临时状态与确认文案。
  - 设置页策略列表、最近摘要、延迟、损坏错误。
  - 更新对话框的自动更新说明。
  - 只在自动检查后触发，手动检查不触发；无策略不触发。
- Sandbox：Git 干净更新；本地修改跳过；copy 挂载跳过；SkillHub／ClawHub 暂存目标（可行来源）；中断后备份与日志保留。

**Out of scope**

- Project Scope 策略、Source／Scope 级策略。
- Expert Pack 自动更新。
- 运行内重试、自动回滚、选择性文件更新。
- 系统通知、未读提醒、多轮历史。
- 应用退出后的后台运行。
- 修改手动检查／手动更新的现有语义。

**References**

- [ADR-0044](../../docs/adr/0044-skill-auto-update-identity-and-unattended-execution.md)
- [GLOSSARY](../../GLOSSARY.md)
- [update-diff-preview 规格](../update-diff-preview/spec.md)
- [update-source-preparation 规格](../update-source-preparation/spec.md)
- [auto-update-check 规格](../auto-update-check/spec.md)
- [update_target.rs](../../src-tauri/src/update_target.rs)、[tasks/update](../../src-tauri/src/tasks/update)、[update/state.rs](../../src-tauri/src/update/state.rs)
- [use-auto-update-check.ts](../../src/hooks/use-auto-update-check.ts)、[update-dialog.tsx](../../src/components/update-dialog.tsx)
