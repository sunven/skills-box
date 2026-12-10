use super::model::*;
use crate::tr;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn optional_json(path: &Path) -> Result<Value, String> {
    match fs::read(path) {
        Ok(bytes) if bytes.len() <= 8 * 1024 * 1024 => serde_json::from_slice(&bytes)
            .map_err(|_| tr!("native.inventory.parse_failed", path = path.display())),
        Ok(_) => Err(tr!("native.inventory.too_large", path = path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(tr!("native.inventory.read_failed", path = path.display(), error = e)),
    }
}
pub fn hash(value: &impl serde::Serialize) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(value).unwrap_or_default())
    )
}
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 200
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && s != "."
        && s != ".."
        && !s.starts_with('-')
}
pub fn identity(s: &str) -> Result<(&str, &str), String> {
    let (name, market) = s.split_once('@').ok_or(tr!("native.inventory.unknown_identity"))?;
    if !valid_name(name) || !valid_name(market) {
        return Err(tr!("native.inventory.unknown_identity").into());
    }
    Ok((name, market))
}
pub fn local_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let p = Path::new(relative);
    if p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(tr!("native.inventory.content_outside").into());
    }
    let root = fs::canonicalize(root).map_err(|_| tr!("native.inventory.content_not_downloaded"))?;
    let path = fs::canonicalize(root.join(p)).map_err(|_| tr!("native.inventory.content_unreadable"))?;
    if !path.starts_with(&root) {
        return Err(tr!("native.inventory.content_symlink_escape").into());
    }
    Ok(path)
}
pub fn component_details(plugin: &Plugin) -> Details {
    let mut d = Details::default();
    let Some(root) = plugin.local_root.as_ref().map(PathBuf::from) else {
        d.messages
            .push(tr!("native.inventory.no_local_content").into());
        return d;
    };
    for file in [".codex-plugin/plugin.json", ".claude-plugin/plugin.json"] {
        if let Ok(path) = local_path(&root, file) {
            match optional_json(&path) {
                Ok(v) => {
                    d.manifest = v;
                    break;
                }
                Err(e) => d.messages.push(e),
            }
        }
    }
    // Only metadata is returned, never hook commands, MCP credentials or arbitrary paths.
    for (kind, dir) in [
        ("Skills", "skills"),
        ("Agents", "agents"),
        ("Commands", "commands"),
    ] {
        let mut names = vec![];
        if let Ok(dir) = local_path(&root, dir) {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.take(501).flatten() {
                    if names.len() >= 500 {
                        d.messages.push(tr!("native.inventory.too_many_components").into());
                        break;
                    }
                    if entry.file_type().is_ok_and(|t| !t.is_symlink()) {
                        names.push(entry.file_name().to_string_lossy().into_owned());
                    }
                }
            }
        }
        if let Some(value) = d.manifest.get(dir) {
            if let Some(fields) = value.as_object() {
                names.extend(fields.keys().cloned());
            } else {
                for relative in component_paths(value) {
                    match local_path(&root, relative) {
                        Ok(path) if path.is_file() || path.join("SKILL.md").is_file() => {
                            if let Some(name) = path.file_name() {
                                names.push(name.to_string_lossy().into_owned());
                            }
                        }
                        Ok(path) => match fs::read_dir(path) {
                            Ok(entries) => names.extend(
                                entries
                                    .take(500)
                                    .flatten()
                                    .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
                                    .map(|e| e.file_name().to_string_lossy().into_owned()),
                            ),
                            Err(_) => d.messages.push(tr!("native.inventory.component_dir_unreadable", path = &relative)),
                        },
                        Err(error) => d.messages.push(tr!("native.inventory.entry_error", path = &relative, error = &error)),
                    }
                }
            }
        }
        names.sort();
        names.dedup();
        d.components.insert(kind.into(), names);
    }
    for (kind, file, key) in [
        ("Hooks", "hooks/hooks.json", "hooks"),
        ("MCP", ".mcp.json", "mcpServers"),
    ] {
        let mut names = vec![];
        if let Ok(path) = local_path(&root, file) {
            if let Ok(v) = optional_json(&path) {
                if let Some(o) = v[key].as_object().or_else(|| {
                    if key == "mcpServers" {
                        v.as_object()
                    } else {
                        None
                    }
                }) {
                    names.extend(o.keys().cloned());
                }
            }
        }
        let field = if kind == "Hooks" {
            "hooks"
        } else {
            "mcpServers"
        };
        if let Some(o) = d.manifest[field].as_object() {
            names.extend(o.keys().cloned());
        }
        for relative in component_paths(&d.manifest[field]) {
            match local_path(&root, relative).and_then(|path| optional_json(&path)) {
                Ok(value) => {
                    if let Some(fields) = value.get(key).unwrap_or(&value).as_object() {
                        names.extend(fields.keys().cloned());
                    }
                }
                Err(error) => d.messages.push(tr!("native.inventory.entry_error", path = &relative, error = &error)),
            }
        }
        names.sort();
        names.dedup();
        d.components.insert(kind.into(), names);
    }
    d.manifest = json!({"name":d.manifest["name"],"version":d.manifest["version"],"description":d.manifest["description"],"author":d.manifest["author"]["name"]});
    d
}

pub fn details(plugin: &Plugin) -> Details {
    let mut d = component_details(plugin);
    let Some(root) = plugin.local_root.as_ref().map(PathBuf::from) else {
        return d;
    };
    for file in ["README.md", "readme.md", "README.MD"] {
        if let Ok(path) = local_path(&root, file) {
            if fs::metadata(&path).is_ok_and(|m| m.len() <= 128 * 1024) {
                d.readme = fs::read_to_string(path).ok();
            } else {
                d.messages.push(tr!("native.inventory.readme_too_large").into());
            }
            break;
        }
    }
    if d.readme.is_none() {
        d.messages.push(tr!("native.inventory.no_readme").into());
    }
    d
}

fn component_paths(value: &Value) -> Vec<&str> {
    match value {
        Value::String(path) => vec![path],
        Value::Array(paths) => paths.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    }
}
