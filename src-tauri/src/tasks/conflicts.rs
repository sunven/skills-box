//! Name-collision detection shared by install preview and install execution.
//!
//! The CLI would overwrite a same-named skill (lock key or canonical folder)
//! without asking, so the app must reject conflicts before spawning. Both the
//! installer and the preview reuse [`find_conflicts`].

use crate::tr;
use std::collections::HashMap;
use std::fs;

use serde::Serialize;

use crate::error::AppError;
use crate::inventory::ManagementState;
use crate::paths::AppPaths;
use crate::scope_layout::ScopeLayout;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictInfo {
    pub management: ManagementState,
    pub source: Option<String>,
    /// An exact-name retry can back up every occupied destination. Aliases and
    /// filesystem entries omitted by the inventory must never use that bypass.
    #[serde(skip)]
    pub(crate) retryable: bool,
}

/// Look up existing skills by name. Returns only names that already exist as
/// managed, copy-only, or unmanaged entries.
///
/// Stale lock entries have no folder and are therefore dropped from the
/// inventory snapshot, but they still occupy the lock key: installing the same
/// name would make the CLI overwrite that entry, so they are reported as
/// managed conflicts too (spec §7.1).
pub fn find_conflicts(
    paths: &AppPaths,
    layout: &ScopeLayout,
    names: &[String],
) -> Result<HashMap<String, ConflictInfo>, AppError> {
    if names.is_empty() {
        return Ok(HashMap::new());
    }
    let catalog = layout.catalog(paths)?;
    let mut conflicts = HashMap::new();
    for name in names {
        super::install::validate_skill_name(name)?;
        let destination = crate::cli::install_directory_name(name);
        let installed_name = catalog.lock.name_for_directory(&destination);
        let located = crate::inventory::locate_in_catalog(&catalog, installed_name);
        // Lock keys retain the original name; retry authorization must match
        // that identity as well as cover every occupied physical destination.
        let mut conflict = [installed_name, name.as_str()].into_iter().find_map(|key| {
            let located = crate::inventory::locate_in_catalog(&catalog, key);
            let entry = catalog.lock.get(key);
            let management = located
                .as_ref()
                .map(|skill| skill.management)
                .or_else(|| entry.map(|_| ManagementState::Managed))?;
            Some(ConflictInfo {
                management,
                source: entry.map(|entry| {
                    crate::update_target::resolve_source(entry)
                        .unwrap_or_else(|_| entry.source.clone())
                }),
                retryable: key == name,
            })
        });
        // lstat catches case aliases, plain files and dangling symlinks even
        // when no inventory row exists. The filesystem decides case equality.
        for directory in std::iter::once(&layout.canonical_dir)
            .chain(layout.agents.iter().map(|agent| &agent.skills_dir))
        {
            let path = directory.join(&destination);
            match fs::symlink_metadata(&path) {
                Ok(_) => {
                    let backed_up = located.as_ref().is_some_and(|skill| {
                        skill.canonical_path.as_ref() == Some(&path)
                            || skill
                                .attachments
                                .iter()
                                .any(|attachment| attachment.path == path)
                    });
                    let info = conflict.get_or_insert(ConflictInfo {
                        management: ManagementState::Unmanaged,
                        source: None,
                        retryable: false,
                    });
                    info.retryable &= backed_up;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(AppError::skill_read_failed_context(
                        &tr!("task.conflicts.check_target_failed", path = path.display()),
                        error,
                    ));
                }
            }
        }
        if let Some(conflict) = conflict {
            conflicts.insert(name.clone(), conflict);
        }
    }
    Ok(conflicts)
}

pub trait ConflictProvider: Send + Sync {
    fn lookup(&self, layout: &ScopeLayout, names: &[String]) -> HashMap<String, ConflictInfo>;
}

/// Production adapter over the inventory read model. A read failure degrades to
/// "no conflicts known"; the installer re-checks server-side before writing.
#[derive(Debug, Clone)]
pub struct InventoryConflictProvider {
    paths: AppPaths,
}

impl InventoryConflictProvider {
    pub fn new(paths: AppPaths) -> Self {
        Self { paths }
    }
}

impl ConflictProvider for InventoryConflictProvider {
    fn lookup(&self, layout: &ScopeLayout, names: &[String]) -> HashMap<String, ConflictInfo> {
        find_conflicts(&self.paths, layout, names).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn find_conflicts(
        paths: &AppPaths,
        names: &[String],
    ) -> Result<HashMap<String, ConflictInfo>, AppError> {
        let layout = ScopeLayout::global(paths, Vec::new());
        super::find_conflicts(paths, &layout, names)
    }

    fn write_skill(home: &std::path::Path, name: &str) {
        let dir = home.join(".agents/skills").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {name} description\n---\n"),
        )
        .unwrap();
    }

    #[test]
    fn detects_managed_and_unmanaged_names_with_existing_source() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        write_skill(&home, "alpha");
        write_skill(&home, "beta");
        fs::write(
            paths.lock_path(),
            r#"{"version":3,"skills":{"alpha":{"source":"acme/skills","sourceType":"github","sourceUrl":"https://github.com/acme/skills.git","skillPath":"skills/alpha/SKILL.md","skillFolderHash":"0123456789abcdef0123456789abcdef01234567","installedAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-02-03T04:05:06.000Z"}}}"#,
        )
        .unwrap();

        let names = vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()];
        let conflicts = find_conflicts(&paths, &names).unwrap();

        assert_eq!(conflicts.len(), 2);
        assert_eq!(conflicts["alpha"].management, ManagementState::Managed);
        assert_eq!(conflicts["alpha"].source.as_deref(), Some("acme/skills"));
        assert_eq!(conflicts["beta"].management, ManagementState::Unmanaged);
        assert_eq!(conflicts["beta"].source, None);
        assert!(!conflicts.contains_key("gamma"));
    }

    #[test]
    fn empty_name_list_skips_inventory_read() {
        let paths = AppPaths::new("/nonexistent/home", "/nonexistent/app-data");
        assert!(find_conflicts(&paths, &[]).unwrap().is_empty());
    }

    #[test]
    fn normalized_destination_conflicts_with_existing_content() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("data"));
        write_skill(paths.home(), "my-skill");
        let conflicts = find_conflicts(&paths, &["My Skill".into()]).unwrap();
        assert_eq!(conflicts["My Skill"].management, ManagementState::Unmanaged);
    }

    #[test]
    fn case_alias_conflicts_on_case_insensitive_filesystems() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("data"));
        write_skill(paths.home(), "Alpha");
        if !paths.canonical_skills_dir().join("alpha").exists() {
            return; // This filesystem keeps the two destinations separate.
        }
        assert!(
            find_conflicts(&paths, &["alpha".into()])
                .unwrap()
                .contains_key("alpha")
        );
    }

    #[test]
    fn destination_occupancy_does_not_require_an_inventory_row() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("data"));
        let agent = crate::inventory::AgentDir {
            id: "claude-code".into(),
            display_name: "Claude Code".into(),
            universal: false,
            skills_dir: paths.home().join(".claude/skills"),
        };
        fs::create_dir_all(paths.canonical_skills_dir()).unwrap();
        fs::create_dir_all(&agent.skills_dir).unwrap();
        fs::write(paths.canonical_skills_dir().join("my-skill"), "local file").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("missing", agent.skills_dir.join("other-skill")).unwrap();
        let layout = ScopeLayout::global(&paths, vec![agent]);
        let conflicts =
            super::find_conflicts(&paths, &layout, &["My Skill".into(), "Other Skill".into()])
                .unwrap();
        assert!(conflicts.contains_key("My Skill"));
        #[cfg(unix)]
        assert!(conflicts.contains_key("Other Skill"));
    }

    #[test]
    fn stale_lock_entries_still_reserve_their_name() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let paths = AppPaths::new(&home, tmp.path().join("app-data"));
        fs::create_dir_all(paths.agents_root()).unwrap();
        // Lock entry with no canonical folder and no agent copy anywhere.
        fs::write(
            paths.lock_path(),
            r#"{"version":3,"skills":{"ghost":{"source":"acme/skills","sourceType":"github","sourceUrl":"https://github.com/acme/skills.git","skillPath":"skills/ghost/SKILL.md","skillFolderHash":"0123456789abcdef0123456789abcdef01234567","installedAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-02-03T04:05:06.000Z"}}}"#,
        )
        .unwrap();

        let conflicts = find_conflicts(&paths, &["ghost".to_string()]).unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts["ghost"].management, ManagementState::Managed);
        assert_eq!(conflicts["ghost"].source.as_deref(), Some("acme/skills"));
    }
}
