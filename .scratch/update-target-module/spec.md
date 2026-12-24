# Update target 模块深化

Status: implemented (2026-12-24)
日期：2026-12-24。

本规格由 `improve-codebase-architecture` 候选 1 的三轮 grilling（Q1–Q12 全部按推荐确认）产生，决策记录见 [ADR-0047](../../docs/adr/0047-update-target-preparation-and-guarantees.md)。领域术语以根目录 `GLOSSARY.md` 为准（`Update target`、`Tracking update target`、`Pinned update target`、`Tracking ref`）。

**目标**

把分散在 `preparation.rs` 双缓存、`Origin` 占位态、`binding: Option<TargetBinding>` 嵌套 `Option` 与 `prestaged` 布尔里的 Update 目标准备逻辑收进一个深 module（`UpdateTargets`），用强类型区分 **Tracking update target** 与 **Pinned update target** 两种保证，并同时修复已确认的行为偏差：
- 固定目标写后指纹核验失败也恢复 **Tracking ref**（不再让后续 Update check 停在一次性 commit 上）；
- 预览有效期从各句柄自身准备完成时刻起算、满容量逐条淘汰、同 `(scope, skill)` 重备立即释放旧暂存；
- 单句柄统一确认，Git 与 Marketplace 对未知/已消费句柄行为一致，`task.busy` 后可直接重试；
- Skill auto-update 运行摘要按 `.scratch/skill-auto-update/spec.md` 已批准的 reason/state 口径输出。

---

## 1. 范围与非目标

**改走新模块的调用方（全部在 `TaskManager` 或其后端内部调用方上收敛）：**
1. 单项默认 Start（`update-dialog` 直接「开始更新」，Tracking 目标）；
2. 单项查看变更后的 Start（`previewUpdateChanges` 之后，Pinned 目标）；
3. 「更新全部」多选 Update（多个 Tracking 目标，保留原多目标 skip/失败规则）；
4. Skill auto-update（`skill_auto_update_runner.rs`，经 `prepare_auto_update` + 改造后的 `start_auto_update_skill`）。

**明确不改：**
- Batch Update 的执行、预览与确认协议（`batch.rs`、`manager/batch.rs`、`batch_execution.rs` 中的 `revision`、完整命令比对、`verify_target`、来源与本地修改资格）全部不动。`BatchExecution` 仍直接调 `plan_updates(...).into_execution()`。
- 只读 Update check 的算法、分组、6h 缓存与结果 DTO（`update/mod.rs`、`update/project.rs`、`SourceArchives::acquire` 供 check 的路径）不动；check 继续用顶层 `update_target::resolve`。
- `session.rs`（`MutationSession`）不改；`MutationAction` trait 方法集本轮不重构（避免混入候选 2）。`UpdateAction` 适配到新 `UpdateItem` 目标字段。
- Marketplace Install（`manager/marketplace.rs`）、ClawHub Install（`manager/clawhub.rs`）、Expert pack（`expert_packs.rs`）代码与共用 `Plan` 的构造字段不改（`Plan` 若保留 `prestaged` 字段，仅作内部与变体一致的值，Install 侧行为完全不变）。
- 顶层 `src-tauri/src/update_target.rs` 保持 ADR-0009 的纯 Source/ref 解析器，返回原领域错误类型，不引入 `AppError`。
- ADR-0006 `ErrorCode` 枚举不新增变体。

---

## 2. 落位与文件结构

- 新深模块主体：`src-tauri/src/tasks/update/target.rs`（若实现中需要拆子模块，放 `src-tauri/src/tasks/update/target/` 并在 `target.rs` 或 `target/mod.rs` 组织；若建目录模块，避免与 `target.rs` 同名并存，二选一）。
- `src-tauri/src/tasks/update.rs` 保留 `UpdateAction`、`UpdateItem`、`UpdatePlan`、`ExecutionPlan`、`UpdateSkip` 与 `plan_updates`；`preparation.rs` 中属于目标准备/缓存/绑定的逻辑迁入新模块，`preparation.rs` 若清空则删除或缩减为重导出兼容层（优先删除多余转发层，让 `TaskManager` 直接持有新模块实例）。
- `TaskManager` 的 `Inner` 字段（原 `updates: update_task::Updates`）替换为新模块实例（例如 `update_targets: UpdateTargets`），仍在 `TaskManager::with_projects_and_archive` 唯一构造，内部持有 `AppPaths`、`CliRuntimeProvider`、`ProcessExecutor`、`ArchiveClient` 与注入时钟闭包。

### 2.1 `UpdateItem` 目标表示（Q6）

用强类型目标替换 `origin: Origin`、`binding: Option<TargetBinding>`，并去掉 `UpdateAction` 对 `Plan.prestaged` 的分支判断：

- 内部枚举（概念形状，命名以 `target.rs` 实现为准，保持语义一一对应）：
  - `UpdateTarget::Tracking(TrackingTarget)`：
    - `Git { cli_source: String }`（`cli_source` 已含规范化 `source[#tracking_ref]`，不随执行改写）；
    - `SkillHub { plan: tasks::marketplace::Plan }`（`previous` 为更新前 Marketplace `Installation`）；
    - `ClawHub { plan: tasks::marketplace::clawhub::Plan, staged: Arc<clawhub::StagedPackage> }`（`staged` 由 `prepare_start` 预暂存后填入）。
  - `UpdateTarget::Pinned(PinnedTarget)`：
    - `Git { commit: String, base_source: String, tracking_ref: Option<String>, target_fingerprint: String }`（`base_source` 为不含 `#commit` 的规范化来源，`restore_reference` 传 `Some(tracking_ref.as_deref())`；恢复规则见 §5）；
    - `SkillHub { plan: tasks::marketplace::Plan, target_fingerprint: String }`（已验证暂存 `plan.stage`）；
    - `ClawHub { plan: tasks::marketplace::clawhub::Plan, staged: Arc<clawhub::StagedPackage>, target_fingerprint: String }`（`target_fingerprint` 沿用现有 ClawHub `staged.content_hash` 逻辑）。
- `UpdateItem` 保留原有执行所需的其余字段（`name`、`agent_ids`、`source_skill_name`、`canonical`、`lock_hash`/`marketplace_record` 辅助方法等按现有调用点需要保留），并提供窄查询方法（如 `target()` / `tracking_ref()` / `target_fingerprint()` 私有辅助）。
- **Batch 兼容**：`plan_updates` 内部拆成纯来源规划，使其产出的 `UpdateItem` 在 Git 上带 `Tracking(Git)`（其余 app 自有记录项若被 Batch 兼容路径保留，在 `into_execution` 处按原规则拒绝未准备的来源）。Batch 走 `plan_updates` 得到的 `ExecutionPlan` 保持今天 `binding=None`、`expected_local_fingerprint=None` 的行为：`UpdateAction` 只在模块 `bind` 显式设置了本地预期指纹时才做本地指纹 pre-write 比对，Batch 仍只靠 `verify_target`。

### 2.2 `UpdateAction` 执行路由表（行为对齐）

`UpdateAction` 的 `MutationAction` hooks 从 `item.target` 直接 `match`，不再靠 `prestaged` 或隐式 `runtime`：

| 目标变体 | `uses_cli(plan)` / runtime 解析 | `uses_native(unit)` | 执行命令 / native 写入 | 写后校验与记录 |
|---|---|---|---|---|
| `Tracking::Git` | 含 Git item 时 `true` | `false` | `ScopedCli::install` 用 Tracking `cli_source`（`owner/repo[#ref]`） | `verify_update` 现状逻辑；不核对固定目标指纹、不调 `restore_reference`；成功且 `status==Updated` 时刷新 Git baseline |
| `Pinned::Git` | `true` | `false` | `ScopedCli::install` 用 `<base_source>#<commit>` 拼出的执行 source（可通过 target 方法投影 `execution_cli_source()`，不改 `item` 展示 source） | `verify_update` → 核对目标指纹（失败置 `Failed`/`verify.failed`）→ **无论指纹核验是否通过都尝试恢复 Tracking ref** → 仅最终 `status==Updated` 刷新 baseline |
| `Tracking::SkillHub` | Git 才需 CLI runtime；SkillHub 项走 `independent_command` | `false` | `independent_command` = `plan.command()`（SkillHub CLI 写入 `plan.stage`），`command` 方法对该路径不被调用（保持现有分支或提供一致来源） | `complete` 调 `marketplace::publish` → 现有 `finish_marketplace`（无固定目标指纹时不做 `verify_binding`）；记录与 baseline 逻辑沿用现状 |
| `Pinned::SkillHub` | 不需要 Git runtime | `true` | `execute_native` → `publish_prestaged`（不再跑 SkillHub CLI） | 发布校验 + 写后核对 `target_fingerprint`（失败 `verify.failed`）；记录与日志沿用 `finish_marketplace` 逻辑 |
| `Tracking::ClawHub` / `Pinned::ClawHub` | `false`（ClawHub 纯 native） | `true` | `execute_native` → `clawhub::publish_plan`，传入 `Arc<StagedPackage>` 所在路径；`expected_fingerprint`：Tracking 传 `None`，Pinned 传 `Some(target_fingerprint)` | `publish_plan` 内部发布与可选写后指纹核对沿用现状 |

注意：`Plan::command_preview` 与 `tasks/update/commands.rs` 对 `command_preview` 的生成方式按新目标变体重写等价投影（Tracking Git 给 `cli_source` 命令；Pinned Git 给 `<base_source>#<commit>` 命令；Tracking SkillHub 给原 CLI 命令；Pinned SkillHub 与两类 ClawHub 给 `command: None` + 原 reason 文案，`marketplace_versions` 填法与现状一致）。

---

## 3. 模块外部接口（`pub(crate)`，共 6 个方法）

概念接口（精确 Rust 签名在实现时按 `TaskManager` 现有类型落笔）：

1. `preview(&self, layout: ScopeLayout, skills: Vec<String>) -> Result<CliCommandPreview, AppError>`
   - 等价承接原 `Updates::preview` 行为：校验名称、来源规划、Marketplace 准备（Tracking 变体）、runtime 探测失败时 Git 降级进 `skipped`（非 Git 项保留）的原规则。
   - 生成 Tracking `CliCommandPreview` 投影，**新句柄 `id = Uuid::new_v4()`** 写入 `CliCommandPreview.id`（entries 不变），登记句柄记录并返回 `CliCommandPreview`。

2. `preview_changes(&self, layout: ScopeLayout, skill: &str, preview_id: &str) -> Result<UpdateChangePreview, AppError>`
   - 凭 Tracking 句柄 `preview_id` 找到该目标（找不到/过期/非单项或目标不符 → 返回 `cli.command_changed`）。
   - 准备 Pinned 目标：Git 解析一次 commit 取归档提取目标目录算目标指纹与 diff（算完释放提取临时目录，见 §6）；SkillHub 在 staging 里运行 CLI 下载并 `validate_staged` 算目标指纹；ClawHub 核对当前 `InstallTarget` 与准备时一致后下载验证 `StagedPackage` 并取其内容指纹。
   - 生成新的 **Pinned 句柄（新 UUID）** 与其 `command_preview`（`commandPreview.id` = 新 Pinned 句柄 ID），按 §4 替换该 `(scope, skill)` 的旧句柄。
   - 返回 `UpdateChangePreview`（保留原有全部展示字段：`evidence`、`stats`、`files`、`local_fingerprint`、`target_fingerprint`、`staging_command` 等），`id` 可设为与 `commandPreview.id` 相同的句柄 ID（或独立展示 UUID，前端启动只用 `commandPreview.id`）。

3. `prepare_auto_update(&self, layout: ScopeLayout, skill: &str) -> Result<AutoTargetReady, AutoTargetSkip>`（async）
   - 一次调用直接为单个 skill 准备 Pinned 目标并登记一个 **Pinned 句柄**（不走 Tracking 句柄再转换的两跳，不在调用方之间跨缓存配对）。
   - 成功返回 `AutoTargetReady { handle_id: String, target_fingerprint: String, local_fingerprint: String, evidence_kind: String, evidence_label: String, command: Option<String> }`（字段名以 runner 填 `RunEntry.target`/`command` 需要为准，保持 `RunTarget` 现有 `kind`/`value` 内容不变：`evidence.kind`、`evidence.label`）。
   - **准备后若 `local_fingerprint == target_fingerprint`（内容已一致）则不进入执行**，直接返回 `Err(AutoTargetSkip::NoUpdate)`（释放刚登记的句柄与暂存）。不再使用 `changes.files.is_empty()` 作为目标一致判据。
   - 跳过原因内部枚举 `AutoTargetSkip` 映射到规格 reason 字符串（runner 侧映射或枚举方法返回稳定字符串）：`NoUpdate → "no_update"`、`PathMissing → "path_missing"`、`CheckError → "check_error"`、`PreviewExpired → "preview_expired"`、`PreviewDrift → "preview_drift"`、其他准备失败 → `PreviewFailed`（`"preview_failed"`）。其中 Git 目标目录在上游 `skill_path` 下不存在时归 `PathMissing`，上游 commit/归档/版本读取网络失败归 `CheckError`（或保留 `PreviewFailed` 仅对真正预览异常——实现时以能明确区分这两类错误的点做映射，勿靠解析文案）。

4. `prepare_start(&self, scope: &ScopeId, skills: &[String], preview_id: &str) -> Result<PreparedStart, StartPrepFailure>`（async，permit 前）
   - 从模块句柄表读取句柄（不存在 → `Drift`/`Expired` 中按原因区分：查不到为 `Drift`（已消费/未知），存在但超 TTL 为 `Expired` 并立即移除该句柄）。句柄中的 scope 必须等于 `scope`，请求 `skills` 必须与句柄计划兼容（Pinned 句柄要求单项且名字匹配）→ 不满足按 `Drift`。
   - Tracking SkillHub 预复核：TTL 检查；`skillhub_runtime()` 存在且 `program` 未变；`skillhub_release` 与 `plan.detail.markdown` 相同（网络/HTTP 错误作为暂态准备错误 `StartPrepFailure::Preparation(AppError)` 保留句柄）。Pinned 目标不做远端 release/commit/version 重查。
   - Tracking ClawHub（句柄中尚未持有 staged 的项）：重查 `clawhub_target` 与计划 `target()` 相等（不等为 `Drift` 并作废句柄），下载暂存 `Arc<StagedPackage>`；下载/暂存失败单项请求返回 `Preparation(error)` 保留句柄，多 skill 记入内部 `failed` 在 `bind` 中转 `skipped`。
   - 返回字段私有的 `pub(crate) struct PreparedStart`（内部持有读到的句柄数据与本次 `staged`/`failed` map），不暴露内部字段给 `TaskManager`。

5. `bind(&self, prepared: PreparedStart, paths: &AppPaths, layout: &ScopeLayout) -> Result<BoundUpdate, BindFailure>`（同步阻塞，在 `plan_scoped_mutation` planner 闭包内 permit 持有下调用；内部以 `Arc<Mutex>` 存储句柄与 `(created_at, seq)` 排序键，`seq` 用于同时间戳下的严格插入次序）
   - 再次核对句柄仍未过期（此时过期按 `Expired` 作废）；核对 `layout.scope`、`root`、`check_revision` 与快照一致（Tracking Git 按原规则核对 Scope）。
   - 重新做本地来源规划得到 fresh items；按原 `bind` 规则将 `previous.skipped` 与 `PreparedStart.failed` 中名字合并进 `plan.skipped`。
   - 对每个执行 item：
     - Pinned：校验与快照的 `ItemIdentity`（source、source_skill_name、canonical、lock_hash、targets、attachments、marketplace_record）、`local_fingerprint`、scope/root/check_revision 完全一致（任一不符为 `Drift`）；**绝不重查远端**。
     - Tracking Git：设置模块本次 `expected_local_fingerprint = fresh 当前本地指纹`（沿用现状），命令 source 取目标 `cli_source`（若原请求传了句柄而句柄计划被改过/缺项则 `Drift`——不再像旧代码那样对未知 `preview_id` 做 Git 特赦；模块句柄路径恒有记录）。
     - Tracking / Pinned Marketplace（SkillHub、ClawHub）：做 `previous.check_source` 或等价的记录与本地快照核验（其中 `publication::check` 返回的 `batch.target_changed` 在模块内捕获映射为 `Drift`；staging 完整性 `check_staged` 失败映射为 `StagingInvalid`），核对 fresh `marketplace_record` 与 `Records` 当前记录等于快照记录（不等为 `Drift`）；Pinned 把 `target_fingerprint` 放进目标变体供写后核验；Tracking ClawHub 挂上 `PreparedStart.staged` 中的 `Arc<StagedPackage>`。
   - 转为 `ExecutionPlan`（保留 `into_execution` 对未绑定来源的防线）。
   - 用 `BoundUpdate` 同时返回执行计划与该计划的 `expected_commands: Vec<String>`（由模块内 `command_preview` 投影提取非空命令；与传给 `PlannedMutation` 的期望命令一致）。
   - `bind` 因 `Expired` 或 `Drift` 失败时模块内部移除对应句柄（作废）；`StagingInvalid` 亦作废该句柄。返回类型化 `BindFailure::{Expired, Drift, StagingInvalid(AppError), Other(AppError)}`（`Other` 为非漂移的 lock/IO 基础设施错误，原样透传 `AppError`）。另加全量可执行集合不变量：本次请求的句柄可执行项若有任何一项落入 fresh `skipped`（如多项启动新增 staging failure，对应 `.scratch/update-source-preparation/spec.md:126-129` 契约），整次以 `Drift` 拒绝并在注册前终止（子集重试可执行项仍允许）。

6. `registered(&self, handle_id: &str, result: Result<TaskId, AppError>) -> Result<TaskId, AppError>`（或泛型保持与现有一致，便于 `planned.start(...)` 后直接链式调用）
   - `result.is_ok()` 时从句柄表移除 `handle_id`（执行计划已持有的 `Arc` 不受影响）；`Err` 时不从注册失败处移除（进入过 `bind` 的 Expired/Drift 已在模块内作废，未进入写入阶段的 `task.busy` 失败保留句柄供直接重试）。

---

## 4. 句柄存储、TTL 与容量策略

- 模块内部自持一张 `Mutex<HashMap<String, HandleEntry>>`（不用 `PreviewCache` 的 `ClearAll` 与混合插入方法），记录 `created_at_ms`（取注入时钟闭包在**该句柄准备完成并插入时**的值）与 payload（Tracking 计划或 Pinned 快照 + 目标计划）。
- 注入时钟：`now: Arc<dyn Fn() -> u64 + Send + Sync>`，生产默认 `crate::time::now_ms`。
- TTL：`CHANGES_TTL_MS`（`900_000` ms）统一用于所有句柄（Tracking 与 Pinned 同窗口）；`now.saturating_sub(created_at) <= 900_000` 为有效（包含边界），`> 900_000` 过期。
- 插入新句柄（以及读取句柄）时：
  - 先清理 map 内已过期条目（释放 `Arc`）；
  - 替换同 `(scope, skill)` 相关的旧句柄（对单项 Pinned 句柄替换该 skill 的旧句柄；对多目标 Tracking `preview` 记录若携带多个 skill，替换同一 `(scope, skill)` 集合的旧 Tracking 句柄时注意：若用户同时开了两个不同 skill 的默认 Update 预览不要互相顶掉——**精确定义**：Tracking 预览按整个请求 `skills` 列表登记句柄，`preview_changes` 新建 Pinned 句柄时只淘汰该 skill 先前被 `preview_changes` 产生的旧 **Pinned** 句柄以及其来源 Tracking 句柄若无其它引用可保留至自然过期或 32 条逐条淘汰；关键硬要求是**不得让被替换掉的旧 Pinned 句柄对应的暂存目录无限滞留**：`preview_changes` 插入新 Pinned 句柄前移除同一 `(scope, skill)` 的旧 Pinned 句柄即可立即释放其旧 staged `Arc`，base Tracking 句柄本身不含已下载的 staged 内容（SkillHub base 只有空 `StagingDirectory`、ClawHub base `staged=None`、Git base 无 TempDir），由 15 分钟 TTL 与 32 容量自然回收即可）。
  - 容量上限 `32`：插入后若活跃句柄数 `> 32`，按 `created_at_ms` 最小者逐条淘汰直到 `<= 32`（**绝不 `clear()`**）。

---

## 5. `TaskManager`、IPC 与 `PlannedMutation` 改造点

- `src-tauri/src/tasks/manager.rs`：
  - `Inner` 的 `updates: update_task::Updates` 改为新模块字段；构造处同步替换。
  - `start_update_with_changes`（内部入口）签名收敛为 `(scope, skill_ids, preview_id: Option<String>, on_event)`（`preview_id` 供 UI IPC 必填、内部测试入口可 `None`）；`start_auto_update_skill` 改为 `(scope, skill_id, preview_id: String, authorization, on_event)` 并返回内部枚举结果以区分 `Started(TaskId)` 与 `Skipped(BindFailure 或 StartPrepFailure 的 Expired/Drift)`（`TaskBusy` 保留原有错误码路径供 runner 记 `task_busy`）。若实现中让 runner 直接调模块 `prepare_auto_update` 再调 `TaskManager` 方法更顺，可让 `start_auto_update_skill` 返回 `Result<AutoStartResult, AppError>`（`pub(crate)` 非 serde）。
  - `start_update_internal` 顺序：
    1. `ensure_not_shutting_down()?`；
    2. 若有 `preview_id`：模块 `prepare_start`（在 permit 前 await）。其 `StartPrepFailure` 映射：手动 IPC 路径把 `Expired | Drift` 转为 `AppError::cli_command_changed()`，`Preparation(e)` 原样返回 `e`；auto-update 路径把 `Expired → skipped/preview_expired`、`Drift → skipped/preview_drift`、暂态错误按现有 `start_failed` 规则处理。若测试专用无句柄路径（`preview_id=None`）保留，仅 `#[cfg(test)]` 可见并走原 fresh 规划不查句柄表。
    3. `plan_scoped_mutation(scope, MutationKind::Update, move |paths, layout| module.bind(prepared, paths, layout))`（`bind` 失败时手动 IPC 把 `BindFailure::{Expired,Drift}` 转 `cli_command_changed()`、`StagingInvalid(e)` 返回 `verify.failed`）。
    4. 从 `PlannedMutation` 取执行所需 `skill_names` 后，调用新内部方法 `with_expected_commands(expected_commands)`（替代 Update 原来的 `with_command_preview(preview_id)`），把模块给出的 `Vec<String>` 写入 `expected_commands`（`Option<Vec<String>>` 包 `Some`）。
    5. `planned.start(...)`（构造 `UpdateAction` 与 `auto_update` 授权方式与现状一致）→ 末尾调 `module.registered(handle_id, result)`。
- `src-tauri/src/tasks/manager/scoped_mutation.rs`：新增 `pub(super) async fn with_expected_commands(mut self, expected: Vec<String>) -> Self`（同步设置无需 await，做成 `pub(super) fn with_expected_commands(mut self, expected: Vec<String>) -> Self` 更简单）供 Update 使用；`with_command_preview` 原样保留给 Install/Uninstall。
- `src-tauri/src/tasks/manager/cli_preview.rs`：`Update` 分支继续委托模块 `preview`（不进入下面 `Box<dyn CommandPlan>` 分支，把分支里的 `Update => unreachable!()` 保留或提前分支不变）。
- `src-tauri/src/commands.rs`：
  - `start_update` Tauri command 参数改为 `preview_id: String`（对应前端 `previewId`），去掉 `command_preview_id` 和 `change_preview_id` 参数，调用新的内部启动方法。
  - `preview_update_changes` 参数名保持 `command_preview_id: String`（前端传 base Tracking 句柄 `commandPreviewId`，即现有签名不变）。
- `src/lib/api.ts`：
  - `startUpdate` 改为 `startUpdate(skillIds: string[], onEvent: (event: TaskEvent) => void, scope: ScopeId, previewId: string): Promise<string>`，invoke `start_update` 传 `{ skillIds, previewId, scope }`。
  - `previewCliCommands` 与 `previewUpdateChanges` 的 TS 签名不变。
- `src/components/update-dialog.tsx`：
  - 去掉 `changeBaseId` state 及 `changesMatchBase`；`activeChanges = !changesStale ? changePreview : null`（保留其余 `changesStale`/`mustRepreview` 逻辑）。
  - `launch(names, previewId)` 调 `startUpdate(names, onEvent, scope, previewId)`（不传 `changeId`）。`effectivePreviewId = activeChanges?.commandPreview.id ?? basePreviewId`。
  - 重试路径（`onExecute={(id) => launch(names, id)}`）中 `CliRetryControl` 走 `previewCliCommands` 得到新 Tracking 句柄 id，启动 Tracking 目标即可（与现状 retry 不带 change id 行为一致）。
  - `cli.command_changed` 的 `useEffect` 保持 `changesStale=true`、收起 diff、`commandPreview.refetch()`。`preview_changes`（`prepareChanges`）失败若返回 `cli.command_changed`（base 句柄失效），同步触发 `commandPreview.refetch()` 让下一次「重试」拿到新 Tracking 句柄。

---

## 6. Git Pinned 归档获取（`SourceArchives` 增量方法，不动 check）

在 `src-tauri/src/update/archive/acquisition.rs` 给 `SourceArchives` 增加一个内部方法（check 用的 `acquire` 完全不改）：

- `pub(crate) async fn acquire_commit(&self, source: &str, commit: &str) -> Result<AcquiredArchive, crate::update::archive::ArchiveError>`（返回错误用 `ArchiveError` 以便模块映射；若 `ArchiveError` 可见性不够则调为 `pub(crate)`）：
  - 按 `cache_namespace` + `commit` 做 in-flight `Shared` future 去重（复用 `self.acquisitions` 机制）；
  - **不做 `cache.fetched_at` 的 6h TTL 拒绝**：直接尝试在 `spawn_blocking` 中 `cache.load(commit, namespace, ...)`（按现有 `load` 实际参数签名）加载该不可变 commit 的磁盘归档；命中则返回 `AcquiredArchive { archive, fetched_at_epoch_ms, cached: true }`；
  - 未命中/损坏才 `client.download_archive(source, commit).await` → 检查压缩字节 `limits.max_compressed_bytes`（超限返回 `ArchiveError::TooLarge`）→ `spawn_blocking` 中 `SourceArchive::from_tar_gz` + `cache.store`（store 失败仅忽略或保留现状策略）→ 返回；
  - 实例使用方式：模块在一次 `preview`/`preview_changes`/`prepare_auto_update` 准备过程内创建短生命周期 `SourceArchives`（共享模块持有的 `Arc<dyn ArchiveClient>` 与磁盘 `CommitArchiveCache`、模块 `limits`），函数返回即 drop 实例，内存 in-flight 与 `Arc<SourceArchive>` 随之释放（磁盘缓存保留）；Git 目标文件夹提取 `extract_folder` 与目标指纹计算都放在 `spawn_blocking` 中，`_target_guard` 在算完 diff 后于函数返回时 drop（与现状一致）。
- 归档 `TooLarge`/`TooManyFiles`/`Invalid` 在模块内映射为 `AppError::update_preview_failed(...)`；`ArchiveError::Fetch(e)` 用 `e.to_app_error()`。

---

## 7. Skill auto-update runner 与摘要口径

- `src-tauri/src/skill_auto_update_runner.rs` 的单 skill 循环改为：
  1. `read_model.detail` 与 `policy.service.authorize` / `runtime_blockers` 预检保持现状（`unmanaged`/`copy_only`/`canonical_missing`/`local_modified`/`local_unknown`/`copy_attachment`/`broken_attachment` 等阻塞 reason 保留）；
  2. 调模块 `prepare_auto_update`（通过 `TaskManager` 暴露的内部窄转发方法 `pub(crate)` 调模块，或 runner 拿到模块引用；优先经 `TaskManager::prepare_auto_update_target(scope, skill_id)` 单点转发（返回 `Result<Result<AutoTargetReady, AutoTargetSkip>, AppError>`），保持模块归 `TaskManager` 拥有）。`Err(AutoTargetSkip)` → 写 `RunEntry { state: "skipped", reason: Some(skip.reason_str()) }`；成功拿到 `handle_id` 与 `target`/`command` 展示字段填入 `RunTarget`/`RunEntry.command`（不再从 `command_preview.entries` 找 `entry.command`，Pinned SkillHub/ClawHub `command` 为 `None` 时与现状 `entry.command` 为 None 一致——核实现状：runner 从 `command_preview.entries` 找第一个 `Some(command)`，Pinned 全 native 时就是 `None`，Git Pinned 时是 `skills add repo#<commit>`，保持一致即可）；
  3. 调改造后的 `TaskManager::start_auto_update_skill(scope, skill_id, handle_id, authorization, sink)`：
     - 模块 `prepare_start`/`bind` 返回 `Expired` → `skipped` + `preview_expired`；`Drift` → `skipped` + `preview_drift`；`TaskBusy` → `skipped` + `task_busy` 并 `break`（与现状 busy 中断后续目标一致）；其它启动错误 → `failed` + `"start_failed"`。
  4. 等待任务终态（现有 `RUN_TIMEOUT` 与 channel 处理保留）：若失败行或任务级错误携带 `error.code == ErrorCode::CliCommandChanged`（已核实 Update 链路中该码只在写前抛出），映射为 `state: "skipped"`, `reason: Some("preview_drift".into())`，不计入 `consecutive_failures`（`record_run` 只对 `"failed"` 加计数，天然满足）；`AutoUpdatePolicyChanged` 仍映射 `"policy_disabled"`，其余失败沿用现状 `reason`（尽量映射 `error.code.as_str()` 时优先用 `REASON_KEYS` 已知键）。
- 前端 `src/components/skill-auto-update-settings.tsx` 的 `REASON_KEYS`：核对 `preview_expired`、`preview_drift`、`no_update` 是否已存在键与 `zh-CN`/`en` locale 文案；缺失则补齐 `src/i18n/locales/{zh-CN,en}/settings.ts` 对应键值，使所有模块可产出的 reason 都有自然语言文案而非原样英文码。

---

## 8. 清理项

- 删除 `src-tauri/src/tasks/update/preparation.rs` 中 9 方法 `Sources` trait 与 `LiveSources`（归档/执行走 `ArchiveClient`/`ProcessExecutor`）。
- 删除 `src-tauri/locales/en.json` 与 `zh-CN.json` 中三条仅供桩使用的键：`update.prep.test_git_archive`、`update.prep.test_git_commit`、`update.prep.test_run_stage`（确认全仓无其它引用后再删，并跑现有 `every_key_used_in_the_crate_exists_in_the_catalog` 测试确认无悬空引用）。
- 若 `Origin`、`TargetBinding`、`ChangesRecord` 已无其它调用方则删除或收敛到模块内部快照结构；`ItemIdentity` 可留在 `changes.rs` 供模块快照比对复用。Batch 仍在用的类型（`UpdateItem`、`UpdatePlan`、`ExecutionPlan`、`plan_updates`）保持可编译且行为不变。

---

## 9. 测试计划（`replace, don't layer`）

1. **新模块接口测试**（放在 `src-tauri/src/tasks/update/target.rs` 内 `#[cfg(test)] mod tests` 或 `target/tests.rs`）——跨模块外部接口断言：
   - Tracking/Pinned 命令投影与目标字段（Git Pinned 命令含 `#<40位commit>`，展示 `item.source` 不被改写，Tracking ref 单独保存）；
   - Tracking ref 恢复矩阵：Global v3、Project v1、Project v2；branch `Some("main")`、tag `Some("v1.2.0")`、默认分支 `None`（`ref` 键被移除）；成功路径与**写后指纹不符仍恢复 ref**路径；`restore_reference` IO 失败路径（锁文件只读/异常时行报 Failed 且 baseline 不误标成功）；
   - 单句柄一次性消费：成功注册后重放同一 `previewId` 拒绝（`cli.command_changed`）；
   - `task.busy`（先用另一个持 permit 的任务占位）失败后**不重备句柄直接重试成功**；
   - TTL 边界：`899_999` / `900_000` ms 有效，`900_001` ms 过期（Expired 作废句柄）；
   - 容量 32：插入第 33 条只淘汰最旧一条，其余 31 条旧句柄仍可用；同 skill 连续两次 `preview_changes` 后旧 staged 目录从磁盘消失、若旧句柄已被运行任务持 `Arc` 则运行中目录仍在任务结束后删除；
   - `BindFailure` 区分 `Expired`/`Drift`/`StagingInvalid` 与 IPC 错误码映射：手动 Update 的 `Expired`/`Drift` 均为 `cli.command_changed`、`StagingInvalid` 为 `verify.failed`，任何路径都不返回 `batch.target_changed`；Git 未知句柄与 Marketplace 未知句柄一致拒绝；
   - auto-update：`no_update` 按指纹相等（可构造 diff 非空但指纹一致或直接用一致指纹用例断言不经 diff 列表判断）、`preview_expired`、`preview_drift` 映射与 `record_run` 连续失败计数不累加。
2. **替换旧测试**：
   - 移除/重写 `preparation/tests.rs` 中依赖 `Sources` 桩、`Plan.prestaged` 或 `split(" --dir ")` 抠路径的测试（迁入上面的模块接口测试；删除 `git_missing_cache_still_confirms_commands_and_rejects_changed_lock_source` 中 Git 缓存 miss 特赦断言，改为统一拒绝）。
3. **保留外层集成测试并最小更新**：
   - `src-tauri/src/tasks/manager/tests/update_changes.rs` 保留全部外层行为覆盖，更新：单 `previewId` 参数、失败也恢复 ref 的新断言（原 `:402-407`）、auto-update reason/state 新口径（补齐并核对 `auto_update_runner_*` 用例）。全仓 grep `start_update(` / `start_update_with_changes(` / `start_auto_update_skill(` 修正其余 Rust 测试调用签名。
4. **前端与 Fake backend**：
   - `src/test/fake-backend.ts`：增加 `updatePreviewHandles: Map<string, { scope: ScopeId; skillIds: string[] }>`；`preview_cli_commands` 对 `action: "update"` 返回带新句柄 id 的 preview 并登记；默认 `preview_update_changes` 保持可覆盖（未覆盖时报原 `verify.failed` 兼容现有测试，但测试覆盖时可返回自定义 `commandPreview.id`；同时在默认/覆盖后把返回的 `commandPreview.id` 也登记为合法句柄）；`start_update` 要求 `previewId` 在 map 中存在且 scope 匹配，不存在报 `{ code: "cli.command_changed", retryable: true, ... }`，启动任务成功后从 map 消费该 id；去掉旧 `commandPreviewId`/`changePreviewId` 分支。
   - 更新引用 `startUpdate(` 或断言 `commandPreviewId`/`changePreviewId` payload 的前端测试（如 `update-dialog.changes.test.tsx`、`update-dialog.cli-commands.test.tsx`、`App.update-exec.test.tsx` 等）；补一条 `task.busy` 失败后不重备直接重试成功的测试。
   - 跑 `./node_modules/.bin/tsc --noEmit` 与相关 `./node_modules/.bin/vitest run`，后端跑 `cd src-tauri && cargo test` 相关模块与全量测试。

---

## 10. 验收清单

- [x] `GLOSSARY.md` 新词条与 ADR-0047、本规格一致；
- [x] `src-tauri` 编译无 warning 级别新增错误，`Sources` 与 3 条测试 i18n 键已删；
- [x] `start_update` IPC 仅收单 `previewId`，前端、Fake backend 与测试同步；
- [x] Batch Update 与只读 Update check 行为测试原样通过；
- [x] `cargo test` 全绿，前端 `tsc --noEmit` 与 `vitest run` 全绿；
- [x] 规格 Status 更新为 `implemented (2026-12-24)` 并补实施记录。

## 实施记录（2026-12-24）

- 深模块落于 `src-tauri/src/tasks/update/target.rs`（`UpdateTargets` 克隆句柄包装 `Arc` 内部表，`SourceProbe` 私有窄端口 6 个必填方法，时钟闭包注入），单元接口测试位于 `src-tauri/src/tasks/update/target/tests.rs`（24 个接口测试）。`preparation.rs` 与其内部实现测试 `preparation/tests.rs` 已删除；9 方法 `Sources` trait 与语言包中 3 条 `update.prep.test_*` 桩文案同步移除。
- `UpdateItem` 拆分为候选载体（`marketplace_record` 事实字段 + `prepared_target: Option<UpdateTarget>` 仅用于规划期绑定）与进入 session 的 `PreparedUpdateItem`（`Deref` 到 `UpdateItem`，持非空强类型 `target: UpdateTarget`），`into_execution` 是唯一的非空目标转换口；`UpdateAction` 完全按 `Tracking`/`Pinned` 目标变体路由，`prestaged` 标志不再被 Update 分支读取。Batch 继续走 `plan_updates(...).into_execution()`（Git Tracking 目标，不带模块本地指纹前置检查）。
- `PlannedMutation::with_update_target_commands` 在 permit 下、任务注册前按当前 runtime 重算命令投影并与句柄确认时的命令快照比对，再写入 session `expected_commands`；`with_command_preview` 仍专供 Install/Uninstall。
- `SourceArchives::acquire_commit` 新增按不可变 commit 获取归档（不看 6h TTL、共享磁盘缓存目录与短生命周期 in-flight 去重、解压落盘走 `spawn_blocking`），`acquire` 供只读 check 的原逻辑零改动。`UpdateTargets` 每次准备用短生命周期 `SourceArchives` 实例并在提取/指纹计算后释放内存索引与 Git 临时目录。
- `TaskManager` 持有 `update_targets` 并对外提供单句柄 `start_update_with_preview` 与内部 `prepare_auto_update_target`、返回 `AutoUpdateStart` 的 `start_auto_update_skill`；免预览 `start_update` 仅 `#[cfg(test)]` 保留。Tauri `start_update` IPC 参数收敛为 `previewId: String`；`api.ts`、Fake backend（Map 登记/校验/消费句柄，override 同样自动登记）与 `update-dialog.tsx` 同步更新，前端去掉 `changeBaseId` 代理比较并在 `task.busy` 时保留同一预览直接重试（已补前端测试）。
- Skill auto-update runner 改为一次 `prepare_auto_update_target` 获取单个 Pinned 句柄，`no_update` 用本地与目标指纹相等判定，过期/漂移/写前 `cli.command_changed` 映射为规格 `skipped` + `preview_expired`/`preview_drift`，写后 `verify.failed` 仍为 `failed`（已补 `entry_from_event` 分类单测）。前端 `REASON_KEYS` 已覆盖全部输出 reason，无需新增词条。
- 顺带修复了 HEAD `e145832`（Windows 支持提交）引入的两处**存量**测试失败（本次未改其产品逻辑）：
  1. `changes/tests.rs` 因 `e145832` 删除 `changes.rs` 顶部 `PermissionsExt` 导入导致 macOS 测试编译失败，在测试文件显式补回 `#[cfg(unix)] use std::os::unix::fs::PermissionsExt as _;`；
  2. `src-tauri/tests/security_audit.rs` 中 `project_scope_grants_only_the_registered_root_and_rejects_escapes` 误用 `.split("#[cfg(test)]").next()` 被 `scope_layout.rs:15` 的 `#[cfg(test)] use std::fs;` 提前截断，改用该文件已有的 `production_prefix()` 辅助函数。
- 验证结果（2026-12-24，macOS）：
  - `src-tauri`: `cargo test` 全目标 `exit=0`（lib 985 通过 / 0 失败，外部集成测试全过）；
  - 前端 `./node_modules/.bin/tsc --noEmit` `exit=0`；
  - `TZ=Asia/Shanghai ./node_modules/.bin/vitest run` `exit=0`（63 文件 / 612 测试全过）。
