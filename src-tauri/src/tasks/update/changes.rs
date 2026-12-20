//! On-demand target-content previews for the single-Skill Update entry.
//!
//! A preview binds the local skill folder, source target and a verified copy of
//! the target content. The returned file set is display-only; execution relies
//! on the target fingerprint recorded in `TargetBinding`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::backup::BackupAttachment;
use crate::baseline::fingerprint_folder;
use crate::cli::preview::CliCommandPreview;
use crate::error::AppError;
use crate::tr;
use crate::marketplace::records::Installation;
use crate::project_path::{self, Existence};
use crate::scope::ScopeId;
use crate::tasks::install::InstallTarget;
use crate::update::archive::SourceArchive;

use super::UpdateItem;

/// Matches the Marketplace preview validity window.
pub(crate) const CHANGES_TTL_MS: u64 = 900_000;

const TEXT_PROBE_BYTES: usize = 8192;
const MAX_DIFF_FILE_BYTES: u64 = 256 * 1024;
const MAX_DIFF_LINES_PER_FILE: usize = 2_000;
const MAX_DIFF_LINES_TOTAL: usize = 20_000;
const MAX_LISTED_FILES: usize = 5_000;
const CONTEXT_LINES: usize = 3;
const LCS_CELL_BUDGET: usize = 1_000_000;

/// Execution-time expectations copied from a prepared change preview.
#[derive(Debug, Clone)]
pub(crate) struct TargetBinding {
    pub target_fingerprint: String,
    /// Git only: the lock ref to restore after a commit-pinned install.
    pub restore_reference: Option<Option<String>>,
}

/// Prepared preview identity and local-state snapshot. Staged target resources
/// live in the pinned preview plan; this record keeps only the binding.
pub(crate) struct ChangesRecord {
    pub scope: ScopeId,
    pub root: PathBuf,
    pub check_revision: Option<String>,
    pub skill: String,
    pub command_preview_id: String,
    pub local_fingerprint: String,
    pub identity: ItemIdentity,
}

/// Item fields a later start must still match, compared as one value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ItemIdentity {
    source: String,
    source_skill_name: String,
    canonical: PathBuf,
    lock_hash: String,
    targets: Vec<InstallTarget>,
    attachments: Vec<BackupAttachment>,
    marketplace_record: Option<Installation>,
}

impl ItemIdentity {
    pub(crate) fn of(item: &UpdateItem) -> Self {
        Self {
            source: item.source.clone(),
            source_skill_name: item.source_skill_name.clone(),
            canonical: item.canonical.clone(),
            lock_hash: item.lock_hash.clone(),
            targets: item.targets.clone(),
            attachments: item.attachments.clone(),
            marketplace_record: item.marketplace_record().cloned(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateChangePreview {
    pub id: String,
    pub command_preview: CliCommandPreview,
    pub skill: String,
    pub scope: ScopeId,
    pub source: String,
    pub reference: Option<String>,
    pub evidence: ChangeEvidence,
    pub generated_at: u64,
    pub local_fingerprint: String,
    pub target_fingerprint: String,
    pub stats: ChangeStats,
    pub files: Vec<ChangeFile>,
    pub truncated: bool,
    pub truncated_note: Option<String>,
    /// CLI call already performed to stage the target (SkillHub only).
    pub staging_command: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeEvidence {
    pub kind: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeStats {
    pub added: u32,
    pub modified: u32,
    pub removed: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeFile {
    pub path: String,
    pub change: ChangeKind,
    pub binary: bool,
    /// Executable-bit, symlink or file-type changes that are not text lines.
    pub metadata: Vec<String>,
    pub lines: Option<Vec<DiffLine>>,
    /// Why `lines` is absent, or an explicit truncation note.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Removed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffLineKind {
    Context,
    Add,
    Remove,
    Skip,
}

pub(crate) struct FolderDiff {
    pub stats: ChangeStats,
    pub files: Vec<ChangeFile>,
    pub truncated: bool,
    pub truncated_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileMeta {
    symlink: Option<String>,
    executable: bool,
    size: u64,
}

/// Compute the local→target diff for one skill folder. Both sides use the
/// installer exclusions shared with folder fingerprints.
pub(crate) fn diff_folders(local_root: &Path, target_root: &Path) -> Result<FolderDiff, AppError> {
    let local = collect_tree(local_root)?;
    let target = collect_tree(target_root)?;
    let paths: BTreeSet<&String> = local.keys().chain(target.keys()).collect();
    let mut stats = ChangeStats::default();
    let mut changes = Vec::new();
    for path in paths {
        if let Some(change) = classify(
            path,
            local.get(path),
            target.get(path),
            local_root,
            target_root,
        )? {
            match change.change {
                ChangeKind::Added => stats.added += 1,
                ChangeKind::Modified => stats.modified += 1,
                ChangeKind::Removed => stats.removed += 1,
            }
            changes.push(change);
        }
    }
    let truncated = changes.len() > MAX_LISTED_FILES;
    let truncated_note = truncated.then(|| {
        tr!("update.changes.truncated", limit = MAX_LISTED_FILES, total = changes.len())
    });
    changes.truncate(MAX_LISTED_FILES);
    let mut budget = DiffBudget {
        lines_left: MAX_DIFF_LINES_TOTAL,
    };
    let files = changes
        .into_iter()
        .map(|change| change.finish(&mut budget))
        .collect();
    Ok(FolderDiff {
        stats,
        files,
        truncated,
        truncated_note,
    })
}

struct PendingFile {
    path: String,
    change: ChangeKind,
    binary: bool,
    metadata: Vec<String>,
    /// Loaded local content; absent for added files and skipped text.
    old: Option<Vec<u8>>,
    /// Loaded target content; absent for removed files and skipped text.
    new: Option<Vec<u8>>,
    note: Option<String>,
    skip_lines: bool,
}

impl PendingFile {
    fn finish(self, budget: &mut DiffBudget) -> ChangeFile {
        let mut note = self.note;
        let lines = if self.skip_lines {
            None
        } else {
            match text_diff(self.old.as_deref(), self.new.as_deref(), budget) {
                Ok(Some((lines, extra))) => {
                    if extra.is_some() {
                        note = extra;
                    }
                    Some(lines)
                }
                Ok(None) => None,
                Err(reason) => {
                    note = Some(reason);
                    None
                }
            }
        };
        ChangeFile {
            path: self.path,
            change: self.change,
            binary: self.binary,
            metadata: self.metadata,
            lines,
            note,
        }
    }
}

struct DiffBudget {
    lines_left: usize,
}

fn classify(
    path: &str,
    local: Option<&FileMeta>,
    target: Option<&FileMeta>,
    local_root: &Path,
    target_root: &Path,
) -> Result<Option<PendingFile>, AppError> {
    match (local, target) {
        (None, Some(target)) => Ok(Some(one_sided(
            path,
            target,
            target_root,
            ChangeKind::Added,
        )?)),
        (Some(local), None) => Ok(Some(one_sided(
            path,
            local,
            local_root,
            ChangeKind::Removed,
        )?)),
        (Some(local), Some(target)) => {
            let mut metadata = Vec::new();
            if local.executable != target.executable {
                metadata.push(if target.executable {
                    tr!("update.changes.perm_added")
                } else {
                    tr!("update.changes.perm_removed")
                });
            }
            match (&local.symlink, &target.symlink) {
                (Some(old), Some(new)) if old != new => {
                    metadata.push(tr!("update.changes.symlink_target_changed", previous = old, next = new));
                }
                (Some(old), None) => {
                    metadata.push(tr!("update.changes.symlink_to_file", previous = old));
                }
                (None, Some(new)) => {
                    metadata.push(tr!("update.changes.file_to_symlink", next = new));
                }
                _ => {}
            }
            if local.symlink.is_some() || target.symlink.is_some() {
                if local.symlink == target.symlink {
                    return Ok(None);
                }
                return Ok(Some(PendingFile {
                    path: path.into(),
                    change: ChangeKind::Modified,
                    binary: false,
                    metadata,
                    old: None,
                    new: None,
                    note: None,
                    skip_lines: true,
                }));
            }
            let old = local_root.join(path);
            let new = target_root.join(path);
            if local.size > MAX_DIFF_FILE_BYTES || target.size > MAX_DIFF_FILE_BYTES {
                if !files_differ(&old, &new)? && metadata.is_empty() {
                    return Ok(None);
                }
                let binary = !is_text_file(&old)? || !is_text_file(&new)?;
                return Ok(Some(PendingFile {
                    path: path.into(),
                    change: ChangeKind::Modified,
                    binary,
                    metadata,
                    old: None,
                    new: None,
                    note: Some(tr!("update.changes.too_large_note").into()),
                    skip_lines: true,
                }));
            }
            // Load each side once: equality, binary detection and the line
            // diff all read this buffer.
            let old_bytes = read_file(&old, &tr!("update.changes.context_local_file"))?;
            let new_bytes = read_file(&new, &tr!("update.changes.context_target_file"))?;
            if old_bytes == new_bytes && metadata.is_empty() {
                return Ok(None);
            }
            let binary = !text_probe(&old_bytes) || !text_probe(&new_bytes);
            Ok(Some(PendingFile {
                path: path.into(),
                change: ChangeKind::Modified,
                binary,
                metadata,
                old: Some(old_bytes),
                new: Some(new_bytes),
                note: None,
                skip_lines: false,
            }))
        }
        (None, None) => Ok(None),
    }
}

/// Added or removed file with content present on one side only.
fn one_sided(
    path: &str,
    meta: &FileMeta,
    root: &Path,
    change: ChangeKind,
) -> Result<PendingFile, AppError> {
    let mut metadata = Vec::new();
    let mut symlink = false;
    if let Some(link) = &meta.symlink {
        metadata.push(tr!("update.changes.symlink_only", link = link));
        symlink = true;
    }
    let file = root.join(path);
    let oversize = meta.size > MAX_DIFF_FILE_BYTES;
    let (binary, content) = if symlink {
        (false, None)
    } else if oversize {
        (!is_text_file(&file)?, None)
    } else {
        let bytes = read_file(&file, &tr!("update.changes.context_compare_file"))?;
        let binary = !text_probe(&bytes);
        (binary, Some(bytes))
    };
    let (old, new) = match change {
        ChangeKind::Added => (None, content),
        ChangeKind::Removed => (content, None),
        ChangeKind::Modified => (None, None),
    };
    Ok(PendingFile {
        path: path.into(),
        change,
        binary,
        metadata,
        old,
        new,
        note: oversize.then(|| tr!("update.changes.too_large_note").into()),
        skip_lines: symlink || oversize,
    })
}

fn collect_tree(root: &Path) -> Result<BTreeMap<String, FileMeta>, AppError> {
    let mut out = BTreeMap::new();
    walk(root, Path::new(""), &mut out)?;
    Ok(out)
}

fn walk(dir: &Path, relative: &Path, out: &mut BTreeMap<String, FileMeta>) -> Result<(), AppError> {
    let mut entries = fs::read_dir(dir)
        .map_err(|error| AppError::skill_read_failed_context(&tr!("update.changes.context_skill_dir"), error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let file_type = entry
            .file_type()
            .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
        if crate::baseline::ignored_entry(&name, file_type.is_dir()) {
            continue;
        }
        let child = relative.join(&name);
        let path = child.to_string_lossy().replace('\\', "/");
        if file_type.is_symlink() {
            let target = fs::read_link(entry.path())
                .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
            out.insert(
                path,
                FileMeta {
                    symlink: Some(target.to_string_lossy().into_owned()),
                    executable: false,
                    size: 0,
                },
            );
        } else if file_type.is_dir() {
            walk(&entry.path(), &child, out)?;
        } else if file_type.is_file() {
            let metadata = entry
                .metadata()
                .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
            out.insert(
                path,
                FileMeta {
                    symlink: None,
                    executable: crate::fsutil::is_executable_metadata(&metadata),
                    size: metadata.len(),
                },
            );
        }
    }
    Ok(())
}

fn read_file(path: &Path, context: &str) -> Result<Vec<u8>, AppError> {
    fs::read(path).map_err(|error| AppError::skill_read_failed_context(context, error))
}

fn is_text_file(path: &Path) -> Result<bool, AppError> {
    let mut file = fs::File::open(path)
        .map_err(|error| AppError::skill_read_failed_context(&tr!("update.changes.context_compare_file"), error))?;
    let mut buffer = [0u8; TEXT_PROBE_BYTES];
    let read = file
        .read(&mut buffer)
        .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
    Ok(text_probe(&buffer[..read]))
}

fn text_probe(bytes: &[u8]) -> bool {
    let probe = &bytes[..bytes.len().min(TEXT_PROBE_BYTES)];
    !probe.contains(&0) && std::str::from_utf8(probe).is_ok()
}

fn files_differ(left: &Path, right: &Path) -> Result<bool, AppError> {
    let mut left = fs::File::open(left)
        .map_err(|error| AppError::skill_read_failed_context(&tr!("update.changes.context_local_file"), error))?;
    let mut right = fs::File::open(right)
        .map_err(|error| AppError::skill_read_failed_context(&tr!("update.changes.context_target_file"), error))?;
    let mut left_buffer = [0u8; 64 * 1024];
    let mut right_buffer = [0u8; 64 * 1024];
    loop {
        let left_read = left
            .read(&mut left_buffer)
            .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
        let right_read = right
            .read(&mut right_buffer)
            .map_err(|error| AppError::skill_read_failed(error.to_string()))?;
        if left_read != right_read {
            return Ok(true);
        }
        if left_read == 0 {
            return Ok(false);
        }
        if left_buffer[..left_read] != right_buffer[..right_read] {
            return Ok(true);
        }
    }
}

type TextDiff = Result<Option<(Vec<DiffLine>, Option<String>)>, String>;

fn text_diff(old: Option<&[u8]>, new: Option<&[u8]>, budget: &mut DiffBudget) -> TextDiff {
    let old_text = old.map(read_text).transpose()?.unwrap_or_default();
    let new_text = new.map(read_text).transpose()?.unwrap_or_default();
    if old_text == new_text {
        return Ok(None);
    }
    let old_lines = split_lines(&old_text);
    let new_lines = split_lines(&new_text);
    let (rows, mut note) = diff_lines(&old_lines, &new_lines);
    if rows.is_empty() {
        return Ok(None);
    }
    let mut budget_limited = false;
    let lines = hunk_rows(rows, &mut budget.lines_left, &mut budget_limited);
    if budget_limited {
        note = Some(tr!("update.changes.budget_limited").into());
    }
    if lines.is_empty() && !budget_limited {
        return Ok(None);
    }
    Ok(Some((lines, note)))
}

fn read_text(bytes: &[u8]) -> Result<String, String> {
    if bytes.contains(&0) {
        return Err(tr!("update.changes.binary_skipped").into());
    }
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| tr!("update.changes.not_utf8").into())
}

fn split_lines(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

#[derive(Clone, Copy)]
enum Op {
    Context(usize, usize),
    Remove(usize),
    Add(usize),
}

/// Line diff over the trimmed middle. Falls back to a whole-block replacement
/// when the middle is too large for the LCS budget.
fn diff_lines(old: &[&str], new: &[&str]) -> (Vec<DiffLine>, Option<String>) {
    let mut prefix = 0;
    while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < old.len() - prefix
        && suffix < new.len() - prefix
        && old[old.len() - 1 - suffix] == new[new.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let old_mid = &old[prefix..old.len() - suffix];
    let new_mid = &new[prefix..new.len() - suffix];
    let mut rows = Vec::new();
    for (index, line) in old.iter().take(prefix).enumerate() {
        rows.push(DiffLine {
            kind: DiffLineKind::Context,
            old_line: Some(index as u32 + 1),
            new_line: Some(index as u32 + 1),
            text: (*line).to_string(),
        });
    }
    let mut note = None;
    let ops = if old_mid.len().saturating_mul(new_mid.len()) <= LCS_CELL_BUDGET {
        lcs_ops(old_mid, new_mid)
    } else {
        note = Some(tr!("update.changes.bulk_replace").to_string());
        let mut ops = Vec::with_capacity(old_mid.len() + new_mid.len());
        ops.extend((0..old_mid.len()).map(Op::Remove));
        ops.extend((0..new_mid.len()).map(Op::Add));
        ops
    };
    let mut old_line = prefix + 1;
    let mut new_line = prefix + 1;
    for op in ops {
        match op {
            Op::Context(old_index, new_index) => {
                debug_assert_eq!(old_mid[old_index], new_mid[new_index]);
                rows.push(DiffLine {
                    kind: DiffLineKind::Context,
                    old_line: Some(old_line as u32),
                    new_line: Some(new_line as u32),
                    text: old_mid[old_index].to_string(),
                });
                old_line += 1;
                new_line += 1;
            }
            Op::Remove(old_index) => {
                rows.push(DiffLine {
                    kind: DiffLineKind::Remove,
                    old_line: Some(old_line as u32),
                    new_line: None,
                    text: old_mid[old_index].to_string(),
                });
                old_line += 1;
            }
            Op::Add(new_index) => {
                rows.push(DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(new_line as u32),
                    text: new_mid[new_index].to_string(),
                });
                new_line += 1;
            }
        }
    }
    for index in 0..suffix {
        let old_index = old.len() - suffix + index;
        let new_index = new.len() - suffix + index;
        rows.push(DiffLine {
            kind: DiffLineKind::Context,
            old_line: Some(old_index as u32 + 1),
            new_line: Some(new_index as u32 + 1),
            text: old[old_index].to_string(),
        });
    }
    (rows, note)
}

fn lcs_ops(old: &[&str], new: &[&str]) -> Vec<Op> {
    let width = new.len() + 1;
    let mut dp = vec![0u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            dp[i * width + j] = if old[i] == new[j] {
                dp[(i + 1) * width + j + 1] + 1
            } else {
                dp[(i + 1) * width + j].max(dp[i * width + j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            ops.push(Op::Context(i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * width + j] >= dp[i * width + j + 1] {
            ops.push(Op::Remove(i));
            i += 1;
        } else {
            ops.push(Op::Add(j));
            j += 1;
        }
    }
    ops.extend((i..old.len()).map(Op::Remove));
    ops.extend((j..new.len()).map(Op::Add));
    ops
}

/// Keep only changes plus context, inserting explicit gap rows. Applies the
/// per-file and cross-file line budgets.
fn hunk_rows(mut rows: Vec<DiffLine>, budget: &mut usize, limited: &mut bool) -> Vec<DiffLine> {
    let mut keep = vec![false; rows.len()];
    let mut any = false;
    for (index, row) in rows.iter().enumerate() {
        if row.kind != DiffLineKind::Context {
            any = true;
            let start = index.saturating_sub(CONTEXT_LINES);
            let end = (index + CONTEXT_LINES + 1).min(rows.len());
            for slot in keep.iter_mut().take(end).skip(start) {
                *slot = true;
            }
        }
    }
    if !any {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut gap = false;
    for (index, row) in rows.drain(..).enumerate() {
        if keep[index] {
            if gap {
                out.push(DiffLine {
                    kind: DiffLineKind::Skip,
                    old_line: None,
                    new_line: None,
                    text: "⋯".into(),
                });
                gap = false;
            }
            out.push(row);
        } else {
            gap = true;
        }
    }
    if out.len() > MAX_DIFF_LINES_PER_FILE {
        out.truncate(MAX_DIFF_LINES_PER_FILE);
        out.push(DiffLine {
            kind: DiffLineKind::Skip,
            old_line: None,
            new_line: None,
            text: tr!("update.changes.truncated_lines").into(),
        });
    }
    if out.len() > *budget {
        out.truncate(*budget);
        *limited = true;
    }
    *budget = (*budget).saturating_sub(out.len());
    out
}

/// Extract the skill folder of a parsed source archive into a temporary
/// directory so fingerprints and diffs share one code path with staged
/// Marketplace content.
pub(crate) fn extract_folder(
    archive: &SourceArchive,
    folder: &str,
) -> Result<tempfile::TempDir, AppError> {
    let directory = tempfile::Builder::new()
        .prefix("skills-box-update-target-")
        .tempdir()
        .map_err(|error| AppError::update_preview_failed(error.to_string()))?;
    let root = directory.path();
    let mut directories = BTreeSet::new();
    let mut links = Vec::new();
    let invalid_path = |path: &Path| {
        AppError::update_preview_failed(tr!(
            "update.changes.invalid_target_path",
            path = path.display()
        ))
    };
    let failed = |error: std::io::Error| AppError::update_preview_failed(error.to_string());
    // No extraction write can traverse an archive link. Create each distinct
    // directory once so the filesystem can also detect aliases on disk.
    for entry in archive.folder_entries(folder) {
        let relative = &entry.relative;
        if relative.is_empty()
            || relative.starts_with('/')
            || relative
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(invalid_path(Path::new(relative)));
        }
        let relative = Path::new(relative);
        let mut parent = root.to_path_buf();
        for part in relative.parent().into_iter().flat_map(Path::components) {
            parent.push(part);
            if directories.insert(parent.clone()) {
                fs::create_dir(&parent).map_err(failed)?;
            }
        }
        let path = root.join(relative);
        if let Some(target) = entry.symlink {
            if Path::new(&target).is_absolute()
                || project_path::lexical(root, &parent.join(&target)).is_err()
            {
                return Err(invalid_path(relative));
            }
            links.push((path, target));
        } else if let Some(content) = entry.content {
            let mut file = fs::File::create_new(&path).map_err(failed)?;
            file.write_all(content).map_err(failed)?;
            crate::fsutil::set_executable_permission(&file, entry.executable).map_err(failed)?;
        }
    }
    if !links.is_empty() {
        for (path, target) in &links {
            let resolved_target = path.with_file_name(target);
            if resolved_target.is_dir() {
                crate::fsutil::create_dir_link(Path::new(target), path).map_err(failed)?;
            } else {
                crate::fsutil::create_file_link(Path::new(target), path).map_err(failed)?;
            }
        }
        let physical_root = crate::fsutil::canonicalize(root).map_err(failed)?;
        for (path, target) in links {
            let destination = path.with_file_name(target);
            project_path::resolve(&destination, &physical_root, Existence::AllowMissing)
                .map_err(|_| invalid_path(path.strip_prefix(root).unwrap_or(&path)))?;
        }
    }
    Ok(directory)
}

pub(crate) fn local_fingerprint(root: &Path) -> Result<String, AppError> {
    Ok(fingerprint_folder(root)
        .map_err(AppError::skill_fingerprint_failed)?
        .content_hash)
}

/// Fail a reported success whose written folder no longer matches the
/// confirmed preview target.
pub(crate) fn verify_target_fingerprint(canonical: &Path, expected: &str) -> Result<(), AppError> {
    let actual = local_fingerprint(canonical)?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(AppError::verify_failed(
            tr!("update.changes.fingerprint_mismatch"),
        ))
    }
}

#[cfg(test)]
mod tests;
