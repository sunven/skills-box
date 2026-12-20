//! Native processes are owned by the worker until reaped. Writes have no UI timeout or cancellation.
use super::model::Host;
use crate::tr;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Runtime {
    pub host: Host,
    pub home: PathBuf,
    pub root: PathBuf,
    pub executable: PathBuf,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub isolated: bool,
}
pub struct Output {
    pub success: bool,
    pub value: Option<Value>,
    pub diagnostic: String,
}
impl Runtime {
    pub fn discover(host: Host, paths: &crate::paths::AppPaths) -> Result<Self, String> {
        let home = paths.home().to_path_buf();
        let root = host.resolve_config_root(paths)?;
        let mut dirs: Vec<PathBuf> =
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|p| p.is_absolute())
                .collect();
        dirs.extend([
            home.join(".local/bin"),
            home.join(".npm-global/bin"),
            home.join(".volta/bin"),
        ]);
        #[cfg(not(windows))]
        dirs.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
        ]);
        #[cfg(windows)]
        {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                dirs.push(PathBuf::from(appdata).join("npm"));
            }
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                let local = PathBuf::from(local);
                dirs.push(local.join("Volta").join("bin"));
                dirs.push(local.join("Programs").join("claude-code"));
            }
            dirs.push(home.join("scoop").join("shims"));
        }
        #[allow(unused_mut)]
        let mut executable = find_host_executable(&dirs, host.command());
        #[cfg(unix)]
        if executable.is_none() {
            let shell = crate::env::login_shell_from(std::env::var("SHELL").ok().as_deref());
            dirs.extend(read_login_shell_paths(
                &shell,
                crate::timeouts::PROBE_TIMEOUT,
            )?);
            executable = find_host_executable(&dirs, host.command());
        }
        let executable = executable
            .ok_or_else(|| tr!("transport.cli_not_found", command = host.command()))?;
        let executable = crate::fsutil::canonicalize(&executable)
            .map_err(|e| tr!("transport.cli_path_resolve_failed", error = e))?;
        let mut env = BTreeMap::new();
        // Host CLIs must never inherit the app's environment: it carries the
        // saved GitHub token, the SSH agent socket, proxies and NODE_OPTIONS.
        // Forward only identity and locale so they find files and render text.
        for key in ["USER", "LOGNAME", "TMPDIR", "LANG", "LC_ALL", "LC_CTYPE"] {
            if let Some(value) = std::env::var(key).ok().filter(|v| !v.trim().is_empty()) {
                env.insert(key.to_string(), value);
            }
        }
        #[cfg(windows)]
        for key in [
            "SYSTEMROOT",
            "WINDIR",
            "COMSPEC",
            "PATHEXT",
            "SYSTEMDRIVE",
            "TEMP",
            "TMP",
            "LOCALAPPDATA",
            "APPDATA",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "COMMONPROGRAMFILES",
            "PROGRAMDATA",
            "OS",
            "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS",
            "USERNAME",
        ] {
            if let Some(value) = std::env::var(key).ok().filter(|v| !v.trim().is_empty()) {
                env.insert(key.to_string(), value);
            }
        }
        env.insert(
            "PATH".into(),
            std::env::join_paths(dirs)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into(),
        );
        let cwd = if cfg!(windows) {
            let cli_cwd = paths.cli_cwd();
            if cli_cwd.is_dir() {
                cli_cwd
            } else {
                home.clone()
            }
        } else {
            PathBuf::from("/")
        };
        Ok(Self {
            host,
            home,
            root,
            executable,
            cwd,
            env,
            isolated: false,
        })
    }
    fn command(&self, args: &[String]) -> Command {
        let mut c = Command::new(&self.executable);
        // Always clear. `isolated` only controls the extra hardening the
        // compatibility probe adds; it must not decide whether the app's own
        // environment reaches the host CLI.
        c.env_clear();
        c.args(args)
            .current_dir(&self.cwd)
            .envs(&self.env)
            .env("HOME", &self.home)
            .env("PWD", &self.cwd)
            .env(
                if self.host == Host::Codex {
                    "CODEX_HOME"
                } else {
                    "CLAUDE_CONFIG_DIR"
                },
                &self.root,
            )
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .env("DISABLE_AUTOUPDATER", "1")
            .stdin(Stdio::null());
        #[cfg(windows)]
        {
            c.env("USERPROFILE", &self.home);
        }
        if self.host == Host::Claude
            && !self.isolated
            && same_path(&self.root, &self.home.join(".claude"))
            && std::env::var_os("CLAUDE_CONFIG_DIR")
                .filter(|s| !s.is_empty())
                .is_none()
        {
            c.env_remove("CLAUDE_CONFIG_DIR");
        }
        c
    }
    pub fn run(&self, args: &[String], write: bool) -> Result<Output, String> {
        let mut p = Process::start(self.command(args), false)?;
        let start = Instant::now();
        let success = loop {
            if let Some(s) = p.child.try_wait().map_err(|e| e.to_string())? {
                break s.success();
            }
            if !write && start.elapsed() > Duration::from_secs(30) {
                let _ = p.child.kill();
                let _ = p.child.wait();
                return Err(tr!("transport.read_timeout").into());
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let stdout = read(&mut p.stdout)?;
        let stderr = read(&mut p.stderr)?;
        let value = serde_json::from_str(&stdout).ok().or_else(|| {
            stdout
                .lines()
                .rev()
                .find_map(|s| serde_json::from_str(s).ok())
        });
        Ok(Output {
            success,
            value,
            diagnostic: diagnostic(&format!("{stdout}\n{stderr}")),
        })
    }
    pub fn json(&self, args: &[&str]) -> Result<Value, String> {
        let out = self.run(
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            false,
        )?;
        if !out.success {
            return Err(out.diagnostic);
        }
        out.value
            .ok_or(tr!("transport.unknown_format").into())
    }
    pub fn version(&self) -> Result<String, String> {
        let out = self.run(&["--version".into()], false)?;
        if !out.success {
            return Err(out.diagnostic);
        }
        out.diagnostic
            .split_whitespace()
            .find(|s| semver::Version::parse(s).is_ok())
            .map(str::to_string)
            .ok_or(tr!("transport.version_unrecognized").into())
    }
    pub fn rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        let mut p = Process::start(self.command(&["app-server".into()]), true)?;
        let mut writing = false;
        let result = (|| {
            p.request(
                1,
                "initialize",
                json!({"clientInfo":{"name":"skills_box","version":env!("CARGO_PKG_VERSION")}}),
                false,
            )?;
            p.send(json!({"method":"initialized"}))?;
            writing = matches!(method, "config/value/write" | "config/batchWrite");
            p.request(2, method, params, writing)
        })();
        // No thread is started. Once the response arrives the config write has ended.
        // Close the protocol, then reap the idle server, never a pending writer.
        p.child.stdin.take();
        if !writing {
            let _ = p.child.kill();
        }
        let _ = p.child.wait();
        result
    }
    pub fn mcp_status(&self, name: &str, cancel: &AtomicBool) -> Result<Value, String> {
        #[allow(unused_mut)]
        let mut command = self.command(&["app-server".into()]);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut process = Process::start(command, true)?;
        let result = (|| {
            process.request_control(
                1,
                "initialize",
                json!({"clientInfo":{"name":"skills_box","version":env!("CARGO_PKG_VERSION")}}),
                false,
                Some(cancel),
            )?;
            process.send(json!({"method":"initialized"}))?;
            let thread = process.request_control(
                2,
                "thread/start",
                json!({"cwd":self.cwd, "ephemeral":true, "approvalPolicy":"never"}),
                false,
                Some(cancel),
            )?;
            let id = thread["thread"]["id"]
                .as_str()
                .ok_or(tr!("transport.no_detection_context"))?;
            process.request_control(
                3,
                "mcpServerStatus/list",
                json!({"serverName":name,"threadId":id,"limit":100}),
                false,
                Some(cancel),
            )
        })();
        process.stop_group();
        result
    }

    /// MCP checks and interactive authorization are explicitly cancellable.
    /// The caller keeps the mutation guard until this child is reaped.
    pub fn run_mcp(&self, args: &[String], cancel: &AtomicBool) -> Result<(bool, String), String> {
        #[allow(unused_mut)]
        let mut command = self.command(args);
        if self.host == Host::Claude && args.iter().any(|arg| arg == "login") {
            return run_mcp_terminal(command, cancel);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut process = Process::start(command, false)?;
        let started = Instant::now();
        let result = (|| {
            loop {
                if let Some(status) = process.child.try_wait().map_err(|e| e.to_string())? {
                    return Ok((status.success(), read(&mut process.stdout)?));
                }
                if cancel.load(Ordering::Relaxed) {
                    return Err(tr!("transport.cancelled").into());
                }
                if started.elapsed() > Duration::from_secs(300) {
                    return Err(tr!("transport.host_wait_timeout").into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        })();
        process.stop_group();
        result
    }
}
/// Claude's native OAuth command requires a TTY even when browser callbacks are
/// used. The terminal is private to this worker and reaped before releasing it.
#[cfg(unix)]
fn run_mcp_terminal(mut command: Command, cancel: &AtomicBool) -> Result<(bool, String), String> {
    use std::os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    };
    let mut master_fd = -1;
    let mut slave_fd = -1;
    // SAFETY: openpty initializes two owned descriptors on success.
    if unsafe {
        libc::openpty(
            &mut master_fd,
            &mut slave_fd,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } != 0
    {
        return Err(tr!("transport.terminal_creation_failed").into());
    }
    let mut master = unsafe { fs::File::from_raw_fd(master_fd) };
    let slave = unsafe { fs::File::from_raw_fd(slave_fd) };
    // Nonblocking reads allow cancellation while the host waits for OAuth.
    unsafe {
        libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        libc::fcntl(master.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
    }
    command
        .stdin(slave.try_clone().map_err(|e| e.to_string())?)
        .stdout(slave.try_clone().map_err(|e| e.to_string())?)
        .stderr(slave)
        .env("TERM", "xterm-256color");
    // SAFETY: only async-signal-safe system calls execute after fork.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = command.spawn().map_err(|e| e.to_string())?;
    let mut terminal = TerminalChild(child);
    let start = Instant::now();
    let mut output = Vec::new();
    loop {
        let mut bytes = [0u8; 8192];
        if let Ok(length) = master.read(&mut bytes) {
            if output.len() < 4 * 1024 * 1024 {
                output.extend_from_slice(&bytes[..length]);
            }
        }
        if let Some(status) = terminal.0.try_wait().map_err(|e| e.to_string())? {
            return Ok((status.success(), String::from_utf8_lossy(&output).into()));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(tr!("transport.cancelled").into());
        }
        if start.elapsed() > Duration::from_secs(300) {
            return Err(tr!("transport.auth_wait_timeout").into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
struct TerminalChild(Child);

#[cfg(unix)]
impl Drop for TerminalChild {
    fn drop(&mut self) {
        // The child has its own session and process group.
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(not(unix))]
fn run_mcp_terminal(command: Command, cancel: &AtomicBool) -> Result<(bool, String), String> {
    let mut process = Process::start(command, false)?;
    let start = Instant::now();
    let result = (|| {
        loop {
            if let Some(status) = process.child.try_wait().map_err(|e| e.to_string())? {
                let stdout = read(&mut process.stdout)?;
                let stderr = read(&mut process.stderr)?;
                let combined = if stderr.is_empty() {
                    stdout
                } else if stdout.is_empty() {
                    stderr
                } else {
                    format!("{stdout}\n{stderr}")
                };
                return Ok((status.success(), combined));
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(tr!("transport.cancelled").into());
            }
            if start.elapsed() > Duration::from_secs(300) {
                return Err(tr!("transport.auth_wait_timeout").into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    })();
    process.stop_group();
    result
}

fn find_host_executable(dirs: &[PathBuf], command: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let candidates = [
            format!("{command}.exe"),
            format!("{command}.cmd"),
            format!("{command}.bat"),
            command.to_string(),
        ];
        dirs.iter()
            .flat_map(|dir| candidates.iter().map(move |name| dir.join(name)))
            .find(|p| executable_file(p))
    }
    #[cfg(not(windows))]
    {
        dirs.iter()
            .map(|p| p.join(command))
            .find(|p| executable_file(p))
    }
}

#[cfg(unix)]
fn read_login_shell_paths(shell: &Path, timeout: Duration) -> Result<Vec<PathBuf>, String> {
    let mut command = Command::new(shell);
    command
        .args(["-ilc", "printf '\\n__SKILLS_BOX_PATH__%s\\n' \"$PATH\""])
        .current_dir("/")
        .stdin(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    // Regular files give bounded reads without waiting for descendants' pipe EOF.
    let mut process = Process::start(command, false)?;
    let start = Instant::now();
    let result = (|| {
        loop {
            if process
                .child
                .try_wait()
                .map_err(|e| e.to_string())?
                .is_some()
            {
                return Ok(());
            }
            if start.elapsed() >= timeout {
                return Err(tr!("transport.login_shell_probe_timeout").to_string());
            }
            std::thread::sleep(
                Duration::from_millis(20).min(timeout.saturating_sub(start.elapsed())),
            );
        }
    })();
    // Only the read-only probe gets stopped; native writers retain their lifecycle.
    #[cfg(unix)]
    unsafe {
        // The child started its own process group; a negative PID targets that group.
        libc::kill(-(process.child.id() as i32), libc::SIGKILL);
    }
    let _ = process.child.kill();
    let _ = process.child.wait();
    result?;
    Ok(read(&mut process.stdout)?
        .lines()
        .filter_map(|line| line.strip_prefix("__SKILLS_BOX_PATH__"))
        .flat_map(std::env::split_paths)
        .filter(|p| p.is_absolute())
        .collect())
}
fn executable_file(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}
struct Process {
    child: Child,
    stdout: fs::File,
    stderr: fs::File,
    #[cfg(windows)]
    job: Option<crate::process::win_job::JobHandle>,
}
impl Process {
    fn start(mut command: Command, input: bool) -> Result<Self, String> {
        let stdout = tempfile::tempfile().map_err(|e| e.to_string())?;
        let stderr = tempfile::tempfile().map_err(|e| e.to_string())?;
        command
            .stdout(stdout.try_clone().map_err(|e| e.to_string())?)
            .stderr(stderr.try_clone().map_err(|e| e.to_string())?);
        if input {
            command.stdin(Stdio::piped());
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(windows)]
        let job = crate::process::win_job::JobHandle::new().ok();
        let child = command
            .spawn()
            .map_err(|e| tr!("transport.cli_run_failed", error = e))?;
        #[cfg(windows)]
        if let Some(job) = &job {
            let _ = job.assign_pid(child.id());
        }
        Ok(Self {
            child,
            stdout,
            stderr,
            #[cfg(windows)]
            job,
        })
    }
    fn send(&mut self, v: Value) -> Result<(), String> {
        let input = self.child.stdin.as_mut().ok_or(tr!("transport.protocol_disconnected"))?;
        writeln!(input, "{v}")
            .and_then(|_| input.flush())
            .map_err(|e| e.to_string())
    }
    fn stop_group(&mut self) {
        self.child.stdin.take();
        #[cfg(unix)]
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.terminate();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    fn request(
        &mut self,
        id: u64,
        method: &str,
        params: Value,
        write: bool,
    ) -> Result<Value, String> {
        self.request_control(id, method, params, write, None)
    }
    fn request_control(
        &mut self,
        id: u64,
        method: &str,
        params: Value,
        write: bool,
        cancel: Option<&AtomicBool>,
    ) -> Result<Value, String> {
        self.send(json!({"id":id,"method":method,"params":params}))?;
        let start = Instant::now();
        loop {
            for line in read(&mut self.stdout)?.lines() {
                if let Ok(v) = serde_json::from_str::<Value>(line) {
                    if v["id"] == id {
                        if let Some(result) = v.get("result") {
                            return Ok(result.clone());
                        }
                        if let Some(error) = v.get("error") {
                            return Err(diagnostic(&error.to_string()));
                        }
                    }
                }
            }
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err(tr!("transport.protocol_ended_abnormally").into());
            }
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(tr!("transport.operation_cancelled").into());
            }
            if !write && start.elapsed() > Duration::from_secs(30) {
                return Err(tr!("transport.config_read_timeout").into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        // Retain ownership even on unexpected I/O errors.
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
fn read(f: &mut fs::File) -> Result<String, String> {
    f.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    f.take(4 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into())
}
pub fn redact_urls(s: &str) -> String {
    // URLs also occur inside JSON and quoted native diagnostics.
    let mut rest = s;
    let mut result = String::new();
    while let Some(start) = ["https://", "http://", "ssh://", "ws://", "wss://"]
        .iter()
        .filter_map(|scheme| rest.find(scheme))
        .min()
    {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\'))
            .unwrap_or(rest.len());
        let candidate = &rest[..end];
        if let Ok(mut url) = reqwest::Url::parse(candidate) {
            if url.scheme() != "ssh" {
                let _ = url.set_username("");
            }
            let _ = url.set_password(None);
            url.set_query(None);
            url.set_fragment(None);
            result.push_str(url.as_str());
        } else {
            result.push_str(&tr!("transport.source_url_hidden"));
        }
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}
pub fn diagnostic(s: &str) -> String {
    redact_urls(s)
        .split_whitespace()
        .map(|word| {
            if word.to_lowercase().contains("token=") || word.to_lowercase().contains("api_key=") {
                return tr!("transport.hidden").into();
            }
            word.to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1800)
        .collect()
}
pub fn same_path(a: &Path, b: &Path) -> bool {
    fs::canonicalize(a).unwrap_or_else(|_| a.into())
        == fs::canonicalize(b).unwrap_or_else(|_| b.into())
}

#[cfg(test)]
mod tests {
    #![cfg(unix)]

    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn shell_with_background_writer(exit_early: bool) -> (tempfile::TempDir, PathBuf) {
        let fixture = tempfile::tempdir().unwrap();
        let shell = fixture.path().join("probe-shell");
        let mut script = String::from(
            "#!/bin/sh\n(/bin/sleep 2; printf leaked > \"${0%/*}/survived\") &\nprintf ready > \"${0%/*}/started\"\nprintf '__SKILLS_BOX_PATH__/custom/bin:relative:/usr/bin\\n'\n",
        );
        script.push_str(if exit_early { "exit 0\n" } else { "wait\n" });
        fs::write(&shell, script).unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o700)).unwrap();
        (fixture, shell)
    }

    #[test]
    fn login_probe_does_not_wait_for_background_stdout_after_shell_exit() {
        let (fixture, shell) = shell_with_background_writer(true);
        let started = Instant::now();
        let dirs = read_login_shell_paths(&shell, Duration::from_secs(1)).unwrap();
        assert_eq!(
            dirs,
            vec![PathBuf::from("/custom/bin"), PathBuf::from("/usr/bin")]
        );
        assert!(started.elapsed() < Duration::from_millis(1500));
        assert!(fixture.path().join("started").exists());
        std::thread::sleep(Duration::from_millis(2100));
        assert!(
            !fixture.path().join("survived").exists(),
            "probe descendants must be stopped"
        );
    }

    #[test]
    fn login_probe_timeout_stops_the_shell_and_background_writer() {
        let (fixture, shell) = shell_with_background_writer(false);
        let started = Instant::now();
        let error = read_login_shell_paths(&shell, Duration::from_secs(1)).unwrap_err();
        assert!(error.contains("超时"));
        assert!(started.elapsed() < Duration::from_millis(1500));
        assert!(fixture.path().join("started").exists());
        std::thread::sleep(Duration::from_millis(2100));
        assert!(
            !fixture.path().join("survived").exists(),
            "timed-out descendants must be stopped"
        );
    }
}
