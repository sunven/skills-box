# Update 来源准备与确认

Status: complete
Date: 2026-12-03
Review baseline: `2c20b50743cc19cf7c246d6a2f1fee16c1e0873d`

## 目标

加深 Update module，集中来源准备、确认目标、暂存和执行交接协议。
当前这些知识分散在 TaskManager、命令预览与 UpdateAction；调用方需要
维护来源计划的组合约束，以及 staging 成功和失败映射。

用户从全库架构报告中选择候选 01。两轮设计选择及完整方案均已确认。

## 已确认决定

2026-12-03，用户回复“按推荐”，接受第一轮两项建议：

1. **行为保持。** 保持现有 IPC、任务事件、取消窗口和失败处理，只调整
   内部职责。现有行为测试约束重构，不同时改变产品规则。
2. **三来源与完整过程。** 覆盖 Git、SkillHub、ClawHub 的预览、确认后
   准备，以及交给 UpdateAction 执行的过程。Update module 集中来源依赖、
   确认目标、暂存及失败隔离。TaskManager 保留 permit 和任务注册；
   Mutation session 与 Skill publication 保留既定职责。

同日，用户再次回复“按推荐”，接受第二轮三项建议：

3. **Batch 接入。** Batch Update 的现有 Git 路径也复用加深后的 Update
   module；保留 Batch 自身确认、停止、重试规则与 Marketplace 排除规则。
4. **预览与暂存所有权。** Update preview cache、确认有效性和暂存资源由
   Update module 集中管理；保留现有下载时点、有效期和资源释放规则。
5. **行为验收。** 以完整预览、确认到启动的 interface 行为测试作为主要验收。
   覆盖固定目标、来源依赖隔离、过期确认和资源释放；保留必要的 permit、
   session、publication 集成测试，替换重复的内部计划拼装测试。

## 代码事实与既有约束

- 单项 Update 与“更新全部”共用 `preview_update_commands` 和
  `start_update_with_preview`。真正的 `BatchAction::Update` 使用另一套
  Batch preview/revision 协议，明确排除 SkillHub 和 ClawHub；二者都复用
  `plan_updates` 与 UpdateAction。不能把“更新全部”当成 Batch operation。
- Git 预览固定源、原 lock ref、名称、Agents 与命令，不固定本次上游 commit。
  SkillHub 固定 Marketplace version、SKILL.md、CLI program 与 staging 路径。
  ClawHub archive 固定版本，Start 对重新获取的同版本清单验包；GitHub-backed
  ClawHub 固定 repo/path/commit/contentHash，并重新解析核对。
- Marketplace Update 在 Start 检查 15 分钟有效期；Batch preview 的有效期为
  30 分钟。预览有效期不等于临时目录的即时销毁时间。
- ClawHub 在取得 mutation permit 和注册 Task 前下载并验证暂存内容。
  SkillHub 在 preview 创建暂存目录，在 Task 内通过 CLI 下载。
- Update preview cache 达到 32 条时整体清空；成功注册 Task 后删除对应项。
  注册前失败保留缓存，临时目录由 cache、plan 与 worker 的实际所有权决定。
- ADR-0003 保留 Mutation session 执行协议，ADR-0016 保留 worker 对 permit
  和 Scope 的所有权，ADR-0021 保留 Batch 确认与逐目标执行规则，ADR-0026
  保留确认命令复核，ADR-0030/0035 保留来源身份和各自执行差异。

对应源码：

- `src-tauri/src/tasks/manager.rs:973`
- `src-tauri/src/tasks/manager/marketplace.rs:141,262,333,389`
- `src-tauri/src/tasks/batch.rs:425`
- `src-tauri/src/tasks/batch_execution.rs:200`
- `src-tauri/src/tasks/manager/scoped_mutation.rs:90,145`
- `src-tauri/src/tasks/marketplace/clawhub.rs:234`

## Module 所有权与 seam

| 所有者 | 职责 |
| --- | --- |
| TaskManager / scoped mutation | shutdown 检查、permit、持有 permit 的 Scope 解析与 blocking worker、Task 注册、marker、finish |
| Update module | 来源准备、依赖判断、预览和缓存、确认目标与有效性、暂存寿命、重新计划后的绑定、Update 命令及来源核验 |
| Mutation session | runtime / executor 调用、取消窗口、备份与写入阶段的既有执行顺序、事件和最终结果协议 |
| Skill publication | Marketplace 内容替换、记录、Baseline fingerprint、Agent attachments 和发布验证 |
| Batch module | Batch preview / revision、固定目标及资格、顺序执行、目标间停止、重试与结果汇总 |

Update module 的 implementation 可以由若干内部文件组成。优先放在
`tasks/update` 下，让本地计划与来源准备拥有同一个概念入口；文件名和
Rust 私有类型名是实施细节。TaskManager 持有其状态，Update module 不反向
持有 TaskManager，避免把 registry、permit 或 session 所有权迁入其中。

### Interface 的职责

调用方跨越同一 seam 完成以下活动：

1. **形成预览。** 提供已解析 Scope 与所选 Skills，取得现有的
   `CliCommandPreview`。来源解析、依赖筛选、目标信息和缓存留在 module 内。
2. **准备启动。** 提供选择与可选 preview ID，取得一个拥有准备资源的内部
   对象。它隐藏固定计划、ClawHub staging 和失败映射，不把这些细节交给调用方。
3. **在现有 permit 下绑定执行。** blocking planner 使用当下 Scope 事实
   重新计划，并让准备对象完成确认目标绑定及来源核验。完整命令确认仍在
   permit 内、注册之前发生；不得为缩短调用链而删除重复安全检查点。
4. **消费注册结果。** 只有注册成功才消费对应 preview；失败保留现有缓存。
   TaskManager 传递注册结果，不直接读写来源计划和 cache 字段。

这些是生命周期职责，不要求增加四个公开方法。生产调用者与协议测试跨越
同一内部 interface；IPC 保持原样。Batch 通过既有确认协议使用共同的 Git
计划和执行能力，不额外经过 Marketplace preview cache 或重复取得 permit。

### 计划和来源的表达

- 本地候选、准备中的来源与可执行计划在内部明确区分。Git、SkillHub、
  ClawHub 的来源数据使用受约束的内部变体，移除调用方手工组合
  `marketplace_record`、`marketplace_plan`、`clawhub_plan` 的要求。
- 预览、命令、依赖需求、before-write 与完成核验从同一来源表示派生。
  `cli/preview.rs` 保留通用展示、摘要与校验，来源判别回到 Update module。
  UpdateAction 使用该表示，保持 MutationAction 的既有执行协议。
- 来源 adapter 保留真实差异：Git CLI、SkillHub CLI、ClawHub 原生下载。
  不引入动态 provider 注册、通用任务框架或面向假想来源的扩展配置。
- 复用 CliRuntimeProvider、ProcessExecutor 和真实临时目录。上游观察与
  暂存的内部 seam 可使用 production adapter 和可控 test adapter，使
  SkillHub 与 ClawHub GitHub-backed 的准备协议也能在默认测试中验证。
  该 seam 限于 Update 准备需要的能力，不改造整个 Marketplace 读取体系。

## 必须保留的行为

### 确认强度与失败

- Git 保留原 source/ref 和命令确认规则，不升级为上游 commit 固定或
  Marketplace 式本地内容快照确认。无 preview 的内部 Git 入口仍可工作。
- Marketplace 必须有相符的已确认来源计划；缺 cache 时不能从 latest
  自动补一个计划。Git 缺 cache 时仍按现有规则重新计算并验证命令摘要。
- SkillHub 继续固定版本、markdown、CLI program；ClawHub 继续保持 archive
  版本或 GitHub-backed 完整 reference 的检查强度。archive 的同版本
  listing 在启动时重新读取，不擅自承诺预览时所有文件字节不变。
- 保持 SkillHub 与 ClawHub 的依赖隔离；Git runtime 缺失时，按原规则保留
  可执行的 Marketplace 项。保留预览时已确认的 skips，不让它们自动恢复执行。
- 单项 ClawHub staging 失败直接返回原错误。带原 preview ID 的多项启动
  若新增 staging failure，该行变为 skipped 后完整 preview ID 改变，整次
  在注册前返回 `CliCommandChanged`。这里尚未注册 Task、创建 Backup snapshot
  或写入 Canonical store，但先前可能已进行环境探测与下载暂存。
- preview ID 对 Scope、action 和完整 entries（含 reason 与顺序）计算摘要；
  不能只比较非空命令。CLI 实际调用前的 session 比较也必须保留。
- 保持本地漂移、根目录变化、TTL、runtime 变化等情形的原错误类型、优先级
  和发生阶段。preflight、before-write 与 publication 的失败处理不能互换。

### Lifetime 与取消

- ClawHub 下载和校验仍在取得 permit、注册 Task 前完成；SkillHub 预览时
  建目录、Task 内下载。网络准备不延长现有写槽占用范围。
- 取得 permit 后，blocking worker 持有它直到实际工作完成；请求丢弃不能
  提前放行另一写入。随后注册成功的 session 持有计划直到完成。
- HTTP future 被丢弃时释放其准备所有权；已开始的 blocking 解压允许按
  现有规则结束。临时目录在最后一个拥有者结束后释放，不承诺同步中断。
- 保持 Update cache 容量、命中及注册成功后消费的规则。15 分钟校验不新增
  定时清理；关闭对话框也不新增删除缓存的副作用。SkillHub cache 持有资源时，
  注册失败不能把其资源当作泄漏强行删除。
- 启动前失败保留 preview；成功注册后的失败或取消不恢复 preview。
  retry 重新预览失败项，不重放成功项。保持 Batch 的 30 分钟确认规则。

## 测试证据与实施验收

- `marketplace/clawhub/package.rs` 中的真实入口测试已经覆盖无 Git runtime
  时混合来源继续执行 ClawHub、以及 ClawHub 不探测 SkillHub。它们是
  2026-11-28 的 `07cdf83` 回归锁，不能将已修复问题再列为当前缺陷。
- `manager/tests/marketplace.rs` 的部分确认测试直接构造计划并调用
  `apply_pinned_updates`，不覆盖完整启动链路。
- 多项 ClawHub stage 失败导致整次确认拒绝，已补真实 HTTP/ZIP fixture 的
  TaskManager 入口测试；单项保留原 `VerifyFailed`，多项为
  `CliCommandChanged`，两者均无 Task 事件、Backup 或 Canonical store 写入。
- Update TTL、cache eviction、请求丢弃与注册失败的 staging 释放，已通过
  可控时间、Notify 信号与真实临时目录验证，不依赖 sleep 或读取 cache 字段。

### 测试矩阵

| 行为 | 验收方式 |
| --- | --- |
| Git、SkillHub、ClawHub 的正常 preview → start | 从同一 interface 驱动，观察目标版本、最终事件、文件与实际执行记录 |
| 无关 runtime 缺失 | Git / Marketplace 混合、纯 ClawHub；保留 07cdf83 的真实入口回归 |
| 固定目标及确认漂移 | SkillHub 版本 / markdown / program、ClawHub reference 或来源类型、Scope / revision / 本地内容变化 |
| 已确认 skip 与新 staging failure | 前者不被重新授权；后者保留单项原错误、多项确认拒绝 |
| TTL 与 cache | 可控时间验证有效期；注册失败仍可按原规则重试，成功注册消费，容量清理遵守原规则 |
| staging 寿命 | 可控暂停与完成信号，观察临时目录是否仍存在；覆盖请求丢弃、注册失败、cache 所有权和 session 结束 |
| Batch Git | 继续跨共同执行 seam，保留自身预览指纹、Marketplace 排除、目标间停止和 retry |
| 所有权与正式写入 | 保留 scoped worker / shutdown / permit、session 事件及 publication 安全与部分失败集成测试 |

协议测试优先使用真实临时文件系统与可控外部 adapter；下载和包校验继续
由既有 HTTP/ZIP fixture 测试覆盖。test adapter 不能替代真实包验证。
只在完整行为覆盖建立后删除重复的内部计划拼装测试，失败注入与资源所有权
测试各自保留。默认验证不依赖已安装的宿主 CLI 或真实公共网络。

### 实施顺序

1. 跑现有 Update、CLI preview、Marketplace / ClawHub、Batch 和 scoped
   ownership 相关基线；为当前缺少锁定的确认与寿命行为补必要测试。
2. 引入内部来源及准备状态，将 preview/cache/确认/staging 规则收回 Update
   module。每迁移一条来源路径，验证上述行为保持。
3. 迁移命令预览与 UpdateAction 的来源判断，接入 Batch 现有 Git 路径。
   删除 TaskManager 中的 staging 映射、来源计划回填及 cache 直接操作。
4. 替换重复测试，运行受影响测试与完整默认 Rust suite；执行适用的格式、
   lint 和 diff 检查。真实 CLI / 网络测试保留原有 opt-in 规则。

### 架构完成条件

- TaskManager 无需知道 ClawHub staging、SkillHub plan 或来源失败映射。
- 命令预览、准备与执行共享来源表示；调用方不再构造无效来源组合。
- preview 和暂存的所有权集中，注册失败、成功与丢弃的规则能通过 interface
  验证，不要求测试访问内部 HashMap 或给计划字段逐个赋值。
- 删除加深后的 module 会把确认、依赖和资源寿命协议重新散回多个调用者：
  这证明 depth。共享 interface 提供 leverage，规则和验证集中提供 locality。
- IPC、事件、错误语义、取消和 Batch 产品范围保持已确认约束。

## 确认状态

2026-12-03，用户回复“确认”，接受完整设计与实施。无待回答的范围分支。
实施前基线：`cargo test --lib --quiet`，873 passed、0 failed、23 ignored。

## 领域与文档

使用已有 Update、Update target、Mutation session、Skill publication 和
Batch operation 术语。本轮尚未产生新的领域概念，也未改变 ADR 的产品决策；
因此目前无需新增 GLOSSARY 条目或 ADR。

## 实施结果

2026-12-03 已完成：

- `tasks/update/preparation.rs` 中的 `Updates` 拥有 preview cache、来源准备、
  固定目标复核、TTL、暂存与注册结果消费。`PreparedUpdate` 随 blocking planner
  一起进入现有 permit，完成本地重计划及绑定。TaskManager 不再持有或操作
  Update 来源计划、ClawHub staging map 或失败 map。
- `UpdateItem` 的私有 `Origin` 变体替代三个独立 Option。
  `ExecutionPlan` 只能从已绑定来源构造；未准备的 Marketplace 候选和未暂存的
  ClawHub 不能进入 UpdateAction。Batch Git 也通过这一转换进入执行。
- `tasks/update/commands.rs` 集中 Update 命令投影；通用命令摘要及验证仍在
  `cli/preview.rs`。现有 Session 与 Publication 检查时点保留。
- 内部 `Sources` seam 有 `LiveSources` 与可控测试 adapter。ClawHub 原生
  staging 与独立安装共享实际下载 adapter；Update 在调用它之前复核完整目标。
- 新增 16 项准备协议测试与 2 项 TaskManager 真实下载失败回归测试。
  旧的手工固定计划测试被完整 preview → bind → session 测试替换；另一个
  manager 测试扩展为 preview → start → 最终事件验证。Publication 的失败注入
  测试保留，仅调整受约束计划的构造。

## 最终验证

- `cargo test --locked --quiet`：**932 passed、0 failed、32 ignored**。
  其中 library 为 890 passed、23 ignored；integration 为 42 passed、9 ignored。
  相比 library 基线净增 17 项通过测试。原有真实 CLI / 公共网络 opt-in 测试
  按原规则忽略。
- `cargo clippy --all-targets --locked`：通过，无本轮修改文件的诊断；全仓仍有
  36 处已有 warning（编译多个 target 时重复报告）。
- 新增 Rust 文件的 `rustfmt --check` 通过。对修改文件分别比较 HEAD 与工作区
  的 rustfmt 差异，新增格式差异为 0。`cargo fmt --all -- --check` 仍报告 7 个
  文件的既有格式差异，未扩大本轮变更去清理这些历史差异。
- `git diff --check` 通过。无 IPC、前端或 Cargo 依赖变更。

主要行为证据位于 `src-tauri/src/tasks/update/preparation/tests.rs`：固定 SkillHub
版本/markdown/program；ClawHub 完整 GitHub reference 与来源类型变更；15 分钟
有效期临界点；32 条缓存清空；Git 缺 cache 与已确认 skips；本地内容、记录和
Scope 漂移；请求丢弃、注册失败、注册成功、session 失败/取消后的资源寿命。
整个验证使用本地 adapter 与真实临时目录；现有 HTTP/ZIP fixture 继续验证
实际 ClawHub 下载及验包。

## 后续行为扩展

2026-12-06，用户在[Skill 更新差异预览](../update-diff-preview/spec.md)中选择方案 A：
单项 Skill Update 入口的预览必须与随后安装的目标内容一致。该决定扩展本文的
“必须保留的行为”：

- Git 单项更新需固定本次目标内容，并单独保留原始跟踪 ref，不再停留在
  “原 source/ref、不固定本次上游 commit”。
- SkillHub 需将完整 CLI 暂存与验证提前到预览阶段，执行消费同一内容。
- ClawHub archive 需将指定版本的全部文件集与摘要绑定到预览；GitHub-backed
  路径沿用现有固定 reference，并将实际暂存文件用于比较与执行。

扩展仅限单项 Update 入口；“更新全部”和 Batch 保持本文语义。扩展已于 2026-12-06
按新规格实现（Git 固定 commit 并在成功后恢复原 ref、SkillHub 预览时暂存、
ClawHub 复用预览暂存）；真实 CLI 行为仍按 opt-in 规则验证。
