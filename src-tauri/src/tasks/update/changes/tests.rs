use super::*;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::io::Write;
use std::path::PathBuf;

fn write(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn temp_dirs() -> (tempfile::TempDir, tempfile::TempDir) {
    (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap())
}

#[test]
fn reports_added_modified_and_removed_files() {
    let (local, target) = temp_dirs();
    write(
        &local.path().join("SKILL.md"),
        b"---\nname: alpha\n---\nold\n",
    );
    write(&local.path().join("scripts/run.sh"), b"#!/bin/sh\nold\n");
    write(&local.path().join("gone.md"), b"removed\n");
    write(
        &target.path().join("SKILL.md"),
        b"---\nname: alpha\n---\nnew\n",
    );
    write(&target.path().join("scripts/run.sh"), b"#!/bin/sh\nnew\n");
    write(&target.path().join("references/guide.md"), b"added\n");

    let diff = diff_folders(local.path(), target.path()).unwrap();
    assert_eq!(diff.stats.added, 1);
    assert_eq!(diff.stats.modified, 2);
    assert_eq!(diff.stats.removed, 1);
    let by_path: BTreeMap<_, _> = diff
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    assert_eq!(by_path["SKILL.md"].change, ChangeKind::Modified);
    assert_eq!(by_path["scripts/run.sh"].change, ChangeKind::Modified);
    assert_eq!(by_path["gone.md"].change, ChangeKind::Removed);
    assert_eq!(by_path["references/guide.md"].change, ChangeKind::Added);

    let skill = by_path["SKILL.md"];
    let lines = skill.lines.as_ref().expect("text diff");
    let removed = lines
        .iter()
        .find(|line| line.kind == DiffLineKind::Remove)
        .expect("removed line");
    assert_eq!(removed.old_line, Some(4));
    assert_eq!(removed.new_line, None);
    let added = lines
        .iter()
        .find(|line| line.kind == DiffLineKind::Add)
        .expect("added line");
    assert_eq!(added.new_line, Some(4));
    assert_eq!(added.old_line, None);
}

#[test]
fn identical_folders_and_installer_noise_have_no_changes() {
    let (local, target) = temp_dirs();
    for root in [local.path(), target.path()] {
        write(&root.join("SKILL.md"), b"same\n");
        write(&root.join("metadata.json"), b"{}\n");
        write(&root.join("node_modules/pkg/index.js"), b"noise");
        write(&root.join(".DS_Store"), b"noise");
    }
    let diff = diff_folders(local.path(), target.path()).unwrap();
    assert_eq!(diff.stats.added, 0);
    assert_eq!(diff.stats.modified, 0);
    assert_eq!(diff.stats.removed, 0);
    assert!(diff.files.is_empty());
}

#[test]
fn binary_content_stays_listed_with_a_reason() {
    let (local, target) = temp_dirs();
    write(&local.path().join("image.bin"), b"\x00\x01old");
    write(&target.path().join("image.bin"), b"\x00\x02new");
    let diff = diff_folders(local.path(), target.path()).unwrap();
    let file = &diff.files[0];
    assert_eq!(file.change, ChangeKind::Modified);
    assert!(file.binary);
    assert!(file.lines.is_none());
    assert!(file.note.as_deref().unwrap().contains("二进制"));
}

#[cfg(unix)]
#[test]
fn executable_bit_change_is_metadata_even_when_content_matches() {
    let (local, target) = temp_dirs();
    write(&local.path().join("scripts/run.sh"), b"#!/bin/sh\n");
    write(&target.path().join("scripts/run.sh"), b"#!/bin/sh\n");
    fs::set_permissions(
        target.path().join("scripts/run.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let diff = diff_folders(local.path(), target.path()).unwrap();
    let file = &diff.files[0];
    assert_eq!(file.change, ChangeKind::Modified);
    assert_eq!(file.metadata, vec!["执行权限已添加"]);
    assert!(file.lines.is_none());
}

#[test]
fn symlink_target_change_is_metadata() {
    let (local, target) = temp_dirs();
    write(&local.path().join("real.md"), b"same\n");
    write(&target.path().join("real.md"), b"same\n");
    crate::fsutil::test_symlink("real.md", local.path().join("link.md")).unwrap();
    crate::fsutil::test_symlink("other.md", target.path().join("link.md")).unwrap();
    let diff = diff_folders(local.path(), target.path()).unwrap();
    let file = &diff.files[0];
    assert_eq!(file.path, "link.md");
    assert_eq!(file.change, ChangeKind::Modified);
    assert!(
        file.metadata
            .iter()
            .any(|note| note.contains("符号链接目标"))
    );
}

#[test]
fn large_text_files_skip_lines_but_remain_in_the_list() {
    let (local, target) = temp_dirs();
    let large = vec![b'a'; (MAX_DIFF_FILE_BYTES + 1) as usize];
    write(&local.path().join("big.txt"), &large);
    let mut changed = vec![b'b'; (MAX_DIFF_FILE_BYTES + 1) as usize];
    changed[0] = b'a';
    write(&target.path().join("big.txt"), &changed);
    let diff = diff_folders(local.path(), target.path()).unwrap();
    let file = &diff.files[0];
    assert_eq!(file.change, ChangeKind::Modified);
    assert!(file.lines.is_none());
    assert!(file.note.as_deref().unwrap().contains("较大"));
}

#[test]
fn unified_rows_keep_hunks_with_gaps_and_line_numbers() {
    let old: Vec<String> = (1..=40).map(|line| format!("line {line}")).collect();
    let mut new = old.clone();
    new[20] = "changed".into();
    let old_refs: Vec<&str> = old.iter().map(String::as_str).collect();
    let new_refs: Vec<&str> = new.iter().map(String::as_str).collect();
    let (rows, note) = diff_lines(&old_refs, &new_refs);
    assert!(note.is_none());
    let mut budget = 1_000;
    let mut limited = false;
    let hunks = hunk_rows(rows, &mut budget, &mut limited);
    assert!(!limited);
    assert!(hunks.iter().any(|row| row.kind == DiffLineKind::Skip));
    let removed = hunks
        .iter()
        .find(|row| row.kind == DiffLineKind::Remove)
        .unwrap();
    assert_eq!((removed.old_line, removed.new_line), (Some(21), None));
    let added = hunks
        .iter()
        .find(|row| row.kind == DiffLineKind::Add)
        .unwrap();
    assert_eq!((added.old_line, added.new_line), (None, Some(21)));
    // Context above and below the change, but not the whole file.
    assert!(hunks.len() < 20);
}

fn tar_gz(entries: &[(&str, &[u8], u32, bool)]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, content, mode, symlink) in entries {
        let mut header = tar::Header::new_gnu();
        if *symlink {
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            header.set_mode(0o777);
            header
                .set_link_name(std::str::from_utf8(content).unwrap())
                .unwrap();
            header.set_cksum();
            builder
                .append_data(&mut header, format!("repo-sha/{path}"), std::io::empty())
                .unwrap();
        } else {
            header.set_size(content.len() as u64);
            header.set_mode(*mode);
            header.set_cksum();
            builder
                .append_data(
                    &mut header,
                    format!("repo-sha/{path}"),
                    std::io::Cursor::new(*content),
                )
                .unwrap();
        }
    }
    let raw = builder.into_inner().unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&raw).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn extracted_archive_matches_the_folder_fingerprint() {
    let raw = tar_gz(&[
        (
            "skills/alpha/SKILL.md",
            b"---\nname: alpha\n---\n",
            0o644,
            false,
        ),
        (
            "skills/alpha/scripts/run.sh",
            b"#!/bin/sh\necho ok\n",
            0o755,
            false,
        ),
        (
            "skills/alpha/notes/link.md",
            b"notes/target.md",
            0o777,
            true,
        ),
        (
            "skills/other/SKILL.md",
            b"---\nname: other\n---\n",
            0o644,
            false,
        ),
    ]);
    let archive = SourceArchive::from_tar_gz(&raw, Default::default()).unwrap();
    let directory = extract_folder(&archive, "skills/alpha").unwrap();
    let root = directory.path();
    assert_eq!(
        fs::read(root.join("SKILL.md")).unwrap(),
        b"---\nname: alpha\n---\n"
    );
    assert!(root.join("scripts/run.sh").exists());
    assert!(!root.join("..").join("other").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let executable = fs::metadata(root.join("scripts/run.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111
            != 0;
        assert!(executable);
    }
    assert_eq!(
        fs::read_link(root.join("notes/link.md")).unwrap(),
        PathBuf::from("notes/target.md")
    );
    let expected = fingerprint_folder(root).unwrap().content_hash;
    assert_eq!(local_fingerprint(root).unwrap(), expected);
}

#[test]
fn extraction_rejects_absolute_links() {
    let temporary = tempfile::tempdir().unwrap();
    let target = temporary.path().join("ordinary-file");
    fs::write(&target, "outside file").unwrap();
    let archive = SourceArchive::from_tar_gz(
        &tar_gz(&[(
            "skills/alpha/link.md",
            target.as_os_str().as_encoded_bytes(),
            0o777,
            true,
        )]),
        Default::default(),
    )
    .unwrap();
    assert!(extract_folder(&archive, "skills/alpha").is_err());
}

#[test]
fn extraction_rejects_a_link_and_file_at_the_same_path() {
    let archive = SourceArchive::from_tar_gz(
        &tar_gz(&[
            ("skills/alpha/notes.md", b"regular file", 0o644, false),
            ("skills/alpha/notes.md", b"SKILL.md", 0o777, true),
        ]),
        Default::default(),
    )
    .unwrap();
    assert!(extract_folder(&archive, "skills/alpha").is_err());
}
