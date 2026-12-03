# Independent MCP：集中宿主语义

Status: implemented and validated
Date: 2026-12-03
Review baseline: `0ab6f3737dfbcbd627204db95546788743e782e3`

## 目标与已确认范围

用户完成并提交架构候选 01 后，选择继续原报告的候选 02：集中 Independent
MCP 的宿主语义。Configuration 已具备格式保留、备份与并发检查的 depth；
本轮加深跨文件配置、原生观察与执行之间的 module，不另建只转发的小层。

2026-12-03，用户确认：

1. **Q1：保持现有行为。** 保留 IPC、错误顺序、确认有效期、写入选择、
   取消与凭据保留规则。独立行为问题另行记录，不混入本次重构。
2. **Q2：覆盖完整宿主规则。** 同时覆盖 Codex、Claude 的读取、预览、
   写入和核验，以及显式 Check / Login / Logout 的宿主处理；这些运行操作
   仍独立触发，并保留各自取消流程。

本轮使用既有 Independent MCP configuration、MCP configuration layer、Agent、
Scope、Project 等术语。遵守 ADR-0042/0043；原生 Plugin 不纳入改造，
继续遵守其独立官方写入规则。本轮不增加宿主、能力或 UI，不新增领域词汇或 ADR。

## 当前摩擦

`service.rs` 需要先读 Configuration，再补 Codex 原生 layers 或 Claude
批准设置，拼完整指纹，再重复解释传输覆盖限制、选择官方写入或文件写入。
显式运行操作还在相同协调层解释状态响应、Claude 配置层和 Codex 授权 profile。
调用方掌握太多宿主顺序规则，导致 locality 较差。

主要位置（基线行号）：

- `src-tauri/src/independent_mcp/config.rs:125,203,321,399,460`：文件读模型、
  原生层补齐、计划和文件写入保护。
- `src-tauri/src/independent_mcp/service.rs:123,145,255,363,464,580`：配置根、
  完整观察、预览、确认启动、写入策略和显式运行操作。
- `src-tauri/tests/independent_mcp.rs`：默认文件行为测试。
- `src-tauri/tests/independent_mcp_native.rs`：真实 CLI 的 opt-in 完整流程。

## 职责与 interface

| 所有者 | 保留或集中承担的职责 |
| --- | --- |
| Independent MCP 协调层 | Project / Scope 解析与 revision，通用跨 Scope 编辑限制，preview token / TTL / cache，mutation guard，blocking worker，操作记录与中断显示，active action 与取消标记，IPC 返回 |
| Independent MCP 宿主 module | 配置路径解释，完整观察与宿主来源/继承语义，指纹证据组合，宿主资格检查，预览变更和后果，官方/文件写入选择，写后配置核验，Check/Login/Logout 的命令及响应解释 |
| Configuration 内部实现 | 原生 JSON/TOML 文档读写、未知字段与注释保留、文件路径保护、备份、并发复查与逐文件写回核验 |
| 原生 transport adapter | CLI 发现、RPC、进程执行与回收；继续复用已有 transport，MCP 不改造 Plugin 执行规则 |

内部 seam 让协调层跨同一 interface 完成：

- **观察**：从已解析 Scope 获取 Snapshot 和 CLI 可用性；原生 JSON、批准
  文件和指纹补齐留在宿主 module。调用方不再自行调用 reconcile。
- **准备**：用观察与变更生成拥有确认依据的计划，并取得既有脱敏预览内容。
  不向调用方暴露原生 write edits 或文件证据的组合协议。
- **复核与执行**：在协调层现有 guard / worker 下核对当前配置，再执行既有
  写入策略，返回逐项核验和结果。保留写前操作记录的既有时点；必要的准备、
  正式写入阶段保持可区分，避免移动失败与副作用的发生顺序。
- **显式运行操作**：在既有 runtime-action 生命周期内校验目标和指纹，
  再按宿主实施检测/授权并解释结果。协调层仍设置/清理取消状态及操作记录。

具体 Rust 类型名、文件拆分和私有方法是实现细节。优先在 `independent_mcp`
内形成统一入口与 Codex / Claude adapter；共享文档能力仍可内部复用。
不会把新宿主 module 接入 Skill Mutation session，或迁走 TaskManager 的写入所有权。

## 必须保留的事实与行为

### 观察与确认

- 浏览会发现 runtime；Codex 用 `config/read` 补齐原生 layers 和生效事实，
  其完整响应参与指纹。CLI/RPC 不可用时保留文件条目、显示 warning，并把
  effective 标为未知。坏响应与不可用响应保留现有差异及错误处理。
  `cli_available` 只取决于 discovery 是否成功，不随后续 RPC 失败改变。
- Claude 的 settings 文件内容/存在性参与完整指纹，当前只说明本地定义
  的层级推断；组织策略与批准状态不被宣称已完全核实。
- 普通浏览/预览不触发 MCP 连接检查或 OAuth，不启动 MCP server；不能把
  这一约束扩大为“完全不运行宿主进程”，Codex 原生观察本就使用 RPC。
- Codex 本地用户/项目传输冲突与原生祖先/profile 来源冲突是不同证据范围，
  两处保护都要保留，并保留优先级、文案与支持能力。
- 预览以 `config.prepare` 的文件 before/after 生成变更内容，同时用完整
  观察指纹确认页面事实；二者不能直接替换成一个更强或更弱的指纹。
  prepare 先检查继承冲突、再构造文件计划、最后比较页面 fingerprint；
  因而非法变更优先于旧 fingerprint 报错。运行操作则先抢锁、发现 CLI，
  再读配置和校验 fingerprint/名称，保留这一错误优先级。
- Cache 在 prepare 时剔除 age >= 10 分钟的记录，达到 16 条时整体清空。
  execute 先移除 token，再检查 age > 10 分钟，再取得 mutation guard。
  因而忙碌、过期或随后验证失败也会消费 token；不改成 Update 的注册成功后消费。
- 当前项目 Context/revision 与 user_file 路径在执行前复查。保持现有根目录
  和环境配置路径的解析、canonicalize 与失败顺序，不擅自扩大固定范围。

### 配置写入与核验

- Codex 用户层且全部变更能表达为无字段删除的 leaf edits，才尝试官方
  `config/batchWrite`；它使用对应用户层的 expectedVersion。
- CLI 发现失败可落回文件编辑；一旦进入官方路径，config/read、版本提取或
  batchWrite 失败直接报告，不能悄悄改用文件重试。
- Codex 项目、删除/无法表达的修改以及 Claude 配置保持现有文件写入路径。
  配置删除保留独立登录凭据；Logout 继续是显式操作。
- 写前、备份后和逐文件写前的漂移检查都保留；所有原始文件先备份，之后
  才逐个写入。保留部分成功、无自动回滚和未知结果的现有表达。
- **写后 Snapshot 是文件读取结果**，不会自动重新执行完整原生观察。
  成功表示配置内容按预期保存，不承诺宿主会话已加载、连接成功或批准完成。
  逐项核验、succeeded/unconfirmed 分类和操作记录失败的补充文案保持原样。

### 显式运行与所有权

- Check/Login/Logout 仍先取得现有 mutation guard，并由 blocking worker 持有
  到完成。请求 future 丢弃不能使实际仍在工作的 worker 提前释放写入许可。
- 配置写入保留不可取消规则。显式运行操作接受现有 cancel flag，当前
  Host/Context 不一致时保留拒绝取消行为。
- Codex Check 使用原生 MCP 状态；Claude 使用 `mcp get` 并核对原生返回的
  Scope。状态解释及未知状态规则留在各自 adapter。
- Codex Login/Logout 使用生效定义与原凭据设置创建私有临时 profile；
  stdio 拒绝 OAuth。profile、宿主进程与 worker 的现有寿命和清理规则保留。
- 指纹/目标校验在 writing 记录之前；运行过程中的错误按现有规则转成
  failed/cancelled 结果。不要把原本直接返回的早期错误改为完成结果。

## 测试与实施计划

1. 跑现有 Independent MCP 基线，补齐协调层目前缺失的行为锁。
2. 在原生外部能力处设置窄内部 seam：runtime discovery、RPC、MCP 状态和
   进程执行有 production adapter 与可控 test adapter。需要验证配置根变化、
   TTL 时分别提供可控根解析和时间，避免改进程全局环境或 sleep。
3. 使用真实临时文件、Configuration、备份和写后读取，从生产使用的同一
   interface 驱动观察→预览→复核→执行，以及显式运行操作。fake adapter
   只替代宿主输入输出，不能复制宿主规则或直接构造最终 Snapshot。
4. 覆盖两宿主的层级、原生独有来源、CLI 缺失、坏响应、旧指纹、写入路径
   选择、备份/部分失败、凭据保留、配置写后与生效事实区别、runtime action
   命令/响应、请求丢弃及取消。保留文件失败注入和真实 CLI opt-in 测试。
5. 迁移 `service.rs` 的宿主解释和计划/核验组合到宿主 module，保留通用
   生命周期。覆盖建立后替换重复的手工 reconcile/计划组合测试。
6. 运行完整默认 Rust suite、Clippy、适用格式检查和 diff 检查；既有无关
   warning/格式差异分别记录。无 IPC/UI 变更时不扩大到前端重构。

验收标准：协调层不再读取宿主原始 JSON、解释 Codex/Claude 的配置格式、
传输冲突、写入 edits 或运行状态；同一 interface 提供读取到执行的 leverage。
删除该宿主 module 会让这些规则散回调用方，证明 depth；规则和对应验证的
locality 增强。两种真实宿主 adapter 与可控 transport adapter 支撑真实 seam。

## 确认与验证状态

Q1–Q2 已确认。2026-12-03，用户确认完整职责、既有行为与测试方案，开始实施。

实施前针对性基线：

- `cargo test --locked --test independent_mcp --quiet`：7 passed。
- `cargo test --locked --lib independent_mcp:: --quiet`：3 passed。
- 上一候选提交前全量基线：932 passed、32 ignored，见
  `../update-source-preparation/spec.md`。本轮尚未重复全量测试。

## 实施结果（2026-12-03）

- `src-tauri/src/independent_mcp/hosts/mod.rs` 提供同一 interface：`Target::read`、
  `prepare`、`revalidate` 和 `prepare_action`。`ConfirmedPlan` 私有持有文件计划、
  完整观察指纹、配置路径和已解析 Context；调用方只取得脱敏预览。
- `ReadyWrite::execute` 和 `ReadyAction::run` 分开复核与副作用，让协调层
  保留写前 operation record 的时点，同时不接触宿主原始响应。
- `hosts/codex.rs` 集中原生 layers、生效定义、继承传输限制、官方 leaf edits
  与版本选择、MCP 状态解析和临时授权 profile。`hosts/claude.rs` 集中批准
  设置指纹、原生 Scope 核对、状态解释和登录/退出命令。
- `hosts/external.rs` 的内部 seam 控制配置根解析、CLI 发现、RPC、状态查询
  和 CLI 命令。production adapter 继续调用既有 `Runtime`，测试 adapter
  只提供外部输入输出；不复制宿主策略或构造最终 Snapshot。
- `service.rs` 继续管理 Scope、token/TTL/cache、写入许可、blocking worker、
  operation record 和取消；不再包含 Codex/Claude 分支、原生 JSON 解释或
  配置变更核验。文件由 858 行减为 349 行。
- IPC 类型移至 `model.rs`，字段、序列化与命令入口保持一致；`config_root`
  的公开导出保持兼容。Configuration 移除原生 reconcile，其他文件编辑代码
  与基线一致。无 Cargo 依赖或前端变更。

## 测试与验收结果

新增 29 项测试，通过 production 使用的宿主 interface 和 Service 流程验证。
原来手工拼接 `Configuration::read` / `reconcile_native` 的 1 项测试被完整
“项目启停→文件写回→原生继承观察”测试替换；其余文件测试、3 项底层失败注入
测试与 opt-in 真实 CLI 测试保留。

测试分别位于 `src-tauri/src/independent_mcp/tests/`：

- `configuration.rs`：两宿主来源和层级、CLI/RPC 不可用与坏响应、错误顺序、
  预览脱敏、文件/原生/settings 指纹、官方与文件写入选择、版本选择、备份、
  官方失败无重试、写入成功但返回错误、持久化与生效观察区别、凭据保留。
- `runtime.rs`：早期错误与运行失败的区别、Codex 状态、Claude 三层 Scope
  与状态、登录/退出、生效授权 profile 的内容/私有权限/成功和失败时清理、
  stdio/未加载配置拒绝授权、完成记录失败。
- `lifecycle.rs`：10 分钟的两种边界、16 条缓存清空、忙碌时消费 token、
  项目重新定位往返与配置根漂移、记录失败时阻止副作用、请求 future 丢弃后
  worker 仍持有 guard、显式取消与配置写入不可取消、历史中断显示。

验证命令与结果：

- `cargo test --locked --lib independent_mcp:: --quiet`：32 passed。
  最后两处 Clippy 条件整理后再次通过。
- `cargo test --locked --quiet -- --test-threads=4`：**960 passed、32 ignored**；
  library 919 passed、23 ignored，integration 41 passed、9 ignored。
  相比本轮基线净增 28 项通过测试。真实 CLI / 网络测试按既有规则保持 opt-in。
- 首次默认并发全量运行中，未修改的
  `native_plugins::transport::tests::login_probe_timeout_stops_the_shell_and_background_writer`
  因 1 秒窗口内未出现 shell 启动标记失败；单独复测通过，随后 4 并发全量
  运行也通过。未修改该时间敏感测试或 transport。
- `cargo clippy --locked --all-targets --message-format=json`：通过；新宿主
  module、协调层和新增测试无 warning。保留 34 项既有诊断（按主位置去重），
  包含 Configuration 未改动代码中的 5 项；本轮迁移范围内的 2 项已整理。
- `rustfmt --edition 2024 --check src-tauri/src/independent_mcp/mod.rs
  src-tauri/tests/independent_mcp.rs`：通过，覆盖本轮全部 Rust 文件。
  全仓 `cargo fmt --all -- --check` 仍报告 6 个未修改文件的既有差异，逐文件
  与 HEAD 内容比较一致：`agents/view.rs`、`lib.rs`、`native_plugins/hosts/tests.rs`、
  `native_plugins/mod.rs`、`tasks/manager.rs`、`tasks/manager/scoped_mutation.rs`。
- `git diff --check`：通过。另核对 IPC 类型除空白外与基线一致，旧的用户可见
  文案均保留，Configuration 除移出原生 reconcile 外无其他变更。

本轮已实施并验证；用户已确认提交。
