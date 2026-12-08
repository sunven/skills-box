# Skills Box

A macOS-first desktop tool for managing Skills, independent MCP configurations and native Plugins in global and project contexts across coding agents.

## Language

**Global skill**:
A skill installed at user scope, available across projects and mounted into one or more agents.
_Avoid_: user skill, system skill

**Project**:
A directory registered in the app that provides a shared project context for **Skill**, **Independent MCP configuration** and native **Plugin** management.
_Avoid_: workspace, folder

**Project root**:
The directory that anchors one **Project**'s **Skills**, **Agent attachments**, **Independent MCP configurations** and native **Plugin** configuration. Relocating a Project preserves its identity while changing its root.
_Avoid_: project path, folder

**Relocate**:
Point an existing project at a new root while keeping its identity, used when the old root is unavailable.
_Avoid_: move, rename

**Forget**:
Remove a **Project** from the registry while retaining its files, **Agent attachments**, **Independent MCP configurations** and native **Plugin** configuration.
_Avoid_: remove project, delete project

**Canonical store**:
The directory that holds one scope's actual skill folders, shared by all agents in that scope.
_Avoid_: cache, source directory

**Skill**:
A folder identified by its `SKILL.md` and name, containing reusable instructions for coding agents.
_Avoid_: package, plugin

**Plugin**:
A native extension recognized by an Agent and managed as one unit, which may contain Skills and other capabilities.
_Avoid_: skill, expert pack

**Plugin configuration layer**:
The native configuration context that owns a Plugin setting or Plugin marketplace declaration, such as the user's defaults, shared Project configuration or personal configuration within a Project.
_Avoid_: installation location, cache scope

**Inherited plugin**:
A Plugin made available to a Project through a broader configuration context, subject to the Agent's configuration and loading rules.
_Avoid_: project installation, copied plugin

**Plugin marketplace**:
A source registered with an Agent that catalogs Plugins available to that Agent.
_Avoid_: skill marketplace, marketplace source

**Plugin marketplace declaration**:
A Plugin configuration layer's reference to a Plugin marketplace, distinct from the marketplace content and Plugin installations that the Agent may share across Projects.
_Avoid_: marketplace cache, installed marketplace

**Plugin marketplace sync**:
Refresh a Plugin marketplace and apply any related Plugin content changes defined by its Agent, including changes to disabled Plugins.
_Avoid_: update check, reread, skill update

**Plugin reinstall**:
A native operation that installs an already installed Plugin again; it does not by itself mean upgrading to a newer release.
_Avoid_: plugin update, restore skill

**Expert pack**:
A published collection of member skills and a workflow skill that coordinates them for a task. The Chinese UI labels it 「专家包」.
_Avoid_: plugin, skill bundle

**Pack workflow**:
The Skill that serves as an Expert pack's entry point and describes how its Pack members work together.
_Avoid_: master skill, workflow engine

**Pack member**:
A Skill included in an Expert pack for use by its Pack workflow.
_Avoid_: sub-agent, bundled plugin

**Pack snapshot**:
The published and installed workflow content, member identities and member versions confirmed for one Expert pack installation. It remains the reference for that installation when the published pack or local members later change.
_Avoid_: pack release, package version

**Forget expert pack**:
Remove an Expert pack's grouping and associations in one Scope while retaining its Skills, Agent attachments and independent source records. The Chinese UI labels it 「忘记专家包」.
_Avoid_: uninstall pack, delete pack

**Skill content**:
The files and directories inside a skill folder other than its `SKILL.md` entry point, such as references, scripts, and assets.
_Avoid_: resources, bundled files

**Content browser**:
The read-only tree-and-preview view of one skill's content.
_Avoid_: file explorer, file manager

**File preview**:
The read-only rendering of one skill content file: rendered Markdown, raw text, an image, or metadata only.
_Avoid_: viewer, editor

**Managed skill**:
A skill with a lock entry, whether its files live in the canonical store or only in agent copies.
_Avoid_: installed skill, tracked skill

**Unmanaged skill**:
A skill found on disk without a lock entry.
_Avoid_: foreign skill, external skill

**Copy-only skill**:
A managed skill with no canonical folder; its files exist only as agent copies.
_Avoid_: legacy skill, detached skill

**Stale lock entry**:
A lock entry with no corresponding skill folder anywhere within its Scope.
_Avoid_: ghost, orphan

**Clean stale records**:
Remove Stale lock entries and their Baseline fingerprints while retaining Skill files, Agent attachments and Discovery history. The Chinese UI labels it 「清理记录」.
_Avoid_: uninstall, repair

**Missing-source skill**:
A Managed skill whose Source still exists but no longer contains the recorded skill path, reported as 源路径缺失; its installed files remain usable but it can no longer be updated.
_Avoid_: dead skill, broken skill

**Clean missing-source skills**:
Remove every Missing-source skill in the current Scope in one action. It uses Uninstall semantics — skill folders, Agent attachments and Lock entries are removed — rather than Clean stale records, which keeps skill files.
_Avoid_: clean records, detach source, repair

**Restore skill**:
Reinstall a missing Skill from the Source recorded in its Lock entry. The Chinese UI labels it 「恢复技能」.
_Avoid_: repair, backup restore

**Source**:
The upstream origin a skill is installed from, either a Git source or a published Skill or Expert pack offered by a Marketplace source.
_Avoid_: repo, registry

**Git source**:
A public Git repository that provides skills for installation and upstream discovery.
_Avoid_: marketplace source

**Skill marketplace**:
The app's entry for obtaining skills from Marketplace sources. The Chinese UI labels it 「技能市场」.
_Avoid_: skill store, source discovery

**Marketplace detail**:
The description, available content and any release information for one Skill or Expert pack listed by a Marketplace source, distinct from management of its local installation. The Chinese UI labels it 「市场详情」.
_Avoid_: installed skill detail, installation record

**Marketplace snapshot**:
Skill content captured by a Marketplace source for browsing. It may differ from the current installation Source's content and does not by itself identify a published release.
_Avoid_: Marketplace version, Pack snapshot

**Marketplace source**:
A service that catalogs Skills or Expert packs for installation through the Skill marketplace, such as SkillHub, skills.sh or ClawHub. It may distribute published releases itself or direct users to a Git source; the catalog service and the installation Source need not be the same.
_Avoid_: marketplace instance, Git source

**Marketplace coordinate**:
The identity of a skill entry within a Marketplace source, including the source's publisher or upstream namespace and skill identifier. It is distinct from the skill's local name, installation Source and any one published version.
_Avoid_: installation name, display name

**Marketplace version**:
The version or resolved reference a Marketplace source assigns to a release of a published skill, such as a version label or a commit. It can differ from version information declared inside the skill's content.
_Avoid_: content hash, Git ref

**Discovery source**:
A Git source associated with at least one existing installation record in Global scope or a registered Project, whose default branch is followed for Source discovery.
_Avoid_: subscription, watched repository

**Source catalog**:
The latest successfully observed set of skills available from a Discovery source, shared across Global and Project scopes.
_Avoid_: inventory, lock file

**Discovery history**:
The Source catalog and recorded read and ignore decisions retained for a Discovery source, including while that source is inactive.
_Avoid_: cache, installation history

**Discovered skill**:
A skill observed in a Source catalog, identified by its source and case-insensitive name. A change to its source path alone does not change its identity.
_Avoid_: managed skill, update candidate

**Source archive**:
The files of a Git source at one commit, used by an update check to compare skill content with the recorded version fingerprint.
_Avoid_: backup snapshot, installed skill copy

**Install**:
Add a skill from a source to the canonical store and attach it to the selected agents.
_Avoid_: add, sync

**Skill publication**:
The local part of an Install or Update that places prepared Skill content in a Scope's Canonical store, records its Source and Baseline fingerprint, and establishes the required Agent attachments.
_Avoid_: download, marketplace release

**Install preview**:
The read-only list of skills discovered in a source before installation.
_Avoid_: scan, listing

**Source discovery**:
The read-only inspection of Discovery sources to find skills available from upstream, including those not installed locally. The Chinese UI labels it 「发现」.
_Avoid_: update check, automatic install

**New skill**:
A Discovered skill first encountered after its source's initial successful discovery. Existing uninstalled skills encountered during that initial discovery are available discoveries, without the 「新增」 label.
_Avoid_: update candidate, uninstalled skill

**Unread discovery**:
A New skill whose discovery reminder remains unacknowledged, independently of where it is installed.
_Avoid_: uninstalled skill, update candidate

**Ignored discovery**:
A Discovered skill the user has excluded from ordinary discovery listings and reminders across all Scopes. Restoring it makes it visible as acknowledged.
_Avoid_: uninstalled skill, deleted skill

**Install target**:
The selected agents plus the canonical store that an install writes to.
_Avoid_: destination, target agents

**Agent**:
A coding tool, such as Claude Code or Codex, whose **Skills**, **Independent MCP configurations** and native **Plugins** can be managed in a **Scope** according to its capabilities.
_Avoid_: client, target

**Independent MCP configuration**:
A connection to an MCP server configured for an **Agent** in a **Scope**, independently of a **Plugin**.
_Avoid_: plugin component, skill attachment

**MCP configuration layer**:
The native configuration context that owns an **Independent MCP configuration** or its enablement setting, such as user defaults, shared **Project** configuration or personal configuration within a Project.
_Avoid_: installation location, connection status

**Agent view**:
The management view of one **Agent** in the selected **Scope**, bringing together its **Skills**, **Independent MCP configurations** and native **Plugins**, including the components provided by those Plugins. The UI entry is labeled 「Agents」.
_Avoid_: agent instance, agent profile

**Extra agent**:
An agent defined outside the vendored CLI catalog, either shipped with the app or added by the user; skills-box attaches its skills natively instead of through the CLI. It appears in the UI only when its detection path exists, and participates in project scope only when a project skills directory is configured.
_Avoid_: custom agent, third-party agent

**Universal agent**:
An Agent that reads a Scope's Canonical store directly instead of receiving Agent attachments, so it has no per-skill attach or detach action. The UI presents its skills as shared.
_Avoid_: native agent, shared agent, universal skill

**Agent attachment**:
The representation of a skill inside an agent's skills directory for one scope, either a symbolic link or a copy. The Chinese UI labels it 「挂载」.
_Avoid_: installation, mount

**Attachable agent**:
An Agent in a Scope's attach targets that can receive a new Agent attachment, excluding Universal agents.
_Avoid_: mount target, column agent

**Attachment matrix**:
A view of one Scope's Skills across its Attachable agents, showing each Agent attachment's mode and any missing coverage. It offers single-cell attach and detach actions, not batch selection. The Chinese UI labels it 「挂载矩阵」.
_Avoid_: mount matrix, coverage grid, agent matrix

**Attach**:
Create a skill's attachment in one or more agents without reinstalling, keeping the canonical store and lock entry intact. It is the inverse of detach and requires the canonical folder.
_Avoid_: mount, enable

**Copy to project**:
Create an independent project skill from a global skill's current content while retaining the original global skill. Its agent attachments use the project's own content; later global changes do not change the project copy.
_Avoid_: cross-scope attach, global link

**Detach**:
Remove a skill from one agent while keeping the canonical store and the skill's lock entry intact.
_Avoid_: uninstall, disable, delete

**Uninstall**:
Remove a skill's canonical folder or link, all agent attachments, and any existing lock entry. Removing a link leaves the folder it points to intact.
_Avoid_: remove, delete

**Remove from Agents**:
Remove a Skill's selected Agent attachments while retaining its canonical store, existing Lock entry and Baseline fingerprint. It also supports Unmanaged and Copy-only skills; deleting their last copy requires explicit confirmation and a backup.
_Avoid_: complete uninstall, detach

**Lock entry**:
The installation record that ties a skill name to its source, location, recorded version or content fingerprint, and any available install/update times.
_Avoid_: manifest, metadata file

**Update check**:
The read-only comparison of each managed skill's recorded version or upstream content fingerprint against its source, run automatically or on demand for one scope. It never changes skill files.
_Avoid_: update, sync, refresh

**Check attempt**:
One run of an update check, whether automatic or manual. A run that only uses cached source data is still a check attempt.
_Avoid_: scan, poll

**Invalidated check**:
A check attempt whose results no longer apply because its project was successfully relocated or forgotten after it began. Returning to an earlier project root does not make those results applicable again.
_Avoid_: failed check, cancelled check

**Last check**:
The recorded time of the most recent check attempt for one scope. A check scoped to one skill does not advance it.
_Avoid_: last sync, last refresh

**Last upstream success**:
The most recent time a source was successfully read from upstream. Cache hits do not advance it.
_Avoid_: last check, last fetch

**Update**:
Refresh a skill's canonical folder from its source and re-establish its attachments. Triggered manually after an Update check, or automatically by a Skill auto-update policy.
_Avoid_: sync, upgrade

**Skill auto-update**:
An Update executed automatically after an automatic Update check because the skill's Skill auto-update policy permits it. The Chinese UI labels it 「自动更新」.
_Avoid_: background install, unattended upgrade

**Skill auto-update policy**:
A per-skill, user-enabled authorization that allows Skill auto-updates when the Source supports a verified fixed target and no blocking condition exists. It is identified by Source and item coordinates, not by display name.
_Avoid_: auto-update setting, subscription

**Auto-update run summary**:
The recorded outcome of the most recent Skill auto-update run in one Scope, including updated, skipped and failed skills.
_Avoid_: auto-update history, notification log

**App update**:
Replace the Skills Box desktop application itself with a newer release, after the user requests it.
_Avoid_: skill update, source update

**App update check**:
The read-only check for a newer Skills Box release, independent of a scope's managed skill versions.
_Avoid_: update check, skill update check

**Update candidate**:
A skill whose upstream version or content fingerprint differs from the one recorded in its lock entry, according to its Source's version comparison rule.
_Avoid_: outdated skill, dirty skill

**Update target**:
The resolved source identity and applicable Git reference or Marketplace version used to check or perform an update. Execution uses the target prepared and verified for that run.
_Avoid_: source spec, repo ref

**Local modification**:
A difference between a skill's current files and the baseline recorded at its last install or update.
_Avoid_: dirty copy, user edit

**Baseline fingerprint**:
The recorded fingerprint of a skill folder used to detect local modifications.
_Avoid_: hash, checksum

**Backup snapshot**:
A pre-operation copy of the lock, canonical folder, copy attachments, and attachment manifest.
_Avoid_: archive, dump

**Backup retention**:
The preference to keep Backup snapshots after successful operations. Snapshots from failed or interrupted operations remain available independently of this preference.
_Avoid_: disable backups, skip backup

**Protected backup snapshot**:
A Backup snapshot referenced by a running or interrupted Mutation session and therefore unavailable for deletion until that reference is cleared.
_Avoid_: locked backup, undeletable backup

**Diagnostic operation log**:
The append-only record of selected Skill operation outcomes and errors kept to help diagnose failures; it is not a complete application runtime log or operation history.
_Avoid_: audit log, runtime log

**App data**:
The data Skills Box creates and keeps for its own operation, including settings, project registrations, discovery history, backup snapshots, diagnostic logs and caches. It excludes installed Skill files, Agent attachments and data owned by external tools.
_Avoid_: skill data, all local data

**Read model**:
The projection of the lock and filesystem that the UI displays.
_Avoid_: cache, state

**Mutation task**:
A serialized operation that changes skills or agent attachments.
_Avoid_: job, command

**Batch operation**:
One user-requested Update, Uninstall, Remove from Agents, Attach, Detach, Clean stale records, or Restore skill applied to selected Skills or Stale lock entries within one Scope.
_Avoid_: cross-scope operation, bulk install

**Batch target**:
A Skill or Stale lock entry selected for a Batch operation, paired with one selected Agent when the action is Attach, Detach or Remove from Agents.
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
_Avoid_: error, corruption

**Scope**:
The global user context or one registered **Project** in which **Skills**, **Independent MCP configurations** and native **Plugins** are managed.
_Avoid_: level, target
