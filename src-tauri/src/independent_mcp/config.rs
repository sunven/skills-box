use super::{Host, Layer};
use crate::tr;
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
                return Err(tr!("mcp.config.config_symlink", path = path.display()));
            }
            if let Some(root) = &self.project_root {
                if path != self.user_file {
                    if let Some(parent) = path.parent().filter(|p| p.exists()) {
                        let resolved = fs::canonicalize(parent).map_err(|e| e.to_string())?;
                        let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
                        if !resolved.starts_with(root) {
                            return Err(tr!("mcp.config.project_dir_outside_root").into());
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
                return Err(tr!("mcp.config.structure_invalid_at", path = path.display()));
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
                                warnings.push(tr!("mcp.config.other_project_personal", user_file = self.user_file.display(), path = path, names = crate::i18n::join_list(&servers.keys().cloned().collect::<Vec<_>>())));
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
    fn location(&self, layer: Layer) -> Result<(PathBuf, Vec<String>), String> {
        if self.host == Host::Codex {
            let path = match layer {
                Layer::User => self.user_file.clone(),
                Layer::Project => self
                    .project_root
                    .as_ref()
                    .ok_or(tr!("mcp.config.project_required"))?
                    .join(".codex/config.toml"),
                Layer::Local => return Err(tr!("mcp.config.codex_no_local_layer").into()),
            };
            return Ok((path, vec!["mcp_servers".into()]));
        }
        match layer {
            Layer::User => Ok((self.user_file.clone(), vec!["mcpServers".into()])),
            Layer::Project => Ok((
                self.project_root
                    .as_ref()
                    .ok_or(tr!("mcp.config.project_required"))?
                    .join(".mcp.json"),
                vec!["mcpServers".into()],
            )),
            Layer::Local => Ok((
                self.user_file.clone(),
                vec![
                    "projects".into(),
                    self.project_root
                        .as_ref()
                        .ok_or(tr!("mcp.config.project_required"))?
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
            std::str::from_utf8(bytes.unwrap_or_default()).map_err(|_| tr!("mcp.config.not_utf8"))?;
        toml_edit::de::from_str(text).map_err(|_| tr!("mcp.config.toml_parse_failed").into())
    }
    pub fn prepare(&self, changes: Vec<Change>) -> Result<Plan, String> {
        self.validate_write_paths()?;
        if changes.is_empty() {
            return Err(tr!("mcp.config.at_least_one").into());
        }
        if changes.len() > 100 {
            return Err(tr!("mcp.config.too_many").into());
        }
        let mut targets = std::collections::HashSet::new();
        for change in &changes {
            if !targets.insert((change.layer.native(), change.name.clone())) {
                return Err(tr!("mcp.config.duplicate_name").into());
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
                return Err(tr!("mcp.config.name_invalid").into());
            }
            let (path, keys) = self.location(change.layer)?;
            let mut document = self.parse(after_files.get(&path).and_then(Option::as_deref))?;
            let original = document.clone();
            if self.host == Host::Claude && change.enabled.is_some() {
                if change.layer != Layer::Local {
                    return Err(tr!("mcp.config.claude_local_requires_project").into());
                }
                if !before.entries.iter().any(|e| e.name == change.name) {
                    return Err(tr!("mcp.config.mcp_not_found").into());
                }
                let project_key = self
                    .project_root
                    .as_ref()
                    .ok_or(tr!("mcp.config.project_required"))?
                    .to_string_lossy()
                    .into_owned();
                let project = object_at(&mut document, &["projects".into(), project_key])?;
                let disabled = project
                    .entry("disabledMcpServers")
                    .or_insert(json!([]))
                    .as_array_mut()
                    .ok_or(tr!("mcp.config.disabled_list_invalid"))?;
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
                        .ok_or(tr!("mcp.config.must_be_object"))?;
                    definition.insert("enabled".into(), json!(enabled));
                } else if let Some(definition) = &change.definition {
                    validate_host_definition(self.host, definition)?;
                    if servers.contains_key(&change.name) && !change.replace {
                        return Err(tr!("mcp.config.already_exists", name = change.name));
                    }
                    servers.insert(change.name.clone(), definition.clone());
                } else if servers.remove(&change.name).is_none() {
                    return Err(tr!("mcp.config.missing_in_layer", name = change.name));
                }
            }
            let bytes = self.encode(
                after_files.get(&path).and_then(Option::as_deref),
                &original,
                &document,
            )?;
            after_files.insert(path, Some(bytes));
        }
        // A removal can strand the name in `projects.<root>.disabledMcpServers`.
        // Claude Code then disables a later same-named server with no visible
        // reason, so drop the entry once no layer still defines the name.
        if self.host == Host::Claude {
            if let Some(root) = self.project_root.clone() {
                let project_key = root.to_string_lossy().into_owned();
                let removed: Vec<(Layer, &str)> = changes
                    .iter()
                    .filter(|change| change.definition.is_none() && change.enabled.is_none())
                    .map(|change| (change.layer, change.name.as_str()))
                    .collect();
                let stale: Vec<&str> = removed
                    .iter()
                    .map(|(_, name)| *name)
                    .filter(|name| {
                        !before.entries.iter().any(|entry| {
                            entry.name == *name
                                && !removed.contains(&(entry.layer, entry.name.as_str()))
                        })
                    })
                    .collect();
                if !stale.is_empty() {
                    let mut user = self
                        .parse(after_files.get(&self.user_file).and_then(Option::as_deref))?;
                    let original = user.clone();
                    let kept = user["projects"][project_key.as_str()]["disabledMcpServers"]
                        .as_array_mut()
                        .is_some_and(|disabled| {
                            let before_len = disabled.len();
                            disabled.retain(|name| {
                                name.as_str().is_none_or(|name| !stale.contains(&name))
                            });
                            disabled.len() != before_len
                        });
                    if kept {
                        let bytes = self.encode(
                            after_files.get(&self.user_file).and_then(Option::as_deref),
                            &original,
                            &user,
                        )?;
                        after_files.insert(self.user_file.clone(), Some(bytes));
                    }
                }
            }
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
                        return Err(tr!("mcp.config.codex_field_merge").into());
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
            std::str::from_utf8(bytes.unwrap_or_default()).map_err(|_| tr!("mcp.config.not_utf8"))?;
        let mut document = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|_| tr!("mcp.config.toml_parse_failed"))?;
        let replacement =
            toml_edit::ser::to_document(after).map_err(|_| tr!("mcp.config.toml_unsupported_value"))?;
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
            return Err(tr!("mcp.config.externally_modified").into());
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
            return Err(tr!("mcp.config.changed_during_backup").into());
        }
        let mut applied: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
        for (path, old, bytes) in &plan.writes {
            let outcome = self.apply_one(path, old, bytes, &mut write);
            match outcome {
                Ok(()) => applied.push((path.clone(), old.clone())),
                Err(error) => {
                    // A half-applied config is worse than a failed operation,
                    // so put back everything this apply already changed.
                    for (done, previous) in applied.iter().rev() {
                        match previous {
                            Some(previous) => {
                                let _ = write(done, previous);
                            }
                            None => {
                                let _ = fs::remove_file(done);
                            }
                        }
                    }
                    return Err(error);
                }
            }
        }
        let after = self.read()?;
        Ok(after)
    }

    fn apply_one(
        &self,
        path: &Path,
        old: &Option<Vec<u8>>,
        bytes: &[u8],
        write: &mut impl FnMut(&Path, &[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        if read_bytes(path)? != *old {
            return Err(tr!("mcp.config.changed_during_backup_reload").into());
        }
        write(path, bytes)
            .map_err(|e| tr!("mcp.config.write_failed", path = path.display(), error = e))?;
        let actual = read_bytes(path)?;
        if self.parse(actual.as_deref())? != self.parse(Some(bytes))? {
            return Err(tr!("mcp.config.post_write_mismatch").into());
        }
        Ok(())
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
            return Err(tr!("mcp.config.file_invalid_or_too_large", path = path.display()));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(tr!("mcp.config.read_failed", path = path.display(), error = e)),
        _ => (),
    }
    fs::read(path).map(Some).map_err(|e| e.to_string())
}
fn parse_json(bytes: Option<&[u8]>) -> Result<Value, String> {
    let value: Value = bytes
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|_| tr!("mcp.config.json_parse_failed"))?
        .unwrap_or(json!({}));
    if !value.is_object() {
        return Err(tr!("mcp.config.must_be_json_object").into());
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
            .ok_or(tr!("mcp.config.structure_invalid"))?
            .entry(key.clone())
            .or_insert_with(|| json!({}));
    }
    value.as_object_mut().ok_or(tr!("mcp.config.entry_must_be_object").into())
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
        return Err(tr!("mcp.config.entry_command_or_url").into());
    }
    if value
        .get("args")
        .is_some_and(|v| !v.as_array().is_some_and(|a| a.iter().all(Value::is_string)))
    {
        return Err(tr!("mcp.config.args_not_array").into());
    }
    for key in ["env", "headers", "http_headers", "env_http_headers"] {
        if value.get(key).is_some_and(|v| {
            !v.as_object()
                .is_some_and(|o| o.values().all(Value::is_string))
        }) {
            return Err(tr!("mcp.config.field_not_object", key = key));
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
        return Err(tr!("mcp.config.remote_type_invalid").into());
    }
    if value.get("command").is_some() && kind.is_some_and(|t| t != "stdio") {
        return Err(tr!("mcp.config.command_type_stdio").into());
    }
    if value.get("enabled").is_some_and(|v| !v.is_boolean()) {
        return Err(tr!("mcp.config.enabled_not_bool").into());
    }
    Ok(())
}

pub fn parse_import(host: Host, text: &str) -> Result<Vec<(String, Value)>, String> {
    if text.len() > 1024 * 1024 {
        return Err(tr!("mcp.config.paste_too_large").into());
    }
    let value: Value = match host {
        Host::Claude => serde_json::from_str(text).map_err(|_| tr!("mcp.config.paste_json_parse_failed"))?,
        Host::Codex => toml_edit::de::from_str(text).map_err(|_| tr!("mcp.config.paste_toml_parse_failed"))?,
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
        .ok_or(tr!("mcp.config.import_not_found"))?;
    if servers.is_empty() || servers.len() > 100 {
        return Err(tr!("mcp.config.import_range").into());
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
    fn partial_write_rolls_back_and_keeps_all_original_backups() {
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
        // Fail by path, not by call count: the rollback rewrites the file that
        // already succeeded and must be allowed to do so.
        let failing = plan.writes[1].0.clone();
        let result = config.apply_with(&plan, &backup, |path, bytes| {
            if path == failing {
                return Err("injected permission failure".into());
            }
            fs::write(path, bytes).unwrap();
            Ok(())
        });
        assert!(result.unwrap_err().contains("injected permission failure"));
        // Nothing of the plan survives: both files are back to their originals.
        assert_eq!(config.read().unwrap().entries.len(), 0);
        assert_eq!(fs::read(&plan.writes[0].0).unwrap(), b"{}");
        assert_eq!(fs::read(&plan.writes[1].0).unwrap(), b"{}");
        let record = fs::read_dir(&backup)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read(record.join("0.backup")).unwrap(), b"{}");
        assert_eq!(fs::read(record.join("1.backup")).unwrap(), b"{}");
        // The state matches the plan's `before` again, so a retry is accepted.
        assert!(config.apply(&plan, &backup).is_ok());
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
