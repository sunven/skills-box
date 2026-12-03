# Agent views preserve native resource ownership

An Agent view brings together Skills, independent MCP configurations and Plugins for one coding tool and the selected global or Project context. A Project view includes global sources and Project entries with their origin and observable inheritance or override state. Each operation retains its resource's owning Scope, native configuration layer and existing lifecycle, while Plugin-provided components link to management of their Plugin.

This extends the single-Scope display rule in [ADR-0011](0011-project-scope-registry.md). Reading both global and Project sources provides the context users need to understand a tool's configuration. Retaining each resource's ownership preserves independent Project Skill copies and the native Plugin configuration model during edits, updates and removal.

Known compatibility directories appear under the same coding tool, including Codex's legacy Skill directory, with directory provenance retained for review and actions. User-defined Extra agents retain their defined identities. Q8–Q11 and Q18 of the 2026-12-03 [Agent management interview](../../.scratch/agent-management/spec.md) establish these relationships and the explicit complete-Uninstall flow for shared physical Skill directories.
