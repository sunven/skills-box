# Codex 独立 MCP 配置能力核查

核查日期为 2026-12-03，本机 `codex --version` 返回 **codex-cli 0.173.0**。本轮仅执行本机 version/help，读取官方文档、官方源码和仓库既有调查记录。0.173.0 的实际读写与连接行为尚未运行验证。官方源码取自当日 `main`，属于浮动源码证据，未与该本机二进制逐项对齐。

已通过 `web.run` 检索和打开官方页面，该工具未返回可引用正文，随后通过只读 HTTP 获取下列官方页面和 OpenAI 仓库源码。所有外部来源均归属 OpenAI。

**配置层与读取**

独立 MCP 使用 `[mcp_servers.<name>]`。用户配置默认位于 `~/.codex/config.toml`，实际配置根可由 `CODEX_HOME` 改变。项目配置位于 `.codex/config.toml`，只有可信项目层参与加载。当前文档的普通配置优先级从高到低为 CLI 参数、项目根至 cwd 的项目配置（越近越优先）、所选 profile、用户配置、云端管理默认值、系统配置、内置默认值。管理要求还可限制哪些 MCP 能够启用。[S1][S2][S3]

`config/read` 的 `cwd` 指定读取哪个项目上下文，`includeLayers=true` 返回分层数据。响应含有效 `config`、字段 `origins`、各层内容与版本。展示继承和覆盖可基于这些原生结果。配置存在、参与加载、最终启用和连接成功需要分别判断。[S4][S5]

| 能力 | 官方证据与本机边界 |
| --- | --- |
| 配置读取 | 本机 `mcp list --json`、`mcp get NAME --json` 均存在。层级和字段归属使用 `config/read` 更完整。[L1][S5] |
| 添加 | 本机支持 `mcp add NAME -- COMMAND…`、重复 `--env`，以及 `--url`、`--bearer-token-env-var`。当前源码明确写用户配置并输出 global。没有项目 scope 参数。[L1][S6] |
| 编辑 | 本机没有 edit/update 子命令。官方 `config/value/write` 可以写用户配置键，`config/batchWrite` 可原子修改多个键，因此官方接口存在用户级编辑路径。具体 MCP 字段组合、切换 transport 和保留未知字段仍需验证。add 的参数覆盖面不足以证明无损编辑。[L1][S4][S5] |
| 移除 | 本机 `mcp remove NAME` 存在。当前源码只删除用户配置中的同名条目。删除当前层记录后的有效状态还取决于其他层。[L1][S6] |
| 启停 | 原生 `mcp_servers.<name>.enabled` 支持保留配置的禁用。用户级可经配置写 RPC 设置。CLI 的顶层 `--enable/--disable` 开关作用于 feature，不能用作 MCP 开关。[L1][S3] |
| 项目写入 | 当前公开文档仅承诺写用户配置。源码仍在 `filePath` 不等于允许的用户路径时返回 `configLayerReadonly`。提供 filePath 不表示开放项目写权限。[S4][S7] |
| 粘贴 JSON | 本机没有 add-json、stdin 导入或任意 JSON 配置导入命令。app-server 有外部 Agent 配置迁移接口，但它接收已检测的迁移项。粘贴添加需要 Skills Box 解析、校验并映射到原生配置字段。[L1][S4] |
| 批量 | CLI add/remove 每次接受一个名称。`config/batchWrite` 支持同一用户配置文件的原子编辑集合，不能据此推导跨项目或跨 Agent 的原子批量能力。[L1][S4][S5] |
| 生效刷新 | `config/mcpServer/reload` 重读 MCP 配置并向已加载线程排队刷新。写盘成功与现存连接完成更新属于不同阶段。[S4] |

`config/value/write` / `batchWrite` 参数含 `keyPath`、JSON `value`、`mergeStrategy`、`filePath`、`expectedVersion`，响应区分 `ok` 与 `okOverridden`。使用正确用户层版本有冲突检查支持。源码只开放用户文件，故当前官方项目读能力已经明确，项目写能力仍存在具体缺口。[S5][S7]

仓库在 **2026-11-20、Codex 0.170.0** 的隔离实验中，已用可信项目和正确版本验证 value/write、batchWrite 拒绝项目路径，并返回 “Only writes to the user config are allowed”。该实验支持历史行为，不能充当 0.173.0 的本机复验。[H1]

**传输、授权与检测**

Codex 原生支持 stdio 和 Streamable HTTP。stdio 可配置 command、args、env、env_vars、cwd；HTTP 可配置 URL、bearer 环境变量、静态或环境变量 headers，以及 OAuth。当前本机 login 支持 `--scopes`、`--no-browser` 和 OAuth 注册策略，logout 支持清除对应授权。本机 add 也有 OAuth client 参数。[L1][S1][S3]

列表刷新存在具体副作用差异。当前 `mcp list` 源码会计算认证状态，代码明确说明会通过本机 HTTP 进行授权发现，故不能承诺完全离线。其输出的 enabled/auth_status 也不能证明 MCP 已连接。HTTP add 源码会发现 OAuth 并可能立即启动授权流程，添加配置与手动授权的产品安排需要兼顾此原生行为。[S6]

官方逐服务器接口是 `mcpServerStatus/list`，可传 `serverName`，支持分页与 `detail`，提供工具、资源、认证信息和 serverCapabilities。带 `threadId` 可复用该线程连接。当前源码会调用状态发现，且明确注明发现可能完成线程连接启动，因此应按可能联网或启动服务器的检测操作处理。本轮没有实测各传输的启动副作用。省略 threadId 的源码路径读取 global config，项目检测需要补证项目上下文的建立方式。[S4][S8]

本机 CLI 未提供独立 test/status 子命令。app-server 另有 `mcpServer/oauth/login` 和授权完成通知。原生 Plugin 提供的 MCP 在官方文档中归属于 Plugin manifest，独立配置表与 Plugin 的控制表不同；状态源码提供 `pluginId`，可为组件关联提供证据，但无需为读取关联而自动执行状态发现。[L1][S1][S4][S8]

**直接编辑的代价与访谈待决定项**

官方文档明确允许编辑用户或项目 TOML。若 Skills Box 补齐项目写入，需要维护保留注释和未知字段的 TOML 修改、字段类型和名字转义、配置层目标与覆盖关系、并发冲突及原子替换、写后原生重读，以及敏感 env/header 值的处理。跨传输编辑还需要清理不再适用的字段。以上是技术代价分析。[S1][S3][S5]

ADR-0038 的官方接口边界属于 Plugin。它没有替本次 Independent MCP configuration 设计决定是否允许直接修改原生配置。访谈仍需确认或承接当前回答的事项包括项目写入采用何种路径、清除覆盖与删除当前层的区别、粘贴输入接受哪些语法，以及检测/授权何时由用户触发。0.173.0 的隔离 fixture 应验证这些已选行为，尤其是全局编辑保留字段、项目写入和检测副作用。

**来源**

- [S1] [OpenAI MCP 文档](https://developers.openai.com/codex/mcp/)，核查 2026-12-03。
- [S2] [OpenAI 配置基础](https://developers.openai.com/codex/config-basic/)，核查 2026-12-03。
- [S3] [OpenAI 配置字段参考](https://developers.openai.com/codex/config-reference/)，核查 2026-12-03。
- [S4] [OpenAI app-server 文档](https://developers.openai.com/codex/app-server/)，核查 2026-12-03。
- [S5] [OpenAI config 协议源码](https://github.com/openai/codex/blob/main/codex-rs/app-server-protocol/src/protocol/v2/config.rs)，重点为 ConfigReadParams、ConfigReadResponse、ConfigValueWriteParams、ConfigBatchWriteParams，核查 2026-12-03。
- [S6] [OpenAI MCP CLI 源码](https://github.com/openai/codex/blob/main/codex-rs/cli/src/mcp_cmd.rs)，重点为 run_add、run_remove、run_list，核查 2026-12-03。
- [S7] [OpenAI 配置写服务源码](https://github.com/openai/codex/blob/main/codex-rs/app-server/src/config_manager_service.rs)，用户路径检查与 expectedVersion 检查，核查 2026-12-03。
- [S8] [OpenAI MCP app-server 处理源码](https://github.com/openai/codex/blob/main/codex-rs/app-server/src/request_processors/mcp_processor.rs)，重点为 list_mcp_server_status_response，核查 2026-12-03。
- [L1] 本机 `codex --version`、`codex mcp --help`、`codex mcp {list,get,add,remove,login,logout} --help`、`codex app-server --help`，核查 2026-12-03，版本 0.173.0。
- [H1] [仓库 0.170.0 项目写入隔离记录](../../native-plugin-project-scope/research/02-codex-project-write-probe.md)，实验日期 2026-11-20，本次仅阅读。

后续实现已完成本机原生隔离测试，范围与未验证场景见 [实现与验收记录](../implementation.md)。以上内容保留最初调查时的证据边界。
