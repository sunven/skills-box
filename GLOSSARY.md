# Skills Box

A macOS-first desktop tool for managing Skills, independent MCP configurations and native Plugins in global and project contexts across coding agents.

## Language

_Each term records its UI labels as they appear in the app: `en` is the English label, `zh` the Chinese one. Variants found in code are listed in parentheses; they are recorded, not resolved._

**Global skill**:
A skill installed at user scope, available across projects and mounted into one or more agents.
_UI_: en "Global skill" · zh「全局 Skill」（另有「安装 Skill到全局」；后端作「全局技能已不存在。」）
_Avoid_: user skill, system skill

**Project**:
A directory registered in the app that provides a shared project context for **Skill**, **Independent MCP configuration** and native **Plugin** management.
_UI_: en "Project" · zh「项目」（另有「添加项目」）
_Avoid_: workspace, folder

**Project root**:
The directory that anchors one **Project**'s **Skills**, **Agent attachments**, **Independent MCP configurations** and native **Plugin** configuration. Relocating a Project preserves its identity while changing its root.
_UI_: en "Project root" · zh「项目路径」（中文 UI 使用的是本条目 _Avoid_ 中的同义词；另有「项目根目录不存在…」）
_Avoid_: project path, folder

**Relocate**:
Point an existing project at a new root while keeping its identity, used when the old root is unavailable.
_UI_: en "Relocate" · zh「重新定位」（另有「重新定位项目」）
_Avoid_: move, rename

**Forget**:
Remove a **Project** from the registry while retaining its files, **Agent attachments**, **Independent MCP configurations** and native **Plugin** configuration.
_UI_: en "Forget" · zh「遗忘项目」（另有「已遗忘项目」）
_Avoid_: remove project, delete project

**Canonical store**:
The directory that holds one scope's actual skill folders, shared by all agents in that scope.
_UI_: en "Canonical store" · zh「canonical」（另有「共享 canonical」「项目 canonical」「共享目录」）
_Avoid_: cache, source directory

**Skill**:
A folder identified by its `SKILL.md` and name, containing reusable instructions for coding agents.
_UI_: en "Skill" · zh「技能」（「skill」与「技能」混用，大小写不统一）
_Avoid_: package, plugin

**Plugin**:
A native extension recognized by an Agent and managed as one unit, which may contain Skills and other capabilities.
_UI_: en "Plugin" · zh「插件」（后端另有「原生插件操作」）
_Avoid_: skill, expert pack

**Plugin configuration layer**:
The native configuration context that owns a Plugin setting or Plugin marketplace declaration, such as the user's defaults, shared Project configuration or personal configuration within a Project.
_UI_: en "Plugin configuration layer" · zh「配置层」（另有「插件配置层」；取值为「全局」「项目共享」「仅自己在此项目」）
_Avoid_: installation location, cache scope

**Inherited plugin**:
A Plugin made available to a Project through a broader configuration context, subject to the Agent's configuration and loading rules.
_UI_: en "Inherited plugin" · zh「继承」（另有「继承的安装」「继承／未设置」）
_Avoid_: project installation, copied plugin

**Plugin marketplace**:
A source registered with an Agent that catalogs Plugins available to that Agent.
_UI_: en "Plugin marketplace" · zh「插件市场」（另有「已配置市场」「添加市场」）
_Avoid_: skill marketplace, marketplace source

**Plugin marketplace declaration**:
A Plugin configuration layer's reference to a Plugin marketplace, distinct from the marketplace content and Plugin installations that the Agent may share across Projects.
_UI_: en "Plugin marketplace declaration" · zh「市场声明」
_Avoid_: marketplace cache, installed marketplace

**Plugin marketplace sync**:
Refresh a Plugin marketplace and apply any related Plugin content changes defined by its Agent, including changes to disabled Plugins.
_UI_: en "Plugin marketplace sync" · zh「同步市场」
_Avoid_: update check, reread, skill update

**Plugin reinstall**:
A native operation that installs an already installed Plugin again; it does not by itself mean upgrading to a newer release.
_UI_: en "Plugin reinstall" · zh「重新安装」
_Avoid_: plugin update, restore skill

**Expert pack**:
A published collection of member skills and a workflow skill that coordinates them for a task.
_UI_: en "Expert pack" · zh「专家包」
_Avoid_: plugin, skill bundle

**Pack workflow**:
The Skill that serves as an Expert pack's entry point and describes how its Pack members work together.
_UI_: en "Pack workflow" · zh「工作流」（另有「专家包工作流」「官方工作流」「工作流入口」）
_Avoid_: master skill, workflow engine

**Pack member**:
A Skill included in an Expert pack for use by its Pack workflow.
_UI_: en "Pack member" · zh「成员」（另有「全部成员」）
_Avoid_: sub-agent, bundled plugin

**Pack snapshot**:
The published and installed workflow content, member identities and member versions confirmed for one Expert pack installation. It remains the reference for that installation when the published pack or local members later change.
_UI_: en "Pack snapshot" · zh「本地安装快照」（另有「快照版本」）
_Avoid_: pack release, package version

**Forget expert pack**:
Remove an Expert pack's grouping and associations in one Scope while retaining its Skills, Agent attachments and independent source records.
_UI_: en "Forget expert pack" · zh「忘记专家包」（另有「确认忘记」）
_Avoid_: uninstall pack, delete pack

**Skill content**:
The files and directories inside a skill folder other than its `SKILL.md` entry point, such as references, scripts, and assets.
_UI_: en "Skill content" · zh「内容」（无独立标签，仅作为 Content browser 的页签名）
_Avoid_: resources, bundled files

**Content browser**:
The read-only tree-and-preview view of one skill's content.
_UI_: en "Content browser" · zh「查看内容」（另有「内容」「文件树」）
_Avoid_: file explorer, file manager

**File preview**:
The read-only rendering of one skill content file: rendered Markdown, raw text, an image, or metadata only.
_UI_: en "File preview" · zh「文件预览」
_Avoid_: viewer, editor

**Managed skill**:
A skill with a lock entry, whether its files live in the canonical store or only in agent copies.
_UI_: en "Managed skill" · zh「受管」（后端另有「受管技能」与「已安装」——后者与 Install 的「已安装」撞车）
_Avoid_: installed skill, tracked skill

**Unmanaged skill**:
A skill found on disk without a lock entry.
_UI_: en "Unmanaged skill" · zh「未受管」
_Avoid_: foreign skill, external skill

**Copy-only skill**:
A managed skill with no canonical folder; its files exist only as agent copies.
_UI_: en "Copy-only skill" · zh「仅副本」
_Avoid_: legacy skill, detached skill

**Stale lock entry**:
A lock entry with no corresponding skill folder anywhere within its Scope.
_UI_: en "Stale lock entry" · zh「失效安装记录」（另有「失效 lock 条目」「stale lock」；后端作「失效记录清单」与「陈旧记录」）
_Avoid_: ghost, orphan

**Clean stale records**:
Remove Stale lock entries and their Baseline fingerprints while retaining Skill files, Agent attachments and Discovery history.
_UI_: en "Clean stale records" · zh「清理记录」
_Avoid_: uninstall, repair

**Missing-source skill**:
A Managed skill whose Source still exists but no longer contains the recorded skill path; its installed files remain usable but it can no longer be updated.
_UI_: en "Missing-source skill" · zh「源路径缺失」
_Avoid_: dead skill, broken skill

**Clean missing-source skills**:
Remove every Missing-source skill in the current Scope in one action. It uses Uninstall semantics — skill folders, Agent attachments and Lock entries are removed — rather than Clean stale records, which keeps skill files.
_UI_: en "Clean missing-source skills" · zh「清理源路径缺失」
_Avoid_: clean records, detach source, repair

**Restore skill**:
Reinstall a missing Skill from the Source recorded in its Lock entry.
_UI_: en "Restore skill" · zh「恢复 skill」（后端 tasks/batch.rs:42 作「恢复技能」）
_Avoid_: repair, backup restore

**Source**:
The upstream origin a skill is installed from, either a Git source or a published Skill or Expert pack offered by a Marketplace source.
_UI_: en "Source" · zh「来源」
_Avoid_: repo, registry

**Git source**:
A public Git repository that provides skills for installation and upstream discovery.
_UI_: en "Git source" · zh「Git 仓库」（另有「公开 GitHub」「仓库来源」；后端作「Git 来源」）
_Avoid_: marketplace source

**Skill marketplace**:
The app's entry for obtaining skills from Marketplace sources.
_UI_: en "Skill marketplace" · zh「技能市场」
_Avoid_: skill store, source discovery

**Marketplace detail**:
The description, available content and any release information for one Skill or Expert pack listed by a Marketplace source, distinct from management of its local installation.
_UI_: en "Marketplace detail" · zh「市场详情内容」（仅作为 aria-label 出现；后端只说「详情」）
_Avoid_: installed skill detail, installation record

**Marketplace snapshot**:
Skill content captured by a Marketplace source for browsing. It may differ from the current installation Source's content and does not by itself identify a published release.
_UI_: en "Marketplace snapshot" · zh「市场内容快照」（另有「内容快照」）
_Avoid_: Marketplace version, Pack snapshot

**Marketplace source**:
A service that catalogs Skills or Expert packs for installation through the Skill marketplace, such as SkillHub, skills.sh or ClawHub. It may distribute published releases itself or direct users to a Git source; the catalog service and the installation Source need not be the same.
_UI_: en "Marketplace source" · zh「技能市场来源」（实例标签为「SkillHub」「skills.sh」「ClawHub」；兜底作「市场」）
_Avoid_: marketplace instance, Git source

**Marketplace coordinate**:
The identity of a skill entry within a Marketplace source, including the source's publisher or upstream namespace and skill identifier. It is distinct from the skill's local name, installation Source and any one published version.
_UI_: en "Marketplace coordinate"（无标签，界面按 `@ns/slug` 原样渲染）
_Avoid_: installation name, display name

**Marketplace version**:
The version or resolved reference a Marketplace source assigns to a release of a published skill, such as a version label or a commit. It can differ from version information declared inside the skill's content.
_UI_: en "Marketplace version" · zh「平台版本」
_Avoid_: content hash, Git ref

**Discovery source**:
A Git source associated with at least one existing installation record in Global scope or a registered Project, whose default branch is followed for Source discovery.
_UI_: en "Discovery source" · zh「发现来源筛选」（另有「活跃来源」「所有来源」）
_Avoid_: subscription, watched repository

**Source catalog**:
The latest successfully observed set of skills available from a Discovery source, shared across Global and Project scopes.
_UI_: en "Source catalog"（后端作「来源目录」）
_Avoid_: inventory, lock file

**Discovery history**:
The Source catalog and recorded read and ignore decisions retained for a Discovery source, including while that source is inactive.
_UI_: en "Discovery history" · zh「发现记录」
_Avoid_: cache, installation history

**Discovered skill**:
A skill observed in a Source catalog, identified by its source and case-insensitive name. A change to its source path alone does not change its identity.
_UI_: en "Discovered skill" · zh「发现的 skills」（另有「发现项详情」）
_Avoid_: managed skill, update candidate

**Source archive**:
The files of a Git source at one commit, used by an update check to compare skill content with the recorded version fingerprint.
_UI_: en "Source archive" · zh「源码归档」
_Avoid_: backup snapshot, installed skill copy

**Install**:
Add a skill from a source to the canonical store and attach it to the selected agents.
_UI_: en "Install" · zh「安装」（另有「安装 skill」）
_Avoid_: add, sync

**Skill publication**:
The local part of an Install or Update that places prepared Skill content in a Scope's Canonical store, records its Source and Baseline fingerprint, and establishes the required Agent attachments.
_UI_: en "Skill publication"（后端作「正在校验与发布技能…」）
_Avoid_: download, marketplace release

**Install preview**:
The read-only list of skills discovered in a source before installation.
_UI_: en "Install preview" · zh「预览安装」（另有「预览仓库」「选择 skill」；后端作「仓库预览」）
_Avoid_: scan, listing

**Source discovery**:
The read-only inspection of Discovery sources to find skills available from upstream, including those not installed locally.
_UI_: en "Source discovery" · zh「发现」（后端作「发现检查」「发现扫描」「发现记录」）
_Avoid_: update check, automatic install

**New skill**:
A Discovered skill first encountered after its source's initial successful discovery. Existing uninstalled skills encountered during that initial discovery are available discoveries.
_UI_: en "New skill" · zh「新增」（另有「查看全部新增」）
_Avoid_: update candidate, uninstalled skill

**Unread discovery**:
A New skill whose discovery reminder remains unacknowledged, independently of where it is installed.
_UI_: en "Unread discovery" · zh「未读新增」
_Avoid_: uninstalled skill, update candidate

**Ignored discovery**:
A Discovered skill the user has excluded from ordinary discovery listings and reminders across all Scopes. Restoring it makes it visible as acknowledged.
_UI_: en "Ignored discovery" · zh「已忽略」（另有「忽略」）
_Avoid_: uninstalled skill, deleted skill

**Install target**:
The selected agents plus the canonical store that an install writes to.
_UI_: en "Install target" · zh「目标作用域」（另有「切换目标作用域」；向导步骤作「选择 agent」）
_Avoid_: destination, target agents

**Agent**:
A coding tool, such as Claude Code or Codex, whose **Skills**, **Independent MCP configurations** and native **Plugins** can be managed in a **Scope** according to its capabilities.
_UI_: en "Agent" · zh「Agent」（中文界面保留英文；大小写不统一）
_Avoid_: client, target

**Independent MCP configuration**:
A connection to an MCP server configured for an **Agent** in a **Scope**, independently of a **Plugin**.
_UI_: en "Independent MCP configuration" · zh「独立 MCP」（另有「添加 MCP」「独立 MCP 配置」）
_Avoid_: plugin component, skill attachment

**MCP configuration layer**:
The native configuration context that owns an **Independent MCP configuration** or its enablement setting, such as user defaults, shared **Project** configuration or personal configuration within a Project.
_UI_: en "MCP configuration layer" · zh「配置层」（另有「新增 MCP 配置层」）
_Avoid_: installation location, connection status

**Agent view**:
The management view of one **Agent** in the selected **Scope**, bringing together its **Skills**, **Independent MCP configurations** and native **Plugins**, including the components provided by those Plugins.
_UI_: en "Agents" · zh「Agents」（界面入口标签是「Agents」，与规范术语 Agent view 不同）
_Avoid_: agent instance, agent profile

**Extra agent**:
An agent defined outside the vendored CLI catalog, either shipped with the app or added by the user; skills-box attaches its skills natively instead of through the CLI. It appears in the UI only when its detection path exists, and participates in project scope only when a project skills directory is configured.
_UI_: en "Extra agent" · zh「额外 Agent」（另有「添加额外 Agent」）
_Avoid_: custom agent, third-party agent

**Universal agent**:
An Agent that reads a Scope's Canonical store directly instead of receiving Agent attachments, so it has no per-skill attach or detach action. The UI presents its skills as shared.
_UI_: en "Universal agent" · zh「共享 canonical」（另有「Universal（共享 canonical）」「共享」「共享 Agent」；后端留英文 universal / native）
_Avoid_: native agent, shared agent, universal skill

**Agent attachment**:
The representation of a skill inside an agent's skills directory for one scope, either a symbolic link or a copy.
_UI_: en "Agent attachment" · zh「挂载」（另有「Agent 挂载」「管理 Agent 挂载」）
_Avoid_: installation, mount

**Attachable agent**:
An Agent in a Scope's attach targets that can receive a new Agent attachment, excluding Universal agents.
_UI_: en "Attachable agent" · zh「可挂载的 Agent」（大小写不统一）
_Avoid_: mount target, column agent

**Attachment matrix**:
A view of one Scope's Skills across its Attachable agents, showing each Agent attachment's mode and any missing coverage. It offers single-cell attach and detach actions, not batch selection.
_UI_: en "Attachment matrix" · zh「挂载矩阵」（另有「矩阵」）
_Avoid_: mount matrix, coverage grid, agent matrix

**Attach**:
Create a skill's attachment in one or more agents without reinstalling, keeping the canonical store and lock entry intact. It is the inverse of detach and requires the canonical folder.
_UI_: en "Attach" · zh「挂载到 Agent」（另有「挂载到 agent」「挂载到 {agent}」）
_Avoid_: mount, enable

**Copy to project**:
Create an independent project skill from a global skill's current content while retaining the original global skill. Its agent attachments use the project's own content; later global changes do not change the project copy.
_UI_: en "Copy to project" · zh「复制到项目」
_Avoid_: cross-scope attach, global link

**Copy to global**:
Create an independent **Global skill** from the current content of a **Project**'s **Skill**.
_UI_: en "Copy to global" · zh「复制到全局」
_Avoid_: cross-scope attach

**Detach**:
Remove a skill from one agent while keeping the canonical store and the skill's lock entry intact.
_UI_: en "Detach" · zh「解除 Agent 挂载」（另有「断开 agent 挂载」；后端作「解除挂载」）
_Avoid_: uninstall, disable, delete

**Uninstall**:
Remove a skill's canonical folder or link, all agent attachments, and any existing lock entry. Removing a link leaves the folder it points to intact.
_UI_: en "Uninstall" · zh「卸载」（另有「彻底卸载」）
_Avoid_: remove, delete

**Remove from Agents**:
Remove a Skill's selected Agent attachments while retaining its canonical store, existing Lock entry and Baseline fingerprint. It also supports Unmanaged and Copy-only skills; deleting their last copy requires explicit confirmation and a backup.
_UI_: en "Remove from Agents" · zh「移除 Agent 挂载」（另有「移除」「确认按 Agent 移除」；后端作「从 Agent 移除」）
_Avoid_: complete uninstall, detach

**Lock entry**:
The installation record that ties a skill name to its source, location, recorded version or content fingerprint, and any available install/update times.
_UI_: en "Lock entry" · zh「安装记录」（另有「lock 条目」「锁状态」「Lock」）
_Avoid_: manifest, metadata file

**Update check**:
The read-only comparison of each managed skill's recorded version or upstream content fingerprint against its source, run automatically or on demand for one scope. It never changes skill files.
_UI_: en "Update check" · zh「检查更新」
_Avoid_: update, sync, refresh

**Check attempt**:
One run of an update check, whether automatic or manual. A run that only uses cached source data is still a check attempt.
_UI_: en "Check attempt"（后端作「本次检查达到来源上限（{} 个）」）
_Avoid_: scan, poll

**Invalidated check**:
A check attempt whose results no longer apply because its project was successfully relocated or forgotten after it began. Returning to an earlier project root does not make those results applicable again.
_UI_: en "Invalidated check"（后端作「旧状态已失效，不会显示」）
_Avoid_: failed check, cancelled check

**Last check**:
The recorded time of the most recent check attempt for one scope. A check scoped to one skill does not advance it.
_UI_: en "Last check" · zh「上次检查」
_Avoid_: last sync, last refresh

**Last upstream success**:
The most recent time a source was successfully read from upstream. Cache hits do not advance it.
_UI_: en "Last upstream success" · zh「上次成功检查」
_Avoid_: last check, last fetch

**Update**:
Refresh a skill's canonical folder from its source and re-establish its attachments. Triggered manually after an Update check, or automatically by a Skill auto-update policy.
_UI_: en "Update" · zh「更新」（另有「更新 skill」「更新全部」）
_Avoid_: sync, upgrade

**Skill auto-update**:
An Update executed automatically after an automatic Update check because the skill's Skill auto-update policy permits it.
_UI_: en "Skill auto-update" · zh「Skill 自动更新」（另有「自动更新」）
_Avoid_: background install, unattended upgrade

**Skill auto-update policy**:
A per-skill, user-enabled authorization that allows Skill auto-updates when the Source supports a verified fixed target and no blocking condition exists. It is identified by Source and item coordinates, not by display name.
_UI_: en "Skill auto-update policy" · zh「策略」
_Avoid_: auto-update setting, subscription

**Auto-update run summary**:
The recorded outcome of the most recent Skill auto-update run in one Scope, including updated, skipped and failed skills.
_UI_: en "Auto-update run summary" · zh「最近一次运行」
_Avoid_: auto-update history, notification log

**App update**:
Replace the Skills Box desktop application itself with a newer release, after the user requests it.
_UI_: en "App update" · zh「应用更新」
_Avoid_: skill update, source update

**App update check**:
The read-only check for a newer Skills Box release, independent of a scope's managed skill versions.
_UI_: en "App update check" · zh「检查应用更新」（另有「尚未检查应用更新」）
_Avoid_: update check, skill update check

**Update candidate**:
A skill whose upstream version or content fingerprint differs from the one recorded in its lock entry, according to its Source's version comparison rule.
_UI_: en "Update candidate" · zh「更新候选」
_Avoid_: outdated skill, dirty skill

**Update target**:
The **Source** identity and applicable Git reference or **Marketplace version** of an **Update**, either for comparison in an **Update check** or for execution as a **Tracking update target** or **Pinned update target**.
_UI_: en "Update target" · zh「目标」（另有「确认的 SkillHub 目标版本」「原目标」）
_Avoid_: source spec, repo ref

**Tracking update target**:
An **Update target** that keeps the **Source**'s **Tracking ref** (or resolved release) without binding a verified content snapshot, so the written content is not promised to match a fixed target fingerprint.
_Avoid_: pinned target, content-pinned target

**Pinned update target**:
An **Update target** fixed to reproducible content — a resolved Git commit or verified staged **Marketplace version** content — together with its target content fingerprint, so execution consumes and post-write verifies that exact content.
_Avoid_: unpinned target, branch ref

**Tracking ref**:
The Git branch, tag or default branch recorded on a **Lock entry** that an **Update** follows from its **Source**. A **Pinned update target** stays separate from it and restores it after execution so later checks do not remain on a one-off commit.
_Avoid_: pinned commit, fixed ref

**Local modification**:
A difference between a skill's current files and the baseline recorded at its last install or update.
_UI_: en "Local modification" · zh「本地改动」
_Avoid_: dirty copy, user edit

**Baseline fingerprint**:
The recorded fingerprint of a skill folder used to detect local modifications.
_UI_: en "Baseline fingerprint" · zh「基线指纹」（另有「版本指纹」「安装内容基线」「本地基线」）
_Avoid_: hash, checksum

**Backup snapshot**:
A pre-operation copy of the lock, canonical folder, copy attachments, and attachment manifest.
_UI_: en "Backup snapshot" · zh「操作备份」（另有「备份列表」）
_Avoid_: archive, dump

**Backup retention**:
The preference to keep Backup snapshots after successful operations. Snapshots from failed or interrupted operations remain available independently of this preference.
_UI_: en "Backup retention" · zh「保留操作备份」
_Avoid_: disable backups, skip backup

**Protected backup snapshot**:
A Backup snapshot referenced by a running or interrupted Mutation session and therefore unavailable for deletion until that reference is cleared.
_UI_: en "Protected backup snapshot" · zh「受保护」
_Avoid_: locked backup, undeletable backup

**Diagnostic operation log**:
The append-only record of selected Skill operation outcomes and errors kept to help diagnose failures; it is not a complete application runtime log or operation history.
_UI_: en "Diagnostic operation log" · zh「诊断日志」（另有「记录诊断日志」）
_Avoid_: audit log, runtime log

**App data**:
The data Skills Box creates and keeps for its own operation, including settings, project registrations, discovery history, backup snapshots, diagnostic logs and caches. It excludes installed Skill files, Agent attachments and data owned by external tools.
_UI_: en "App data" · zh「应用数据」
_Avoid_: skill data, all local data

**Read model**:
The projection of the lock and filesystem that the UI displays.
_Avoid_: cache, state

**Mutation task**:
A serialized operation that changes skills or agent attachments.
_Avoid_: job, command

**Batch operation**:
One user-requested Update, Uninstall, Remove from Agents, Attach, Detach, Clean stale records, or Restore skill applied to selected Skills or Stale lock entries within one Scope.
_UI_: en "Batch operation" · zh「批量操作」（另有「批量{action}」）
_Avoid_: cross-scope operation, bulk install

**Batch target**:
A Skill or Stale lock entry selected for a Batch operation, paired with one selected Agent when the action is Attach, Detach or Remove from Agents.
_UI_: en "Batch target"（后端作「已处理 {completed} / {total} 个目标」）
_Avoid_: install target, selected row

**Mutation session**:
One execution of one mutation task, ending in a single outcome. The task is the serialized operation; the session is one run of it.
_Avoid_: job, runner, transaction

**Mutation surface**:
The shared frontend lifecycle for every mutation dialog: drivers normalize CLI task streams and native promises into one outcome, progress/error/result UI and refresh policy.
_Avoid_: task runner, mutation store, dialog runner

**Fake backend**:
The typed in-memory implementation of every IPC command shared by App tests and the preview; it owns call recording, task channels and native snapshot changes.
_Avoid_: mock, stub, test server

**Anomaly**:
A state that does not match the canonical model, such as an orphan folder, broken link, or stale lock entry.
_UI_: en "Anomaly" · zh「异常」（另有「异常提示」）
_Avoid_: error, corruption

**Scope**:
The global user context or one registered **Project** in which **Skills**, **Independent MCP configurations** and native **Plugins** are managed.
_UI_: en "Scope" · zh「作用域」（取值为「全局」与「项目」）
_Avoid_: level, target
