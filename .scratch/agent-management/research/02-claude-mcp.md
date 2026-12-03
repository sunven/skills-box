# Claude Code 独立 MCP 配置能力核查

核查日期为 2026-12-03。本机 `claude --version` 返回 `2.1.334 (Claude Code)`。实机证据仅来自 version、主命令帮助及 MCP 子命令帮助，未读取真实配置、执行连接检测或修改配置。以下运行语义以官方公开文档为依据，尚未做隔离配置写入实验。

已读 AGENTS.md、Domain Docs、GLOSSARY.md 和 ADR-0038。ADR-0038 约束 Plugin 操作，本报告不将其官方接口边界扩展成 Independent MCP configuration 的既定要求。

| 产品上下文 | Claude 原生层 | 默认文件与 CLI 写入选择 |
| --- | --- | --- |
| 全局 | `user` | `~/.claude.json`，`--scope user` |
| Project 共享 | `project` | Project root 的 `.mcp.json`，`--scope project` |
| Project 个人 | `local` | `~/.claude.json` 中按项目路径保存，`--scope local` |

普通独立配置同名时采用 `local > project > user`，最高层的整条定义生效。新增默认 `local`。MCP 的 `local` 配置位置与一般设置的 `.claude/settings.local.json` 有区别。`CLAUDE_CONFIG_DIR` 可以改变配置主目录及 `.claude.json` 位置。企业管理配置和拒绝策略还会约束最终加载结果。[MCP 配置层与优先级](https://code.claude.com/docs/en/mcp#understanding-mcp-server-scopes) · [配置目录](https://code.claude.com/docs/en/claude-directory) · [管理配置](https://code.claude.com/docs/en/managed-mcp)

| 能力 | 本机 CLI / 官方说明 | 对适配器的含义 |
| --- | --- | --- |
| 读取 | `mcp list`、`mcp get <name>`；帮助无 JSON 输出或仅配置读取选项 | 纯配置列表需要读原生文件，并保留来源层 |
| 连接检测 | 两命令帮助明确会健康检查已批准、未禁用的服务 | stdio 检测可能启动进程，远端检测会连接网络；本次未实际运行 |
| 表单添加 | `mcp add`，三种 scope | stdio 支持 command、args、env；HTTP/SSE 支持 URL、header |
| 粘贴添加 | `mcp add-json <name> <json>`，JSON 可用 `-` 从 stdin 传入 | 单次接受一条 server 对象，name 单独传入 |
| 编辑 | 帮助无 edit/update 子命令 | 官方 OAuth 修改示例使用先 remove 再 add；两次写入存在中间缺失状态 |
| 删除 | `mcp remove <name> --scope <scope>` | 应指定来源层；帮助说明未指定 scope 会查找拥有该名字的层 |
| 启停 | 无 enable/disable 子命令，官方 `/mcp` 面板有 toggle | 下文的项目禁用字段有公开文档支持 |
| OAuth | `mcp login <name>`、`logout <name>`；login 有 `--no-browser` | 独立用户动作，可能需要浏览器或交互式重定向 URL 输入 |
| 批量导入 | `add-from-claude-desktop --scope …`，仅 Mac/WSL | 官方流程交互选择多条；普通 add-json 仍逐条添加，无已核实的通用批量事务接口 |

本机帮助证据来自 `claude --help`、`claude mcp --help`，以及 add、add-json、remove、list、get、login、logout、add-from-claude-desktop、reset-project-choices 的 `--help`。连接状态、删除 OAuth 数据和导入交互行为参见官方说明。[管理与状态](https://code.claude.com/docs/en/mcp#managing-your-servers) · [OAuth CLI](https://code.claude.com/docs/en/mcp#authenticate-from-the-command-line) · [Desktop 导入](https://code.claude.com/docs/en/mcp#import-mcp-servers-from-claude-desktop)

`add-json` 的输入形状如下。粘贴完整 `{ "mcpServers": { "name": { … } } }` 时，要取出每条名字及其值再调用。含 URL 的条目需要 `type`。本机 add 帮助列出 stdio、http、sse，add-json 帮助还列出 WebSocket，官方 JSON 用 `type: "ws"`。SSE 仍可配置，官方已标为弃用。凭证可以放 headers 或 env，OAuth 的 client secret 则由 `--client-secret` 提示或 `MCP_CLIENT_SECRET` 传入。[JSON 配置与传输](https://code.claude.com/docs/en/mcp#add-mcp-servers-from-json-configuration)

```json
{"type":"stdio","command":"example-server","args":["--read-only"],"env":{"EXAMPLE_MODE":"demo"}}
```

```json
{"type":"http","url":"https://example.invalid/mcp","headers":{},"oauth":{"clientId":"example-client","callbackPort":8080}}
```

项目启停有文档依据。`/mcp` 将普通用户配置的禁用选择写入 `~/.claude.json` 对应项目的 `disabledMcpServers` 名字列表。因此，直接维护该列表能够表达宿主的项目级禁用选择，包括在某 Project 中禁用全局继承的配置。开关按项目和服务名作用，未形成每一条来源层配置独立的开关。`enabledMcpServers` 用于默认关闭的内置服务，普通 MCP 的恢复操作应移除 disabled 列表项。文档明确这些字段与 `.mcp.json` 审批字段 `enabledMcpjsonServers`、`disabledMcpjsonServers` 有各自含义。文件写入能否立即影响既有会话，本次证据不足，不能承诺即时断连。[项目启停](https://code.claude.com/docs/en/mcp#disable-a-server-without-removing-it) · [审批设置](https://code.claude.com/docs/en/settings-reference#disabledmcpjsonservers)

全局 user settings 可设置 `deniedMcpServers`，其匹配条件为服务名、精确命令数组或 URL 模式，各层拒绝项合并，并覆盖来自多个来源的匹配服务。它会影响其他配置层或 Plugin 中匹配的服务，因此用于全局开关会引入跨来源阻止语义。当前证据未发现与某条全局独立配置一一对应的原生启停字段或 CLI。[拒绝策略](https://code.claude.com/docs/en/settings-reference#deniedmcpservers)

直接编辑的代价由本报告作工程推断。适配器要自行保持原始未知字段、环境变量表达式、配置层与同名遮盖关系，并处理 Claude 同时更新 `.claude.json` 的写入冲突及失败恢复。删除远端配置的 CLI 还会清理本地 OAuth token 和 client registration，直接删除 JSON 键需要单独决定是否承担相同行为。`logout` 的远端撤销语义也应留给宿主接口。项目禁用字段已公开，但本次仅确认文档契约，实际写入和并发兼容性仍需以后在隔离目录验证。[删除行为](https://code.claude.com/docs/en/mcp#managing-your-servers)

公开文档与本机的差异主要是暴露范围。文档提供 `/mcp` 交互启停，本机 CLI 没有对等子命令。文档中的 `claude mcp add --web` 没有出现在本机 add 帮助，官方说明该能力受功能开关控制，因此不能仅按版本推断可用。本文其余添加、scope、登录和状态行为与本机帮助一致。[功能开关](https://code.claude.com/docs/en/env-vars#features-that-need-feature-flag-fetching)

待决定的产品行为包括以下几项，本文仅提供事实。

- 编辑是否允许直接原生文件写入，或采用 remove/add，以及如何呈现 OAuth 数据可能被清理。
- Project 开关按宿主的项目服务名禁用语义呈现；同名不同层配置如何显示来源和有效条目。
- 全局是否提供跨来源拒绝策略操作，或将该类配置的全局启停标为宿主未提供独立开关。
- 多条粘贴导入如何报告部分成功、重名冲突和失败恢复。CLI 的 `--mcp-config` 可加载多个会话配置，它不承担持久批量安装。

主代理已就原生配置读写、Project 默认共享层、手动连接检测和登录授权发出访谈问题。本报告不替代用户的回答。

后续实现已完成本机原生隔离测试，范围与未验证场景见 [实现与验收记录](../implementation.md)。以上内容保留最初调查时的证据边界。
