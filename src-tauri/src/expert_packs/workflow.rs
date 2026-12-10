use super::Member;
use crate::error::AppError;
use crate::tr;

/// Preserve the author's text; add missing identity fields and an explicit name map.
pub fn adapt(
    slug: &str,
    title: &str,
    summary: &str,
    raw: &str,
    members: &[Member],
) -> Result<(String, String), AppError> {
    super::validate_slug(slug)?;
    if raw.trim().is_empty() || raw.len() > 2 * 1024 * 1024 || raw.contains('\0') {
        return Err(AppError::marketplace_unavailable(
            tr!("expert.workflow.empty_or_unsupported"),
        ));
    }
    let front =
        crate::inventory::frontmatter::parse(raw).map_err(AppError::marketplace_unavailable)?;
    let mut fields = std::collections::BTreeSet::new();
    if front.is_some() {
        let header = raw
            .lines()
            .skip(1)
            .take_while(|line| line.trim_end() != "---")
            .collect::<Vec<_>>()
            .join("\n");
        let yaml: serde_yaml_ng::Mapping = serde_yaml_ng::from_str(&header).map_err(|e| {
            AppError::marketplace_unavailable(tr!("expert.workflow.frontmatter_parse_failed", error = e))
        })?;
        if yaml.contains_key(serde_yaml_ng::Value::String("<<".into())) {
            return Err(AppError::marketplace_unavailable(
                tr!("expert.workflow.merge_unsupported"),
            ));
        }
        for key in ["name", "description"] {
            if let Some(value) = yaml.get(serde_yaml_ng::Value::String(key.into())) {
                let value = value
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        AppError::marketplace_unavailable(tr!("expert.workflow.identity_non_empty"))
                    })?;
                let parsed = front.as_ref().and_then(|f| {
                    if key == "name" {
                        f.name.as_deref()
                    } else {
                        f.description.as_deref()
                    }
                });
                if parsed != Some(value.trim()) {
                    return Err(AppError::marketplace_unavailable(
                        tr!("expert.workflow.identity_unrecognized"),
                    ));
                }
                fields.insert(key);
            }
        }
    }
    let name = front
        .as_ref()
        .and_then(|f| f.name.clone())
        .unwrap_or_else(|| slug.into());
    let mut added = String::new();
    if !fields.contains("name") {
        added.push_str(&format!(
            "name: {}\n",
            serde_json::to_string(&name).unwrap()
        ));
    }
    if !fields.contains("description") {
        let description = if summary.is_empty() {
            title.to_string()
        } else {
            format!("{title} — {summary}")
        };
        added.push_str(&format!(
            "description: {}\n",
            serde_json::to_string(&description).unwrap()
        ));
    }
    let mut installed = if front.is_some() {
        let first_line = raw
            .find('\n')
            .ok_or_else(|| AppError::marketplace_unavailable(tr!("expert.workflow.unparsable")))?
            + 1;
        format!("{}{}{}", &raw[..first_line], added, &raw[first_line..])
    } else {
        format!("---\n{added}---\n{raw}")
    };
    if crate::marketplace::original_name(&installed)? != name {
        return Err(AppError::marketplace_unavailable(tr!("expert.workflow.name_invalid")));
    }
    installed.push_str(&tr!("expert.workflow.local_name_table"));
    for member in members {
        // References are validated public slugs/coordinates, never arbitrary Markdown.
        installed.push_str(&format!(
            "| `{}` | `{}` | `{}` |\n",
            member.reference,
            member.coordinate.canonical(),
            member.name.replace('|', "\\|")
        ));
    }
    Ok((name, installed))
}
