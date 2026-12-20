use super::Coordinate;
use crate::tr;
use crate::{
    error::AppError,
    paths::AppPaths,
    process::{CancelToken, CommandSpec, ProcessExecutor},
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

pub const INSTALL_COMMAND: &str = "curl -fsSL https://skillhub-1388575217.cos.ap-guangzhou.myqcloud.com/install/install.sh | bash -s -- --cli-only";
pub const INSTRUCTIONS_URL: &str = "https://skillhub.cn/install/skillhub.md";

/// A non-executable file must not shadow a working install: it is found first
/// in `~/.local/bin` and then fails every spawn.
fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).is_ok_and(|m| m.is_file())
    }
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub error: Option<AppError>,
    pub install_command: String,
    pub instructions_url: String,
}
#[derive(Debug, Clone)]
pub struct Runtime {
    pub program: PathBuf,
    pub env: BTreeMap<String, String>,
}
impl Runtime {
    pub fn install(&self, c: &Coordinate, version: &str, stage: &Path) -> CommandSpec {
        // Separate --namespace forces the public resolver path. @ns/slug also
        // works, but falls back to saved enterprise credentials on a 404.
        CommandSpec::new(
            &self.program,
            vec![
                "--skip-self-upgrade".into(),
                "install".into(),
                format!("{}@{version}", c.slug),
                "--namespace".into(),
                c.namespace.clone(),
                "--dir".into(),
                stage.to_string_lossy().into_owned(),
                "--json".into(),
            ],
            stage,
            self.env.clone(),
            crate::timeouts::WRITE_TIMEOUT,
        )
    }
}
pub async fn detect(paths: &AppPaths, executor: &dyn ProcessExecutor) -> (Status, Option<Runtime>) {
    let mut status = Status {
        available: false,
        path: None,
        version: None,
        error: None,
        install_command: INSTALL_COMMAND.into(),
        instructions_url: INSTRUCTIONS_URL.into(),
    };
    let mut dirs = vec![paths.home().join(".local/bin")];
    #[cfg(not(windows))]
    {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        dirs.push(paths.home().join("scoop").join("shims"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    let names: &[&str] = if cfg!(windows) {
        &["skillhub.exe", "skillhub.cmd", "skillhub"]
    } else {
        &["skillhub"]
    };
    let Some(program) = dirs
        .iter()
        .flat_map(|p| names.iter().map(move |name| p.join(name)))
        .find(|p| p.is_absolute() && p.is_file() && is_executable(p))
    else {
        status.error = Some(AppError::marketplace_cli_unavailable(
            tr!("marketplace.runtime.skillhub_missing"),
        ));
        return (status, None);
    };
    status.path = Some(program.to_string_lossy().into_owned());
    let mut env = crate::env::child_env::build_child_env(crate::env::child_env::ChildEnvParams {
        home: paths.home(),
        node_dir: program.parent(),
        git_dir: None,
        parent: &BTreeMap::new(),
    });
    for (k, v) in [
        ("SKILLHUB_HOST", "https://api.skillhub.cn"),
        ("SKILLHUB_API_BASE", "https://api.skillhub.cn"),
        ("SKILLHUB_SKIP_SELF_UPGRADE", "true"),
        ("SKILLHUB_SKIP_WORKSPACE_SKILLS", "true"),
        ("SKILLHUB_CALLER", "none"),
    ] {
        env.insert(k.into(), v.into());
    }
    let runtime = Runtime { program, env };
    for args in [vec!["--version"], vec!["install", "--help"]] {
        let mut spec = CommandSpec::new(
            &runtime.program,
            args.iter().map(|s| s.to_string()).collect(),
            paths.home(),
            runtime.env.clone(),
            Duration::from_secs(10),
        );
        spec.cli_context = Some(crate::cli::commands::CliCommandContext::background(
            "environment",
            Some("skillhub".into()),
        ));
        match executor.run(spec, CancelToken::new()).await {
            Ok(output) if output.success() => {
                if args[0] == "--version" {
                    let v = output.stdout.trim();
                    status.version = Some(v.into());
                    let parsed = v
                        .split_whitespace()
                        .last()
                        .and_then(|s| semver::Version::parse(s).ok());
                    if parsed.is_none_or(|v| v < semver::Version::new(2026, 8, 5)) {
                        status.error = Some(AppError::marketplace_cli_unavailable(
                            tr!("marketplace.runtime.skillhub_version_required"),
                        ));
                        return (status, None);
                    }
                } else if !["--namespace", "--json", "--dir"]
                    .iter()
                    .all(|s| output.stdout.contains(s))
                {
                    status.error = Some(AppError::marketplace_cli_unavailable(
                        tr!("marketplace.runtime.cli_args_missing"),
                    ));
                    return (status, None);
                }
            }
            Ok(output) => {
                status.error = Some(AppError::marketplace_cli_unavailable(output.stderr.trim()));
                return (status, None);
            }
            Err(e) => {
                status.error = Some(AppError::marketplace_cli_unavailable(format!("{e:?}")));
                return (status, None);
            }
        }
    }
    status.available = true;
    (status, Some(runtime))
}
