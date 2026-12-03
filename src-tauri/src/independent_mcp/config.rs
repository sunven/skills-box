use super::{Host, Layer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Configuration {
    pub host: Host,
    pub user_file: PathBuf,
    pub project_root: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub name: String,
    pub layer: Layer,
    pub definition: Option<Value>,
    #[serde(default)]
    pub replace: bool,
    #[serde(default)]
    pub enabled: Option<bool>,
}
impl Change {
    pub fn put(name: &str, layer: Layer, definition: Value, replace: bool) -> Self {
        Self {
            name: name.into(),
            layer,
            definition: Some(definition),
            replace,
            enabled: None,
        }
    }
    pub fn remove(name: &str, layer: Layer) -> Self {
        Self {
            name: name.into(),
            layer,
            definition: None,
            replace: false,
            enabled: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub source_id: String,
    pub name: String,
    pub layer: Layer,
    pub path: String,
    pub definition: Value,
    pub enabled: Option<bool>,
    pub effective: Option<bool>,
    pub effective_definition: Option<Value>,
    pub read_only_reason: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub entries: Vec<Entry>,
    pub fingerprint: String,
    pub warnings: Vec<String>,
}
#[derive(Clone)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub before: Snapshot,
    pub after: Snapshot,
    pub(crate) writes: Vec<(PathBuf, Option<Vec<u8>>, Vec<u8>)>,
}

impl Configuration {
    pub fn new(host: Host, user_file: PathBuf, project_root: Option<PathBuf>) -> Self {
        Self {
            host,
            user_file,
            project_root,
        }
    }
    fn files(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.user_file.clone()];
        if let Some(root) = &self.project_root {
            paths.push(root.join(if self.host == Host::Claude {
                ".mcp.json"
            } else {
                ".codex/config.toml"
            }));
        }
        paths
    }
    fn documents(&self) -> Result<BTreeMap<PathBuf, Option<Vec<u8>>>, String> {
        self.files()
            .into_iter()
            .map(|p| read_bytes(&p).map(|bytes| (p, bytes)))
            .collect()
    }
    fn validate_write_paths(&self) -> Result<(), String> {
        for path in self.files() {
            if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(format!(
                    "配置文件是符号链接，请直接管理其目标文件：{}",
                    path.display()
                ));
            }
            if let Some(root) = &self.project_root {
                if path != self.user_file {
                    if let Some(parent) = path.parent().filter(|p| p.exists()) {
                        let resolved = fs::canonicalize(parent).map_err(|e| e.to_string())?;
                        let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
                        if !resolved.starts_with(root) {
                            return Err("项目配置目录指向项目根之外，请核对该路径。".into());
                        }
                    }
                }
            }
        }
        Ok(())
    }
    pub fn read(&self) -> Result<Snapshot, String> {
        self.snapshot(&self.documents()?)
    }
    fn snapshot(&self, files: &BTreeMap<PathBuf, Option<Vec<u8>>>) -> Result<Snapshot, String> {
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        let mut layers = vec![Layer::User];
        if self.project_root.is_some() {
            layers.push(Layer::Project);
            if self.host == Host::Claude {
                layers.push(Layer::Local);
            }
        }
        for layer in layers {
            let (path, keys) = self.location(layer)?;
            let document = self.parse(files.get(&path).and_then(Option::as_deref))?;
            if at(&document, &keys).is_some_and(|v| !v.is_object()) {
                return Err(format!("MCP 配置结构无效：{}", path.display()));
            }
            if let Some(servers) = at(&document, &keys).and_then(Value::as_object) {
                for (name, definition) in servers {
                    entries.push(Entry {
                        source_id: format!("{}:{}", layer.label(), path.display()),
                        name: name.clone(),
                        layer,
                        path: path.to_string_lossy().into(),
                        definition: definition.clone(),
                        enabled: definition
                            .get("enabled")
                            .and_then(Value::as_bool)
                            .or(Some(true)),
                        effective: Some(true),
                        effective_definition: None,
                        read_only_reason: None,
                    });
                }
            }
        }
        let last: BTreeMap<String, usize> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name.clone(), i))
            .collect();
        for (i, entry) in entries.iter_mut().enumerate() {
            entry.effective = Some(last.get(&entry.name) == Some(&i));
        }
        if self.host == Host::Claude {
            if let Some(root) = &self.project_root {
                let user = parse_json(files.get(&self.user_file).and_then(Option::as_deref))?;
                if let Some(projects) = user["projects"].as_object() {
                    for (path, project) in projects {
                        if path != root.to_string_lossy().as_ref() {
                            if let Some(servers) =
                                project["mcpServers"].as_object().filter(|s| !s.is_empty())
                            {
                                warnings.push(format!("其他路径的项目个人 MCP 仍保存在 {} · {}：{}。项目重新定位不会迁移这些配置。", self.user_file.display(), path, servers.keys().cloned().collect::<Vec<_>>().join("、")));
                            }
                        }
                    }
                }
                let disabled =
                    user["projects"][root.to_string_lossy().as_ref()]["disabledMcpServers"]
                        .as_array();
                for entry in &mut entries {
                    entry.enabled = Some(!disabled.is_some_and(|names| {
                        names.iter().any(|n| n.as_str() == Some(&entry.name))
                    }));
                }
            }
        }
        Ok(Snapshot {
            entries,
            fingerprint: fingerprint(files),
            warnings,
        })
    }
    /// Native layers are ordered by precedence. Keep editable file identities and
    /// expose other loaded sources without guessing which local file owns them.
    pub fn reconcile_native(&self, snapshot: &mut Snapshot, native: &Value) {
        use crate::native_plugins::transport::same_path;
        let Some(layers) = native["layers"].as_array() else {
            for entry in &mut snapshot.entries {
                entry.effective = None;
            }
            snapshot
                .warnings
                .push("宿主未返回配置层，生效来源未知。".into());
            return;
        };
        for entry in &mut snapshot.entries {
            entry.effective = Some(false);
        }
        let mut seen = std::collections::HashSet::new();
        for source in layers {
            let origin = &source["name"];
            let path = origin["file"].as_str().map(PathBuf::from).or_else(|| {
                origin["dotCodexFolder"]
                    .as_str()
                    .map(|p| PathBuf::from(p).join("config.toml"))
            });
            let Some(servers) = source["config"]["mcp_servers"].as_object() else {
                continue;
            };
            let skipped = source["disabledReason"].as_str();
            for (name, definition) in servers {
                let editable = path.as_ref().and_then(|path| {
                    snapshot.entries.iter().position(|e| {
                        e.name == *name
                            && same_path(Path::new(&e.path), path)
                            && origin["profile"].is_null()
                    })
                });
                let index = editable.unwrap_or_else(|| {
                    snapshot.entries.push(Entry {
                        source_id: origin.to_string(),
                        name: name.clone(),
                        layer: if origin["type"] == "project" {
                            Layer::Project
                        } else {
                            Layer::User
                        },
                        path: path
                            .as_ref()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_else(|| origin.to_string()),
                        definition: definition.clone(),
                        enabled: None,
                        effective: None,
                        effective_definition: None,
                        read_only_reason: Some(
                            "此项来自祖先目录、profile 或宿主管理配置，请在其来源管理。".into(),
                        ),
                    });
                    snapshot.entries.len() - 1
                });
                let effective = skipped.is_none()
                    && seen.insert(name.clone())
                    && native["config"]["mcp_servers"].get(name).is_some();
                let entry = &mut snapshot.entries[index];
                entry.effective = Some(effective);
                if effective {
                    let value = without_nulls(&native["config"]["mcp_servers"][name]);
                    entry.enabled = value["enabled"].as_bool().or(Some(true));
                    entry.effective_definition = Some(value);
                }
                if let Some(reason) = skipped {
                    snapshot
                        .warnings
                        .push(format!("{} 的来源未加载：{}", name, reason));
                }
            }
        }
    }
    fn location(&self, layer: Layer) -> Result<(PathBuf, Vec<String>), String> {
        if self.host == Host::Codex {
            let path = match layer {
                Layer::User => self.user_file.clone(),
                Layer::Project => self
                    .project_root
                    .as_ref()
                    .ok_or("请先选择项目。")?
                    .join(".codex/config.toml"),
                Layer::Local => return Err("Codex 未提供项目个人 MCP 配置层。".into()),
            };
            return Ok((path, vec!["mcp_servers".into()]));
        }
        match layer {
            Layer::User => Ok((self.user_file.clone(), vec!["mcpServers".into()])),
            Layer::Project => Ok((
                self.project_root
                    .as_ref()
                    .ok_or("请先选择项目。")?
                    .join(".mcp.json"),
                vec!["mcpServers".into()],
            )),
            Layer::Local => Ok((
                self.user_file.clone(),
                vec![
                    "projects".into(),
                    self.project_root
                        .as_ref()
                        .ok_or("请先选择项目。")?
                        .to_string_lossy()
                        .into(),
                    "mcpServers".into(),
                ],
            )),
        }
    }
    fn parse(&self, bytes: Option<&[u8]>) -> Result<Value, String> {
        if self.host == Host::Claude {
            return parse_json(bytes);
        }
        let text =
            std::str::from_utf8(bytes.unwrap_or_default()).map_err(|_| "配置不是 UTF-8。")?;
        toml_edit::de::from_str(text).map_err(|_| "配置 TOML 无法解析。".into())
    }
    pub fn prepare(&self, changes: Vec<Change>) -> Result<Plan, String> {
        self.validate_write_paths()?;
        if changes.is_empty() {
            return Err("请选择至少一项配置。".into());
        }
        if changes.len() > 100 {
            return Err("一次最多处理 100 项配置。".into());
        }
        let mut targets = std::collections::HashSet::new();
        for change in &changes {
            if !targets.insert((change.layer.native(), change.name.clone())) {
                return Err("同一配置层包含重复服务名，请调整名称。".into());
            }
        }
        let before_files = self.documents()?;
        let before = self.snapshot(&before_files)?;
        let mut after_files = before_files.clone();
        for change in &changes {
            if change.name.trim().is_empty()
                || change.name.len() > 200
                || change.name.chars().any(char::is_control)
            {
                return Err("MCP 名称不能为空或包含控制字符，长度最多 200。".into());
            }
            let (path, keys) = self.location(change.layer)?;
            let mut document = self.parse(after_files.get(&path).and_then(Option::as_deref))?;
            let original = document.clone();
            if self.host == Host::Claude && change.enabled.is_some() {
                if change.layer != Layer::Local {
                    return Err("Claude 启停写入项目个人配置，请选择项目。".into());
                }
                if !before.entries.iter().any(|e| e.name == change.name) {
                    return Err("未找到此 MCP，请重新读取。".into());
                }
                let project_key = self
                    .project_root
                    .as_ref()
                    .ok_or("请先选择项目。")?
                    .to_string_lossy()
                    .into_owned();
                let project = object_at(&mut document, &["projects".into(), project_key])?;
                let disabled = project
                    .entry("disabledMcpServers")
                    .or_insert(json!([]))
                    .as_array_mut()
                    .ok_or("项目禁用列表格式无效。")?;
                disabled.retain(|n| n.as_str() != Some(&change.name));
                if change.enabled == Some(false) {
                    disabled.push(json!(change.name));
                }
            } else {
                let servers = object_at(&mut document, &keys)?;
                if let Some(enabled) = change.enabled {
                    let definition = servers
                        .entry(change.name.clone())
                        .or_insert(json!({}))
                        .as_object_mut()
                        .ok_or("MCP 配置必须为对象。")?;
                    definition.insert("enabled".into(), json!(enabled));
                } else if let Some(definition) = &change.definition {
                    validate_host_definition(self.host, definition)?;
                    if servers.contains_key(&change.name) && !change.replace {
                        return Err(format!("{} 已存在，请选择替换或重命名。", change.name));
                    }
                    servers.insert(change.name.clone(), definition.clone());
                } else if servers.remove(&change.name).is_none() {
                    return Err(format!("{} 在此配置层不存在，请重新读取。", change.name));
                }
            }
            let bytes = self.encode(
                after_files.get(&path).and_then(Option::as_deref),
                &original,
                &document,
            )?;
            after_files.insert(path, Some(bytes));
        }
        let after = self.snapshot(&after_files)?;
        if self.host == Host::Codex && self.project_root.is_some() {
            for change in &changes {
                let inherited = after
                    .entries
                    .iter()
                    .find(|e| e.name == change.name && e.layer == Layer::User);
                let project = after
                    .entries
                    .iter()
                    .find(|e| e.name == change.name && e.layer == Layer::Project);
                if let (Some(inherited), Some(project)) = (inherited, project) {
                    if (inherited.definition.get("command").is_some()
                        && project.definition.get("url").is_some())
                        || (inherited.definition.get("url").is_some()
                            && project.definition.get("command").is_some())
                    {
                        return Err("Codex 按字段合并配置，项目覆盖不能切换继承项的传输方式。请使用新的服务名，或在全局管理中调整原定义。".into());
                    }
                }
            }
        }
        let writes = after_files
            .into_iter()
            .filter_map(|(path, bytes)| {
                let old = before_files.get(&path).cloned().flatten();
                bytes
                    .filter(|bytes| Some(bytes) != old.as_ref())
                    .map(|bytes| (path, old, bytes))
            })
            .collect();
        Ok(Plan {
            changes,
            before,
            after,
            writes,
        })
    }
    fn encode(
        &self,
        bytes: Option<&[u8]>,
        before: &Value,
        after: &Value,
    ) -> Result<Vec<u8>, String> {
        if self.host == Host::Claude {
            return serde_json::to_vec_pretty(after).map_err(|e| e.to_string());
        }
        let text =
            std::str::from_utf8(bytes.unwrap_or_default()).map_err(|_| "配置不是 UTF-8。")?;
        let mut document = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|_| "配置 TOML 无法解析。")?;
        let replacement =
            toml_edit::ser::to_document(after).map_err(|_| "配置包含 TOML 不支持的值。")?;
        patch_toml(
            document.as_table_mut(),
            replacement.as_table(),
            before,
            after,
        );
        Ok(document.to_string().into_bytes())
    }
    pub fn apply(&self, plan: &Plan, backup_root: &Path) -> Result<Snapshot, String> {
        self.apply_with(plan, backup_root, |path, bytes| {
            crate::fsutil::write_atomic_private(path, bytes).map_err(|e| e.to_string())
        })
    }
    pub(crate) fn apply_with(
        &self,
        plan: &Plan,
        backup_root: &Path,
        mut write: impl FnMut(&Path, &[u8]) -> Result<(), String>,
    ) -> Result<Snapshot, String> {
        self.validate_write_paths()?;
        if self.read()?.fingerprint != plan.before.fingerprint {
            return Err("配置已被外部修改，请重新预览。".into());
        }
        let backup = backup_root.join(uuid::Uuid::new_v4().to_string());
        crate::fsutil::write_atomic_private(&backup.join("manifest.json"), &serde_json::to_vec_pretty(&json!({
            "files":plan.writes.iter().enumerate().map(|(i,(path,old,_))|json!({"path":path,"backup":format!("{i}.backup"),"existed":old.is_some()})).collect::<Vec<_>>()
        })).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        for (i, (_, old, _)) in plan.writes.iter().enumerate() {
            if let Some(old) = old {
                crate::fsutil::write_atomic_private(&backup.join(format!("{i}.backup")), old)
                    .map_err(|e| e.to_string())?;
            }
        }
        if self.read()?.fingerprint != plan.before.fingerprint {
            return Err("配置在备份期间变化，请重新预览。".into());
        }
        for (path, old, bytes) in &plan.writes {
            if read_bytes(path)? != *old {
                return Err("配置在备份期间变化，请重新读取并核对。".into());
            }
            write(path, bytes)
                .map_err(|e| format!("写入 {} 失败，已完成项请重新核对：{e}", path.display()))?;
            let actual = read_bytes(path)?;
            if self.parse(actual.as_deref())? != self.parse(Some(bytes))? {
                return Err("写入后配置与预期不同，请重新读取并核对。".into());
            }
        }
        let after = self.read()?;
        Ok(after)
    }
}

fn patch_toml(
    table: &mut toml_edit::Table,
    replacement: &toml_edit::Table,
    before: &Value,
    after: &Value,
) {
    if let Some(old) = before.as_object() {
        for key in old.keys() {
            if after.get(key).is_none() {
                table.remove(key);
            }
        }
    }
    if let Some(new) = after.as_object() {
        for (key, value) in new {
            if before.get(key) == Some(value) {
                continue;
            }
            match (
                table.get_mut(key).and_then(toml_edit::Item::as_table_mut),
                replacement.get(key).and_then(toml_edit::Item::as_table),
            ) {
                (Some(existing), Some(next)) => patch_toml(existing, next, &before[key], value),
                _ => {
                    if let Some(item) = replacement.get(key) {
                        table.insert(key, item.clone());
                    }
                }
            }
        }
    }
}

fn read_bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::metadata(path) {
        Ok(m) if !m.is_file() || m.len() > 8 * 1024 * 1024 => {
            return Err(format!("配置文件无效或超过 8 MB：{}", path.display()));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("无法读取配置 {}：{e}", path.display())),
        _ => (),
    }
    fs::read(path).map(Some).map_err(|e| e.to_string())
}
fn parse_json(bytes: Option<&[u8]>) -> Result<Value, String> {
    let value: Value = bytes
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|_| "配置 JSON 无法解析。")?
        .unwrap_or(json!({}));
    if !value.is_object() {
        return Err("配置必须是 JSON 对象。".into());
    }
    Ok(value)
}
fn at<'a>(mut value: &'a Value, keys: &[String]) -> Option<&'a Value> {
    for key in keys {
        value = value.get(key)?;
    }
    Some(value)
}
fn object_at<'a>(
    value: &'a mut Value,
    keys: &[String],
) -> Result<&'a mut serde_json::Map<String, Value>, String> {
    let mut value = value;
    for key in keys {
        value = value
            .as_object_mut()
            .ok_or("配置结构无效。")?
            .entry(key.clone())
            .or_insert_with(|| json!({}));
    }
    value.as_object_mut().ok_or("MCP 配置必须是对象。".into())
}
pub fn validate_definition(value: &Value) -> Result<(), String> {
    let command = value.get("command");
    let url = value.get("url");
    if !value.is_object()
        || command.is_some() == url.is_some()
        || command
            .or(url)
            .is_none_or(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
    {
        return Err("每项 MCP 必须且只能提供非空 command 或 url。".into());
    }
    if value
        .get("args")
        .is_some_and(|v| !v.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
    {
        return Err("args 必须是字符串数组。".into());
    }
    for key in ["env", "headers", "http_headers", "env_http_headers"] {
        if value.get(key).is_some_and(|v| {
            !v.as_object()
                .is_some_and(|o| o.values().all(Value::is_string))
        }) {
            return Err(format!("{key} 必须是字符串键值对象。"));
        }
    }
    Ok(())
}

fn validate_host_definition(host: Host, value: &Value) -> Result<(), String> {
    validate_definition(value)?;
    let kind = value.get("type").and_then(Value::as_str);
    if host == Host::Claude
        && value.get("url").is_some()
        && !matches!(kind, Some("http" | "sse" | "ws"))
    {
        return Err("Claude 远程 MCP 需要 http、sse 或 ws type。".into());
    }
    if value.get("command").is_some() && kind.is_some_and(|t| t != "stdio") {
        return Err("command 的传输类型必须是 stdio。".into());
    }
    if value.get("enabled").is_some_and(|v| !v.is_boolean()) {
        return Err("enabled 必须是布尔值。".into());
    }
    Ok(())
}

pub fn parse_import(host: Host, text: &str) -> Result<Vec<(String, Value)>, String> {
    if text.len() > 1024 * 1024 {
        return Err("粘贴配置超过 1 MB。".into());
    }
    let value: Value = match host {
        Host::Claude => serde_json::from_str(text).map_err(|_| "JSON 无法解析。")?,
        Host::Codex => toml_edit::de::from_str(text).map_err(|_| "TOML 无法解析。")?,
    };
    let key = if host == Host::Codex {
        "mcp_servers"
    } else {
        "mcpServers"
    };
    let servers = value
        .get(key)
        .or_else(|| (host == Host::Claude).then_some(&value))
        .and_then(Value::as_object)
        .ok_or("未找到命名的 MCP 配置。")?;
    if servers.is_empty() || servers.len() > 100 {
        return Err("一次导入需包含 1 到 100 项 MCP。".into());
    }
    servers
        .iter()
        .map(|(name, value)| {
            validate_host_definition(host, value)?;
            Ok((name.clone(), value.clone()))
        })
        .collect()
}

pub(crate) fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(key, v)| (key.clone(), without_nulls(v)))
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(without_nulls).collect()),
        _ => value.clone(),
    }
}

pub fn redact(value: &Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| {
                    let lower = key.to_ascii_lowercase();
                    let secret = matches!(
                        lower.as_str(),
                        "env" | "headers" | "http_headers" | "args" | "command"
                    ) || [
                        "secret",
                        "password",
                        "token",
                        "authorization",
                        "credential",
                        "api_key",
                        "apikey",
                        "private_key",
                    ]
                    .iter()
                    .any(|term| lower.contains(term));
                    (
                        key.clone(),
                        if secret {
                            json!("••••••")
                        } else {
                            redact(value)
                        },
                    )
                })
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(redact).collect()),
        Value::String(text)
            if ["http://", "https://", "ws://", "wss://"]
                .iter()
                .any(|scheme| text.starts_with(scheme)) =>
        {
            json!(crate::native_plugins::transport::redact_urls(text))
        }
        _ => value.clone(),
    }
}
fn fingerprint(files: &BTreeMap<PathBuf, Option<Vec<u8>>>) -> String {
    let mut hash = Sha256::new();
    for (path, bytes) in files {
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update([u8::from(bytes.is_some())]);
        if let Some(bytes) = bytes {
            hash.update(Sha256::digest(bytes));
        }
    }
    format!("{:x}", hash.finalize())
}

#[cfg(test)]
mod failure_tests {
    use super::*;

    #[test]
    fn partial_write_keeps_all_original_backups_and_reports_unfinished_files() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        fs::create_dir_all(&project).unwrap();
        let user = dir.path().join("user.json");
        fs::write(&user, "{}").unwrap();
        fs::write(project.join(".mcp.json"), "{}").unwrap();
        let config = Configuration::new(Host::Claude, user, Some(project));
        let plan = config
            .prepare(vec![
                Change::put("user", Layer::User, json!({"command":"user-server"}), false),
                Change::put(
                    "project",
                    Layer::Project,
                    json!({"command":"project-server"}),
                    false,
                ),
            ])
            .unwrap();
        let backup = dir.path().join("backups");
        let mut completed = 0;
        let result = config.apply_with(&plan, &backup, |path, bytes| {
            if completed == 1 {
                return Err("injected permission failure".into());
            }
            fs::write(path, bytes).unwrap();
            completed += 1;
            Ok(())
        });
        assert!(result.unwrap_err().contains("injected permission failure"));
        assert_eq!(config.read().unwrap().entries.len(), 1);
        let record = fs::read_dir(&backup)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read(record.join("0.backup")).unwrap(), b"{}");
        assert_eq!(fs::read(record.join("1.backup")).unwrap(), b"{}");
        assert_eq!(fs::read(&plan.writes[1].0).unwrap(), b"{}");
        assert!(
            config
                .apply(&plan, &backup)
                .unwrap_err()
                .contains("外部修改")
        );
    }

    #[test]
    fn writeback_mismatch_and_corrupt_configuration_fail_explicitly() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user.json");
        fs::write(&user, "{}").unwrap();
        let config = Configuration::new(Host::Claude, user.clone(), None);
        let plan = config
            .prepare(vec![Change::put(
                "fixture",
                Layer::User,
                json!({"command":"server"}),
                false,
            )])
            .unwrap();
        let result = config.apply_with(&plan, &dir.path().join("backups"), |path, _| {
            fs::write(path, "{}").unwrap();
            Ok(())
        });
        assert!(result.unwrap_err().contains("与预期不同"));
        fs::write(user, "{").unwrap();
        assert!(config.read().unwrap_err().contains("无法解析"));
    }

    #[test]
    fn relocated_claude_project_exposes_personal_definitions_owned_by_old_paths() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("user.json");
        fs::write(&user, r#"{"projects":{"/previous/project":{"mcpServers":{"old-docs":{"command":"server"}}}}}"#).unwrap();
        let config = Configuration::new(Host::Claude, user, Some(dir.path().join("relocated")));
        let snapshot = config.read().unwrap();
        assert!(snapshot.entries.is_empty());
        assert!(
            snapshot.warnings.iter().any(
                |message| message.contains("/previous/project") && message.contains("old-docs")
            )
        );
    }
}
