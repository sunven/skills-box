//! Content fingerprint evaluation shared by global Git and project checks.

use super::archive::SourceArchive;
use super::content_hash::{self, FolderHashError};
use super::skill_folder;
use crate::inventory::UpdateState;
use crate::tr;

#[derive(Debug, Clone)]
pub(crate) struct ContentTarget {
    pub name: String,
    pub skill_path: String,
    pub lock_hash: String,
    pub hash_version: content_hash::HashVersion,
}

pub(crate) struct Evaluation {
    pub state: UpdateState,
    pub remote_hash: Option<String>,
    pub note: Option<String>,
}

pub(crate) fn evaluate_target(target: &ContentTarget, archive: &SourceArchive) -> Evaluation {
    let Some(folder) = skill_folder(archive, &target.skill_path) else {
        return Evaluation {
            state: UpdateState::PathMissing,
            remote_hash: None,
            note: Some(tr!("update.check.skill_path_missing")),
        };
    };
    let entries = archive.hash_files_under(&folder, target.hash_version);
    match entries.and_then(|entries| target.hash_version.hash_entries(entries)) {
        Ok(remote_hash) => {
            let state = if remote_hash.eq_ignore_ascii_case(&target.lock_hash) {
                UpdateState::Current
            } else {
                UpdateState::Update
            };
            Evaluation {
                state,
                remote_hash: Some(remote_hash),
                note: None,
            }
        }
        Err(FolderHashError::UnsupportedPath(detail)) => Evaluation {
            state: UpdateState::Unknown,
            remote_hash: None,
            note: Some(tr!(
                "update.check.fingerprint_unavailable",
                detail = &detail
            )),
        },
        Err(FolderHashError::Io(detail)) => Evaluation {
            state: UpdateState::Unknown,
            remote_hash: None,
            note: Some(tr!("update.check.source_read_failed", detail = &detail)),
        },
    }
}
