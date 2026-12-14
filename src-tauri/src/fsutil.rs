//! Atomic file replacement shared by persisted records and caches.

use crate::tr;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Write `bytes` beside `path`, then rename into place. Parent directories are
/// created; a failed write or rename removes the temp file. No flush: use this
/// for state the app can recompute (baselines, caches, progress records).
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent();
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    let temp = temp_path(path);
    let written = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Same replacement, but flushed to disk before and after the rename. Use this
/// where a lost write blocks the user: a zero-length lock or registry reads as
/// corrupt and refuses every mutation until it is deleted by hand.
pub(crate) fn write_atomic_durable(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent();
    if let Some(parent) = parent {
        fs::create_dir_all(parent)?;
    }
    let temp = temp_path(path);
    let written = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    // Best effort: not every filesystem supports flushing a directory, and the
    // rename has already been observed by readers.
    if let Some(parent) = parent {
        if let Ok(directory) = fs::File::open(parent) {
            let _ = directory.sync_all();
        }
    }
    Ok(())
}

fn temp_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        ".tmp-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Atomic replacement for private state: refuses to replace a non-regular
/// file, writes through a `0o600` temp file and syncs before renaming.
pub(crate) fn write_atomic_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(io::Error::other("private state must be a regular file"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("missing parent"))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Options for recursive symlink-preserving directory copies.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CopyTreeOptions {
    /// Reject non-regular/non-dir/non-symlink entries instead of skipping them.
    pub strict_file_types: bool,
    /// Copy source directory permissions onto each created destination directory.
    pub preserve_dir_permissions: bool,
}

/// Recursive copy that preserves symlinks as symlinks and regular file permissions.
pub(crate) fn copy_tree(
    source: &Path,
    destination: &Path,
    options: CopyTreeOptions,
) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    let mut entries = fs::read_dir(source)?.collect::<Result<Vec<_>, io::Error>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let file_type = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if file_type.is_symlink() {
            let link = fs::read_link(entry.path())?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(link, target)?;
        } else if file_type.is_dir() {
            copy_tree(&entry.path(), &target, options)?;
        } else if file_type.is_file() {
            fs::copy(entry.path(), &target)?;
        } else if options.strict_file_types {
            return Err(io::Error::other(tr!("task.copy.unsupported_file_type")));
        }
    }
    if options.preserve_dir_permissions {
        fs::set_permissions(destination, fs::metadata(source)?.permissions())?;
    }
    Ok(())
}

/// Publish a complete directory without ever replacing an existing entry.
pub(crate) fn rename_directory_new(source: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let source = CString::new(source.as_os_str().as_bytes())?;
        let destination = CString::new(destination.as_os_str().as_bytes())?;
        // SAFETY: both paths are owned, NUL-terminated strings and the call
        // borrows their pointers only until it returns.
        let result = unsafe {
            #[cfg(target_os = "macos")]
            {
                libc::renamex_np(source.as_ptr(), destination.as_ptr(), libc::RENAME_EXCL)
            }
            #[cfg(target_os = "linux")]
            {
                libc::renameat2(
                    libc::AT_FDCWD,
                    source.as_ptr(),
                    libc::AT_FDCWD,
                    destination.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            }
        };
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (source, destination);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            tr!("fsutil.unsupported_publish"),
        ))
    }
}
