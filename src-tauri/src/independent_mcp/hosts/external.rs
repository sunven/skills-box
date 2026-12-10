//! Only host/environment I/O varies here; configuration policy stays in hosts.
use super::super::Host;
use crate::{native_plugins::transport::Runtime, paths::AppPaths};
use crate::tr;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(in crate::independent_mcp) trait External: Send + Sync {
    fn config_root(&self, host: Host, paths: &AppPaths) -> Result<PathBuf, String>;
    fn claude_config_overridden(&self) -> bool;
    fn discover(
        &self,
        host: Host,
        paths: &AppPaths,
        project: Option<&Path>,
    ) -> Result<Box<dyn HostRuntime>, String>;
}

pub(in crate::independent_mcp) trait HostRuntime: Send {
    fn root(&self) -> &Path;
    fn cwd(&self) -> &Path;
    fn rpc(&self, method: &str, params: Value) -> Result<Value, String>;
    fn mcp_status(&self, name: &str, cancel: &AtomicBool) -> Result<Value, String>;
    fn run_mcp(&self, args: &[String], cancel: &AtomicBool) -> Result<(bool, String), String>;
}

pub(super) struct Native;
impl External for Native {
    fn config_root(&self, host: Host, paths: &AppPaths) -> Result<PathBuf, String> {
        config_root(host, paths)
    }

    fn claude_config_overridden(&self) -> bool {
        std::env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|s| !s.is_empty())
            .is_some()
    }

    fn discover(
        &self,
        host: Host,
        paths: &AppPaths,
        project: Option<&Path>,
    ) -> Result<Box<dyn HostRuntime>, String> {
        let mut runtime = Runtime::discover(host, paths)?;
        if let Some(root) = project {
            runtime.cwd = root.into();
        }
        Ok(Box::new(runtime))
    }
}

impl HostRuntime for Runtime {
    fn root(&self) -> &Path {
        &self.root
    }
    fn cwd(&self) -> &Path {
        &self.cwd
    }
    fn rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        Runtime::rpc(self, method, params)
    }
    fn mcp_status(&self, name: &str, cancel: &AtomicBool) -> Result<Value, String> {
        Runtime::mcp_status(self, name, cancel)
    }
    fn run_mcp(&self, args: &[String], cancel: &AtomicBool) -> Result<(bool, String), String> {
        Runtime::run_mcp(self, args, cancel)
    }
}

pub fn config_root(host: Host, paths: &AppPaths) -> Result<PathBuf, String> {
    let (key, default) = if host == Host::Codex {
        ("CODEX_HOME", ".codex")
    } else {
        ("CLAUDE_CONFIG_DIR", ".claude")
    };
    let root = std::env::var_os(key)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.home().join(default));
    if !root.is_absolute() {
        return Err(tr!("mcp.external.absolute_path_required", key = key));
    }
    match fs::canonicalize(&root) {
        Ok(path) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(root),
        Err(e) => Err(tr!("mcp.external.config_dir_unreachable", error = e)),
    }
}
