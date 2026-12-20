//! Exercise the same host interface and coordinator as production. Only native
//! I/O and time are controlled; documents, backups and readback use real files.
mod configuration;
mod lifecycle;
mod runtime;

use super::{
    hosts::{External, HostRuntime, Hosts},
    *,
};
use crate::{
    cli::{CliRuntime, CliRuntimeProvider},
    error::AppError,
    native_plugins::{Context, ResolvedContext},
    paths::AppPaths,
    process::tokio_executor::TokioExecutor,
    projects::ProjectRegistry,
    scope::ScopeId,
    tasks::{InventoryConflictProvider, TaskManager, TaskManagerConfig},
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::Notify;

const OLD: &str =
    "# keep this comment\nmodel = 'keep'\n[mcp_servers.docs]\nurl = 'https://old.invalid/mcp'\n";
const NEW: &str =
    "# keep this comment\nmodel = 'keep'\n[mcp_servers.docs]\nurl = 'https://new.invalid/mcp'\n";

struct NoSkillRuntime;
#[async_trait::async_trait]
impl CliRuntimeProvider for NoSkillRuntime {
    async fn cli_runtime(&self) -> Result<CliRuntime, AppError> {
        panic!("Independent MCP must not invoke the Skills CLI")
    }
}

#[derive(Default)]
struct Gate {
    entered: Notify,
    released: Mutex<bool>,
    wake: Condvar,
}
impl Gate {
    fn block(&self) {
        self.entered.notify_one();
        let (_released, timeout) = self
            .wake
            .wait_timeout_while(
                self.released.lock().unwrap(),
                Duration::from_secs(10),
                |released| !*released,
            )
            .unwrap();
        assert!(!timeout.timed_out(), "test must release the native worker");
    }
    async fn entered(&self) {
        tokio::time::timeout(Duration::from_secs(10), self.entered.notified())
            .await
            .unwrap();
    }
    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.wake.notify_all();
    }
}

type BatchReply = Box<dyn Fn(&Value) -> Result<Value, String> + Send>;
type CommandReply =
    Box<dyn Fn(&Path, &[String], &AtomicBool) -> Result<(bool, String), String> + Send>;

struct Io {
    native: Mutex<Result<Value, String>>,
    reads: Mutex<VecDeque<Result<Value, String>>>,
    calls: Mutex<Vec<(String, Value)>>,
    batch: Mutex<BatchReply>,
    command: Mutex<CommandReply>,
    status: Mutex<Result<Value, String>>,
    gate: Mutex<Option<Arc<Gate>>>,
}
struct Environment {
    roots: Mutex<[Result<PathBuf, String>; 2]>,
    claude_override: AtomicBool,
    available: AtomicBool,
    discoveries: Mutex<VecDeque<Result<(), String>>>,
    discovered: Mutex<Vec<(Host, Option<PathBuf>)>>,
    io: Arc<Io>,
}
impl External for Environment {
    fn config_root(&self, host: Host, _: &AppPaths) -> Result<PathBuf, String> {
        self.roots.lock().unwrap()[usize::from(host == Host::Claude)].clone()
    }
    fn claude_config_overridden(&self) -> bool {
        self.claude_override.load(Ordering::SeqCst)
    }
    fn discover(
        &self,
        host: Host,
        paths: &AppPaths,
        project: Option<&Path>,
    ) -> Result<Box<dyn HostRuntime>, String> {
        self.discovered
            .lock()
            .unwrap()
            .push((host, project.map(Path::to_path_buf)));
        let next = self.discoveries.lock().unwrap().pop_front();
        next.unwrap_or_else(|| {
            if self.available.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err("CLI unavailable".into())
            }
        })?;
        Ok(Box::new(Session {
            root: self.config_root(host, paths)?,
            cwd: project.unwrap_or(paths.home()).into(),
            io: self.io.clone(),
        }))
    }
}
struct Session {
    root: PathBuf,
    cwd: PathBuf,
    io: Arc<Io>,
}
impl HostRuntime for Session {
    fn root(&self) -> &Path {
        &self.root
    }
    fn cwd(&self) -> &Path {
        &self.cwd
    }
    fn rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        self.io
            .calls
            .lock()
            .unwrap()
            .push((method.into(), params.clone()));
        match method {
            "config/read" => self
                .io
                .reads
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| self.io.native.lock().unwrap().clone()),
            "config/batchWrite" => (self.io.batch.lock().unwrap())(&params),
            _ => panic!("unexpected RPC {method}"),
        }
    }
    fn mcp_status(&self, name: &str, cancel: &AtomicBool) -> Result<Value, String> {
        self.io
            .calls
            .lock()
            .unwrap()
            .push(("mcp_status".into(), json!(name)));
        if let Some(gate) = self.io.gate.lock().unwrap().clone() {
            gate.block();
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("native cancelled".into());
        }
        self.io.status.lock().unwrap().clone()
    }
    fn run_mcp(&self, args: &[String], cancel: &AtomicBool) -> Result<(bool, String), String> {
        self.io
            .calls
            .lock()
            .unwrap()
            .push(("run_mcp".into(), json!(args)));
        (self.io.command.lock().unwrap())(&self.root, args, cancel)
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    paths: AppPaths,
    project_root: PathBuf,
    projects: Arc<ProjectRegistry>,
    project: Context,
    tasks: TaskManager,
    service: Service,
    hosts: Hosts,
    env: Arc<Environment>,
    now: Arc<AtomicU64>,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path().join("home"), dir.path().join("app"));
        paths.ensure_dirs().unwrap();
        let project_root = dir.path().join("project");
        fs::create_dir_all(&project_root).unwrap();
        let projects = Arc::new(ProjectRegistry::new(paths.clone()));
        let entry = projects.add(project_root.to_str().unwrap()).unwrap();
        let project_root = entry.project.root;
        let project = Context {
            scope: ScopeId::project(entry.project.id),
            layer: Layer::Project,
        };
        let tasks = TaskManager::with_projects(
            Arc::new(NoSkillRuntime),
            Arc::new(TokioExecutor),
            Arc::new(InventoryConflictProvider::new(paths.clone())),
            paths.clone(),
            projects.clone(),
            TaskManagerConfig::default(),
        );
        let env = Arc::new(Environment {
            roots: Mutex::new([
                Ok(paths.home().join(".codex")),
                Ok(paths.home().join(".claude")),
            ]),
            claude_override: AtomicBool::new(false),
            available: AtomicBool::new(true),
            discoveries: Mutex::new(VecDeque::new()),
            discovered: Mutex::new(vec![]),
            io: Arc::new(Io {
                native: Mutex::new(Ok(
                    json!({"config":{},"layers":[{"name":{"type":"user","file":paths.home().join(".codex/config.toml")},"version":"v1","config":{}}]}),
                )),
                reads: Mutex::new(VecDeque::new()),
                calls: Mutex::new(vec![]),
                batch: Mutex::new(Box::new(|_| panic!("unexpected official write"))),
                command: Mutex::new(Box::new(|_, _, _| panic!("unexpected MCP command"))),
                status: Mutex::new(Ok(
                    json!({"data":[{"name":"docs","runtimeStatus":"connected","authStatus":"authorized","tools":{"lookup":{}}}]}),
                )),
                gate: Mutex::new(None),
            }),
        });
        let now = Arc::new(AtomicU64::new(1_000_000));
        let clock = now.clone();
        let service = Service::with_hosts(
            paths.clone(),
            projects.clone(),
            tasks.clone(),
            Hosts::with_external(paths.clone(), env.clone()),
            Arc::new(move || clock.load(Ordering::SeqCst)),
        );
        let hosts = Hosts::with_external(paths.clone(), env.clone());
        Self {
            _dir: dir,
            paths,
            project_root,
            projects,
            project,
            tasks,
            service,
            hosts,
            env,
            now,
        }
    }
    fn user(&self, host: Host) -> PathBuf {
        match host {
            Host::Codex => self.paths.home().join(".codex").join("config.toml"),
            Host::Claude => self.paths.home().join(".claude.json"),
        }
    }
    fn write(&self, path: &Path, bytes: impl AsRef<[u8]>) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fn native(&self, servers: Value) {
        *self.env.io.native.lock().unwrap() = Ok(
            json!({"config":{"mcp_servers":servers},"layers":[{"name":{"type":"user","file":self.user(Host::Codex)},"version":"v1","config":{"mcp_servers":servers}}]}),
        );
    }
    fn calls(&self, method: &str) -> Vec<Value> {
        self.env
            .io
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, _)| m == method)
            .map(|(_, v)| v.clone())
            .collect()
    }
    async fn preview(&self, host: Host, context: &Context, changes: Vec<Change>) -> Preview {
        let page = self.service.read(host, context.clone()).await.unwrap();
        self.service
            .prepare(Request {
                host,
                context: context.clone(),
                fingerprint: page.snapshot.fingerprint,
                changes,
            })
            .await
            .unwrap()
    }
    async fn save(&self, host: Host, context: &Context, changes: Vec<Change>) -> Outcome {
        let preview = self.preview(host, context, changes).await;
        self.service.execute(preview.token).await.unwrap()
    }
    fn record_path(&self, host: Host) -> PathBuf {
        self.paths
            .runtime_dir()
            .join(format!("mcp-{}.json", host.command()))
    }
    fn record(&self, host: Host) -> Value {
        serde_json::from_slice(&fs::read(self.record_path(host)).unwrap()).unwrap()
    }
    async fn action(
        &self,
        host: Host,
        context: &Context,
        action: RuntimeAction,
    ) -> Result<RuntimeResult, String> {
        let page = self.service.read(host, context.clone()).await.unwrap();
        self.service
            .runtime_action(
                host,
                context.clone(),
                "docs".into(),
                page.snapshot.fingerprint,
                action,
            )
            .await
    }
    async fn idle(&self) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while self.tasks.active_mutation().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
}

fn update() -> Change {
    Change::put(
        "docs",
        Layer::User,
        json!({"url":"https://new.invalid/mcp"}),
        true,
    )
}
fn error<T>(result: Result<T, String>) -> String {
    result.err().expect("expected error")
}
