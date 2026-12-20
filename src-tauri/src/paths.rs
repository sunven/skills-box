//! Injectable application paths.
//!
//! Production resolves `~/Library/Application Support/com.sunven.skills-box`.
//! In debug builds `SKILLS_BOX_ROOT` may redirect only the app-data root (never
//! `HOME`) so tests and manual sandboxes cannot write to the real app data.
//! Release builds ignore `SKILLS_BOX_ROOT` entirely. Tests construct
//! `AppPaths::new(home, app_data)` with temp directories.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const APP_IDENTIFIER: &str = "com.sunven.skills-box";

#[derive(Debug, Clone)]
pub struct AppPaths {
    home: PathBuf,
    app_data: PathBuf,
    pub(crate) data_coordination: std::sync::Arc<crate::app_data::coordination::Coordination>,
}

impl AppPaths {
    pub fn discover() -> Self {
        let home = discover_home();
        let root = std::env::var_os("SKILLS_BOX_ROOT");
        Self::from_env_values(home, root, cfg!(debug_assertions))
    }

    /// Deterministic constructor used by tests and by `discover`.
    ///
    /// `debug` mirrors `cfg!(debug_assertions)`; when false the override root
    /// is ignored, which is the release-build contract.
    pub fn from_env_values(home: PathBuf, root: Option<OsString>, debug: bool) -> Self {
        let app_data = match (debug, root) {
            (true, Some(root)) if !root.is_empty() => PathBuf::from(root),
            _ => default_app_data_root(&home),
        };
        Self::new(home, app_data)
    }

    /// Fully injectable constructor for tests and future settings plumbing.
    pub fn new(home: impl Into<PathBuf>, app_data: impl Into<PathBuf>) -> Self {
        Self {
            home: home.into(),
            app_data: app_data.into(),
            data_coordination: Default::default(),
        }
    }

    pub(crate) fn data_preferences(&self) -> crate::settings::DataPreferences {
        self.data_coordination
            .policy()
            .unwrap_or_else(|| crate::settings::data_preferences(self))
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn app_data(&self) -> &Path {
        &self.app_data
    }

    pub fn agents_root(&self) -> PathBuf {
        self.home.join(".agents")
    }

    pub fn canonical_skills_dir(&self) -> PathBuf {
        self.agents_root().join("skills")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.agents_root().join(".skill-lock.json")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.app_data.join("backups")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.app_data.join("logs")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.app_data.join("cache")
    }

    /// Persisted summary of the last full update check. Kept outside `cache/`
    /// because it is user-visible state, not disposable data.
    pub fn update_check_state_path(&self) -> PathBuf {
        self.app_data.join("update-check.json")
    }

    /// Per-skill auto-update policies and the last run summary. User-visible
    /// state, preserved by app-data cleanup.
    pub fn skill_auto_update_path(&self) -> PathBuf {
        self.app_data.join("skill-auto-update.json")
    }

    /// User-defined extra agents. Editable by hand; the UI writes the same file.
    pub fn agents_config_path(&self) -> PathBuf {
        self.app_data.join("agents.json")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.app_data.join("settings.json")
    }

    /// Registered project roots and the last active scope.
    pub fn projects_path(&self) -> PathBuf {
        self.app_data.join("projects.json")
    }

    pub fn baselines_dir(&self) -> PathBuf {
        self.app_data.join("baselines")
    }

    /// Runtime coordination files (the interrupted-mutation marker).
    pub fn runtime_dir(&self) -> PathBuf {
        self.app_data.join("runtime")
    }

    pub fn interrupted_marker_path(&self) -> PathBuf {
        self.runtime_dir().join("interrupted-mutation.json")
    }

    /// Empty working directory handed to CLI child processes. Keeping cwd out
    /// of any project avoids project-scoped agent/skill discovery.
    pub fn cli_cwd(&self) -> PathBuf {
        self.app_data.join("cli-cwd")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for dir in [
            self.app_data.clone(),
            self.backups_dir(),
            self.logs_dir(),
            self.cache_dir(),
            self.baselines_dir(),
            self.runtime_dir(),
            self.cli_cwd(),
        ] {
            std::fs::create_dir_all(&dir)?;
        }
        Ok(())
    }

    /// Abbreviate the home prefix with `~` for display in the UI.
    pub fn display(&self, path: &Path) -> String {
        abbreviate_home(&self.home, path)
    }
}

/// Abbreviate a path that starts with `home` using `~` for display.
pub(crate) fn abbreviate_home(home: &Path, path: &Path) -> String {
    let stripped = path.strip_prefix(home).ok().or_else(|| {
        #[cfg(windows)]
        {
            strip_prefix_case_insensitive(home, path)
        }
        #[cfg(not(windows))]
        {
            None
        }
    });
    match stripped {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => {
            let mut rendered = String::from("~");
            for component in rest.components() {
                rendered.push('/');
                rendered.push_str(&component.as_os_str().to_string_lossy());
            }
            rendered
        }
        None => path.display().to_string(),
    }
}

#[cfg(windows)]
fn strip_prefix_case_insensitive<'a>(home: &Path, path: &'a Path) -> Option<&'a Path> {
    let home_components: Vec<String> = home
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let mut iter = path.components();
    for expected in &home_components {
        let actual = iter.next()?;
        if actual.as_os_str().to_string_lossy().to_ascii_lowercase() != *expected {
            return None;
        }
    }
    Some(iter.as_path())
}

fn discover_home() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return PathBuf::from(profile);
        }
        if let (Some(drive), Some(path)) = (
            std::env::var_os("HOMEDRIVE").filter(|v| !v.is_empty()),
            std::env::var_os("HOMEPATH").filter(|v| !v.is_empty()),
        ) {
            let mut combined = drive;
            combined.push(path);
            return PathBuf::from(combined);
        }
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home);
        }
        PathBuf::from("C:\\")
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"))
    }
}

pub fn default_app_data_root(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        home.join("Library")
            .join("Application Support")
            .join(APP_IDENTIFIER)
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            let appdata = PathBuf::from(appdata);
            // Only honor process APPDATA when home matches the process user
            // profile; tests constructing AppPaths::from_env_values with a
            // synthetic home keep their app_data under that synthetic home.
            if std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .is_some_and(|profile| profile.as_os_str().eq_ignore_ascii_case(home.as_os_str()))
            {
                return appdata.join(APP_IDENTIFIER);
            }
        }
        home.join("AppData").join("Roaming").join(APP_IDENTIFIER)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        home.join(".local").join("share").join(APP_IDENTIFIER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/Users/tester")
    }

    #[test]
    fn default_app_data_lives_under_application_support() {
        let paths = AppPaths::from_env_values(home(), None, true);
        #[cfg(target_os = "macos")]
        assert_eq!(
            paths.app_data(),
            Path::new("/Users/tester/Library/Application Support/com.sunven.skills-box")
        );
        #[cfg(target_os = "windows")]
        assert_eq!(
            paths.app_data(),
            home().join("AppData").join("Roaming").join(APP_IDENTIFIER)
        );
        assert_eq!(paths.home(), home());
    }

    #[test]
    fn debug_build_honors_skills_box_root_for_app_data_only() {
        let paths = AppPaths::from_env_values(
            home(),
            Some(OsString::from("/tmp/skills-box-sandbox")),
            true,
        );
        assert_eq!(paths.app_data(), Path::new("/tmp/skills-box-sandbox"));
        assert_eq!(paths.home(), home());
        assert_eq!(
            paths.lock_path(),
            Path::new("/Users/tester/.agents/.skill-lock.json")
        );
    }

    #[test]
    fn release_build_ignores_skills_box_root() {
        let paths = AppPaths::from_env_values(
            home(),
            Some(OsString::from("/tmp/skills-box-sandbox")),
            false,
        );
        assert_eq!(paths.app_data(), default_app_data_root(&home()));
    }

    #[test]
    fn exposes_shared_paths_and_ensures_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path().join("home"), tmp.path().join("app-data"));
        paths.ensure_dirs().unwrap();
        for dir in [
            paths.app_data(),
            &paths.backups_dir(),
            &paths.logs_dir(),
            &paths.cache_dir(),
            &paths.baselines_dir(),
            &paths.runtime_dir(),
            &paths.cli_cwd(),
        ] {
            assert!(dir.is_dir(), "{} should be a directory", dir.display());
        }
        assert_eq!(
            paths.canonical_skills_dir(),
            tmp.path().join("home/.agents/skills")
        );
        assert_eq!(
            paths.lock_path(),
            tmp.path().join("home/.agents/.skill-lock.json")
        );
        assert_eq!(
            paths.update_check_state_path(),
            tmp.path().join("app-data/update-check.json")
        );
        assert_eq!(
            paths.projects_path(),
            tmp.path().join("app-data/projects.json")
        );
    }

    #[test]
    fn display_abbreviates_home_prefix() {
        let paths = AppPaths::new("/Users/tester", "/tmp/app-data");
        assert_eq!(
            paths.display(Path::new("/Users/tester/.claude/skills")),
            "~/.claude/skills"
        );
        assert_eq!(paths.display(Path::new("/tmp/app-data")), "/tmp/app-data");
        assert_eq!(paths.display(Path::new("/Users/tester")), "~");
    }
}

impl PartialEq for AppPaths {
    fn eq(&self, other: &Self) -> bool {
        self.home == other.home && self.app_data == other.app_data
    }
}
impl Eq for AppPaths {}
