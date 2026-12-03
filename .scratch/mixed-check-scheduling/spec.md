# Check attempt：集中混合来源调度

Status: implemented and verified
Date: 2026-12-03
Review baseline: `c04a520`

## 目标与范围

用户完成并提交原架构报告候选 01–03 后，选择继续候选 04：让现有
Check attempt module 承担 Git 与 Marketplace 的完整调度和报告组合。
沿用本次会话已经确定的“保持现有行为”约束。

重构前 Global 和 Project 调用方分别计算 Marketplace 剩余额度、创建共享
semaphore、组合两路 future，并在 Git 报告完成后追加 Marketplace 结果。
Marketplace module 同时承担版本比较与另一套调度。调用方需要掌握一次
Check attempt 的多步组合协议，新增来源规则容易在两个 Scope 间产生偏差。

本轮覆盖 `update/attempt.rs`、`update/mod.rs`、`update/project.rs` 与
`marketplace/updates.rs`，以及直接相关测试。保持 IPC、前端、checker 的
公开构造方式与配置、来源身份、指纹算法、缓存格式、默认值和持久化规则。
检查仍为只读，不取得 Mutation task 的 permit。

遵守 ADR-0009/0012/0013/0015/0030/0034/0035；使用 GLOSSARY 中的 Check
attempt、Update check、Marketplace source、Marketplace version、Scope 等
现有术语。没有新增领域词汇或需要重开的 ADR。

历史 `.scratch/check-attempt-scheduling/spec.md` 记录了 2026-11-07 的
Git 调度集中设计；Marketplace 接入后的实际行为是本轮保持不变的基线。

## Module 与 interface

继续加深现有 Check attempt module，概念 interface 为：

```text
run(prepared_scope_check, scheduling_limits, source_executors)
    -> UpdateCheckReport
```

- prepared input 包含当前报告时间、无法检查的 Skill 结果、已经 Ready 或
  仍 Pending 的有序 Git groups，以及读取的 Marketplace records 和已解析的
  selected names。Marketplace 筛选与编号仍在其分支开始计时之后执行。
- limits 使用现有 max_sources、concurrency、deadline_ms，不增加用户配置。
- source executors 保留 Scope 的 Git group adapter，以及现有真实来源查询
  与可控测试查询所需的 Marketplace adapter。检查所持资源属于本次调用。
- 调用方一次 await 得到完整报告，不再维护剩余额度、共享 slots、join 或 merge。
- 具体 Rust 类型名及私有 helper 的拆分留作实现细节；interface 保持在应用内部。

| 所有者 | 职责 |
| --- | --- |
| Global / Project checker | 保持前置读取与错误顺序，解析所选 Skill ID，验证目标和来源分组，判断 Git Ready/Pending，构造来源 adapter |
| Check attempt module | Git 优先额度分配、Marketplace 各来源额度、共享并发额度、两路计时与排队、超时结果、释放资源、完整报告组合 |
| Git / Marketplace adapter | 保持各来源的查询、缓存和指纹/版本比较，生成来源特有的成功、跳过、失败结果与说明 |
| Global state / Project lifecycle | 保持全量持久化、Project revision 校验、Invalidated check 和读写失败警告 |

seam 放在完整 Check attempt 的执行 interface。调度属于 in-process；
Git/Marketplace 网络依赖通过已有可替换查询 adapter 控制。真实查询和测试
查询构成实际变化，复用已有 seam，无需通用任务框架或动态来源注册。

允许 module 内保留 Git 和 Marketplace 的私有调度 helper，以承载当前差异。
现有 `marketplace::updates::check/merge` 的多步组合职责必须收回；
Marketplace 代码专注来源查询与单项比较，不再独立维护来源预算、计时循环和
最终报告统计。只把两个 Scope 的 join 包一层、仍让调用方管理 slots 或预算，
不符合本轮目标。

## 必须保留的行为

### 额度、选择与并发

1. Git group 的单位仍是既有 source identity/ref。Global 新鲜 tree cache 是
   Ready，不占预算；Global generic Git 与全部 Project groups 仍是 Pending，
   archive 命中也需先解析 commit，因此仍占预算。
2. Git 按现有分组顺序接纳前 max_sources 个 Pending；Marketplace 额度为
   `max_sources.saturating_sub(Git Pending 数量)`。使用原始 Pending 数量，
   不按成功数、实际发出请求数或最终命中缓存数返还额度。
3. SkillHub 和 ClawHub 分别维护选择后记录的索引，各自最多使用同一个剩余
   额度。二者不互相扣减；不是把三类来源改为一个全局总数上限。
4. Marketplace 先按 selected 筛选，再沿 Records 的 BTreeMap 顺序为各来源
   计额。每条安装记录占一个额度；不按上游仓库或相同 coordinate 合并。
5. 两路继续共享一次 Check attempt 内的 semaphore，总活动检查数上限为
   `concurrency.max(1)`。保留两路各自的 buffered scheduling 和 join 运行方式；
   不增加公平队列、来源抢占或跨 Scope 的全局限流。
6. 零额度、空选择、只有不可检查项、只有 Ready cache 和只有 Marketplace
   的输入保持现有结果。失败局限于所属来源，不阻止其他来源产生结果。

### 计时与资源

7. 保留 Git 与 Marketplace 两路各自的绝对 deadline 和建立时机。Git 在
   Ready/Skipped 准备后开始，deadline_ms 至少取 1；Marketplace 在其检查
   future 首次执行时建立 deadline，使用原值，包括 0。
8. semaphore 排队属于各路剩余时间；完成一项不重置 deadline。Git 对所有
   已接纳但未完成的 group 生成超时结果，包括未开始的 group；Marketplace
   继续让所有记录经过原 buffered stream：超额记录在被 poll 时产生 Skipped，
   已接纳记录逐条经过 timeout_at，包括进入 buffer 时已经过期的记录。
   Marketplace 超时仍使用 marketplace_unavailable("检查更新超时")，包括
   ClawHub；provider 自身的错误原样保留。零 deadline 不等于承诺完全不会
   poll provider。不能通过新增统一外层 timeout 或 Git 式补全循环改变这些行为。
9. Git 的 active stream 和拥有 SourceArchives 的 executor 在该分支结束时
   释放，即使 Marketplace 仍在等待。整个 attempt 被 drop 时，两路 future
   及其拥有的资源一起释放。保留现有 Git worker 的取消信号和清理行为。
   Generic Git 的 blocking 打包 worker 保留 TempDir 并协作取消，drop 发出
   取消信号，不增加等待 worker 退出的同步 join。Marketplace 检查本身没有
   blocking worker；安装/内容预览的 blocking 路径不属于本轮。
10. Relocate/Forget 仍控制结果发布，不新增立即取消网络请求的语义。

### 结果与发布

11. Git 保留 Ready、Skipped、完成顺序、原 group 顺序超时结果的聚合阶段；
    sources 继续按不区分 ASCII 大小写的来源名及 ref 稳定排序，warnings 只做
    既有相邻去重。现有 Git 来源上限警告的数量仍只针对 Git Skipped。
12. Marketplace 每个结果追加一个 source，维持其完成顺序并排在 Git sources
    后面；不新增来源排序。最终 skills 仍按 name 稳定排序，不新增同名去重。
13. Marketplace NotChecked 增加总 skipped_source_count，但不补写 Git 的来源
    上限警告；cached_source_count 仍只由 Git 状态得出，Marketplace 行保持
    cached=false。last_success_at_epoch_ms 继续取合并结果中的最大值。
14. checked_at_epoch_ms 仍由 Scope 读取 Lock 后捕获；Git 保留现有 Clock 和
    cache 时间，Marketplace 成功时间继续取单项完成时的系统时间。
15. SkillHub 比较平台版本标签；ClawHub 比较 archive version 或 GitHub commit。
    同引用内容改变不触发 Update candidate，不以 content_hash 替代版本比较。
    provider 的代理、缓存、429/Retry-After 和错误规则保持由原 adapter 管理。
16. 保留最初的 ScopedLock/layout.lock 前置验证：它依序读取 Git、Marketplace、
    Expert pack workflow 并检查同名/目录冲突，不能用后续的单独 Lock 读取替代。
    之后的 Marketplace records → Git lock → 时间 → selection 顺序仍不变。
    Global 仅全量检查持久化；Project 继续由 project_checks 在计算后校验
    persisted revision，Invalidated check 不发布。单 Skill 检查不更新 Last check。

## 测试与实施计划

1. 在改生产实现前，对现有组合行为补 characterization tests：Git Ready/Pending
   与不可检查项计额、SkillHub/ClawHub 各自的正数额度、选择后的索引和报告
   聚合差异。现有 Marketplace 零额度测试不能证明正数额度相互独立。
2. 将这些场景迁移到生产调用的完整 attempt interface，使用现有可控
   GroupExecutor 和 Marketplace latest 查询 adapter，避免访问真实上游。
3. 通过同一次 attempt 中的真实 Marketplace records 与受控查询覆盖混合
   来源并发、排队超时、成功/失败并存、caller drop、Git 分支先结束后的资源
   释放、零额度/零并发/零 deadline，以及完整报告的排序、计数、警告与时间。
4. 将仅用两个 Git 风格 executor 模拟两类来源的旧 shared-slot 测试替换为
   完整混合场景。保留各 provider 的比较/协议测试、Git acquisition 测试及
   Global/Project cache、selection、持久化和 revision 测试；补齐前置验证
   错误优先级与混合报告的全量发布覆盖。
5. 迁移两个 Scope，删除其手工预算、semaphore、join、merge 协议；收窄
   Marketplace 检查为来源 adapter。确认没有新增公开配置或依赖。
6. 运行相关测试、完整 Rust 测试、Clippy、修改文件的 Rust 格式检查和
   diff 检查。本轮不改前端时不重复前端测试。仅在用户另行要求时 commit。

验收看 depth 与 locality：额度、排队、释放和完整报告集中在同一 module，
两个 Scope 和混合场景测试通过同一 interface 获得 leverage。删除这一层会把
整套组合协议重新散回 Scope 与 Marketplace 调用方，而不仅是少一个转发函数。

## 实施前基线

- `cargo test update:: --lib`：152 passed。
- `cargo test marketplace::updates:: --lib`：4 passed。
- `cargo test --test project_check_lifecycle`：7 passed。
- 独立事实复核已完成；额度、计时、资源释放、报告和前置错误顺序已写入方案。
- 用户已确认整体方案，随后按上述约束实施。

## 实现结果

`update::attempt::run(prepared, limits, git_executor, marketplace_latest)` 现在
一次返回完整 `UpdateCheckReport`。`PreparedCheck` 增加 Marketplace records
和已解析的 selected names；两个 Scope 均只准备输入和来源 adapter。

Check attempt module 计算剩余额度并拥有共享 semaphore。内部保留私有
`run_git` / `run_marketplace` 两路调度，维持各自的 deadline、buffer 和超时
规则；`append_marketplace` 保留原有报告追加顺序和统计。删除了
`SharedSlots` 包装与两个 Scope 的手工 join/merge。Git executor 仍在 Git
分支结束时立即释放。

`marketplace::updates` 收窄为 `latest_check` 来源查询 adapter 和单条 `row`
比较，保留 SkillHub / ClawHub 解析及错误语义；原 `check/check_with/merge`
的调度和聚合职责已移入 attempt。未新增依赖、公开配置或 IPC 变更。

## 行为证据

- 迁移前在原 Marketplace 实现上补充正数独立额度、选择后计额及报告合并
  characterization tests，6 项全部通过，再迁入完整 attempt interface。
- `update/attempt/tests/mixed.rs` 的 9 项测试覆盖真实 Marketplace records
  与受控查询：Ready/Pending/不可检查项计额、两种市场独立额度、共享并发、
  排队超时、零值配置、失败隔离、完成顺序、统计/时间、Git 提前释放和 caller
  drop。原 8 项 Git 调度测试保留，旧的两个 Git adapter 共享 slots 测试由真实
  混合场景替换。原 Marketplace 调度与 ClawHub 引用比较测试覆盖迁入此入口。
- Global / Project checker 新增前置错误顺序测试：Git 记录 → Marketplace
  记录及同名冲突 → Expert pack 记录，且先于空选择/Project ID 校验；失败不
  启动来源查询。
- Global 新增混合全量报告持久化和所选技能不推进 Last check 测试。
  `project_check_lifecycle.rs` 新增混合报告发布、持久化重读、单个 Marketplace
  技能及空选择不推进 Last check 的完整生命周期测试。既有 revision、
  Relocate/Forget、缓存、Git acquisition 与 provider 协议测试继续保留。

## 最终验证

- `cargo test update:: --lib`：163 passed。
- `cargo test marketplace::updates:: --lib`：1 passed；其调度覆盖已迁到 attempt。
- `cargo test --test project_check_lifecycle`：8 passed。
- `cargo test --locked`：**969 passed、0 failed、32 ignored**；library 为
  927 passed、23 ignored，integration 为 42 passed、9 ignored。相较前一轮
  全量结果净增 9 项通过测试；没有新增忽略项或额外排除测试。
- `cargo clippy --locked --all-targets --message-format=json`：通过；本轮修改
  文件无诊断。33 项既有 warning 位于未修改文件，未扩展范围修复。
- 修改的 7 个 Rust 文件以 `rustfmt --edition 2024 --config skip_children=true
  --check` 检查通过；`git diff --check` 通过。
- 本轮未修改前端，未重复前端测试。用户已要求提交本轮变更。
