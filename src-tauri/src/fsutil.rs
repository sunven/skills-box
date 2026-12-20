//! Cross-platform atomic file replacement, symlink/junction helpers, and file identity.

use crate::tr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Canonicalize a path while avoiding verbatim `\\?\` prefixes on Windows where
/// possible so prefix checks (`starts_with` / `strip_prefix`) and display paths
/// match normal Windows paths.
pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    #[cfg(windows)]
    {
        dunce::canonicalize(path)
    }
    #[cfg(not(windows))]
    {
        fs::canonicalize(path)
    }
}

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

/// Set owner-only (`0o600`) permissions on Unix; no-op on Windows where user
/// app-data directories are ACL-scoped to the current user.
pub(crate) fn set_private_permissions(file: &fs::File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        Ok(())
    }
}

/// Set Unix executable mode (`0o755` / `0o644`); no-op on Windows.
pub(crate) fn set_executable_permission(file: &fs::File, executable: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if executable { 0o755 } else { 0o644 };
        file.set_permissions(fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (file, executable);
        Ok(())
    }
}

/// True when the metadata carries Unix executable bits. On Windows, regular
/// files do not carry POSIX exec bits, so return `false` to match Git `100644`.
pub(crate) fn is_executable_metadata(metadata: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        false
    }
}

/// Open an existing regular file for reading without following symlinks or
/// Windows reparse points.
pub(crate) fn open_no_follow_read(path: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !metadata.is_file() {
            return Err(io::Error::other("refusing to follow symlink or reparse point"));
        }
        Ok(file)
    }
}

/// Open or create a regular file for appending without following symlinks or
/// Windows reparse points, applying `0o600` mode on Unix.
pub(crate) fn open_no_follow_append(path: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let metadata = file.metadata()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || !metadata.is_file() {
            return Err(io::Error::other("refusing to follow symlink or reparse point"));
        }
        Ok(file)
    }
}

/// Atomic replacement for private state: refuses to replace a non-regular
/// file, writes through a `0o600` temp file (on Unix) and syncs before renaming.
pub(crate) fn write_atomic_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(io::Error::other("private state must be a regular file"));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("missing parent"))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    set_private_permissions(temp.as_file())?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Windows NTFS symbolic links store the target verbatim; forward slashes `/`
/// cause `ERROR_INVALID_NAME` (os error 123) when the kernel resolves the link.
#[cfg(windows)]
fn windows_symlink_target(target: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let units: Vec<u16> = target
        .as_os_str()
        .encode_wide()
        .map(|u| if u == b'/' as u16 { b'\\' as u16 } else { u })
        .collect();
    PathBuf::from(OsString::from_wide(&units))
}

/// Create a directory link from `link` pointing to `target`.
///
/// On Unix, creates a standard symlink. On Windows, attempts a directory
/// symlink first (normalizing `/` to `\`) and falls back to an unprivileged
/// NTFS junction if symlink creation fails with `ERROR_PRIVILEGE_NOT_HELD` (1314).
pub fn create_dir_link(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        let win_target = windows_symlink_target(target);
        match std::os::windows::fs::symlink_dir(&win_target, link) {
            Ok(()) => Ok(()),
            Err(error) if error.raw_os_error() == Some(1314) => {
                let raw_target = if win_target.is_absolute() {
                    win_target
                } else if let Some(parent) = link.parent() {
                    parent.join(&win_target)
                } else {
                    win_target
                };
                let junction_target = canonicalize(&raw_target)
                    .ok()
                    .or_else(|| crate::security::normalize_absolute(&raw_target))
                    .unwrap_or(raw_target);
                junction::create(&junction_target, link)
            }
            Err(error) => Err(error),
        }
    }
}

/// Create a file symlink from `link` pointing to `target`.
pub(crate) fn create_file_link(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        let win_target = windows_symlink_target(target);
        std::os::windows::fs::symlink_file(&win_target, link)
    }
}

/// Create a symlink matching an existing symlink's kind (directory vs file).
pub(crate) fn create_link_like(
    source_link: &Path,
    target: &Path,
    destination: &Path,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = source_link;
        std::os::unix::fs::symlink(target, destination)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
        let is_dir_link = fs::symlink_metadata(source_link)
            .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY != 0)
            || fs::metadata(source_link).is_ok_and(|m| m.is_dir());
        if is_dir_link {
            create_dir_link(target, destination)
        } else {
            create_file_link(target, destination)
        }
    }
}

/// Remove a symlink or NTFS junction without following it or deleting target contents.
pub fn remove_symlink(path: impl AsRef<Path>) -> io::Result<()> {
    let path = path.as_ref();
    #[cfg(unix)]
    {
        fs::remove_file(path)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
        let metadata = fs::symlink_metadata(path)?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_DIRECTORY != 0 {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        }
    }
}

/// Stable `(device/volume, inode/file-index)` identity for a path without
/// following symlinks.
pub(crate) fn file_id(path: &Path) -> io::Result<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = fs::symlink_metadata(path)?;
        Ok((m.dev(), m.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            GetFileInformationByHandle, OPEN_EXISTING,
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: wide is NUL-terminated; handle is closed before returning.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
        // SAFETY: handle is valid and info is writable.
        let ok = unsafe { GetFileInformationByHandle(handle, info.as_mut_ptr()) };
        let last_err = io::Error::last_os_error();
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 {
            return Err(last_err);
        }
        // SAFETY: GetFileInformationByHandle returned non-zero and initialized info.
        let info = unsafe { info.assume_init() };
        let index = ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64);
        Ok((info.dwVolumeSerialNumber as u64, index))
    }
}

/// Extract stable metadata fingerprint words for change detection (`app_data`).
pub(crate) fn metadata_fingerprint_words(path: &Path, metadata: &fs::Metadata) -> [u64; 8] {
    #[cfg(unix)]
    {
        let _ = path;
        use std::os::unix::fs::MetadataExt;
        [
            metadata.dev(),
            metadata.ino(),
            metadata.len(),
            metadata.mtime() as u64,
            metadata.mtime_nsec() as u64,
            metadata.ctime() as u64,
            metadata.ctime_nsec() as u64,
            metadata.mode() as u64,
        ]
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let (vol, idx) = file_id(path).unwrap_or((0, 0));
        [
            vol,
            idx,
            metadata.file_size(),
            metadata.last_write_time(),
            0,
            metadata.creation_time(),
            0,
            metadata.file_attributes() as u64,
        ]
    }
}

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
            create_link_like(&entry.path(), &link, &target)?;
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
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
        let src: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let dst: Vec<u16> = destination
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect();
        // SAFETY: both pointers are valid NUL-terminated UTF-16 buffers. Passing
        // flags = 0 forbids replacing an existing file or directory atomically.
        let ok = unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) };
        if ok != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = (source, destination);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            tr!("fsutil.unsupported_publish"),
        ))
    }
}

/// Test helper: create a directory link (falling back to an unprivileged NTFS
/// junction on Windows for directories and broken links) or a file symlink.
pub fn test_symlink(target: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
    let target = target.as_ref();
    let link = link.as_ref();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        let resolved = if target.is_absolute() {
            target.to_path_buf()
        } else if let Some(parent) = link.parent() {
            parent.join(target)
        } else {
            target.to_path_buf()
        };
        if resolved.is_file() {
            create_file_link(target, link)
        } else {
            create_dir_link(target, link)
        }
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn dir_links_and_junctions_normalize_slashes_and_remove_without_touching_target() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("store").join("alpha");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("SKILL.md"), "# alpha\n").unwrap();

        let agent = tmp.path().join("agent").join("skills");
        fs::create_dir_all(&agent).unwrap();
        let link = agent.join("alpha");
        create_dir_link(Path::new("../../store/alpha"), &link).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(canonicalize(&link).unwrap(), canonicalize(&target).unwrap());
        assert_eq!(fs::read_to_string(link.join("SKILL.md")).unwrap(), "# alpha\n");

        remove_symlink(&link).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(target.join("SKILL.md").is_file());

        // Also explicitly verify the unprivileged NTFS junction path.
        let jlink = agent.join("alpha-junction");
        junction::create(canonicalize(&target).unwrap(), &jlink).unwrap();
        assert!(fs::symlink_metadata(&jlink).unwrap().file_type().is_symlink());
        assert_eq!(canonicalize(&jlink).unwrap(), canonicalize(&target).unwrap());
        remove_symlink(&jlink).unwrap();
        assert!(fs::symlink_metadata(&jlink).is_err());
        assert!(target.join("SKILL.md").is_file());
    }

    #[test]
    fn rename_directory_new_refuses_to_overwrite_and_file_id_tracks_replacement() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        let dst = tmp.path().join("dst");
        fs::create_dir_all(&src).unwrap();
        let src_id = file_id(&src).unwrap();
        rename_directory_new(&src, &dst).unwrap();
        assert_eq!(file_id(&dst).unwrap(), src_id);

        let other = tmp.path().join("other");
        fs::create_dir_all(&other).unwrap();
        assert_ne!(file_id(&other).unwrap(), src_id);
        assert!(rename_directory_new(&other, &dst).is_err());
        assert!(other.is_dir());
    }
}
