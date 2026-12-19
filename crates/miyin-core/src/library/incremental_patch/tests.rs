use std::fs::{self, File};
use std::io::Write;

use sha2::{Digest, Sha256};

use super::*;
use crate::dev::patch_workspace::{PATCH_MANIFEST, PatchManifest, PatchWrite, export_aggregate};

fn bundle(path: &Path, from: &str, to: &str, writes: &[(&str, &[u8])], deletes: &[&str]) {
    let manifest = PatchManifest {
        format: 1,
        mod_name: "测试改版".into(),
        from_version: from.into(),
        to_version: to.into(),
        writes: writes
            .iter()
            .map(|(path, bytes)| PatchWrite {
                path: (*path).into(),
                size: bytes.len() as u64,
                sha256: format!("{:x}", Sha256::digest(bytes)),
            })
            .collect(),
        deletes: deletes.iter().map(|path| (*path).into()).collect(),
    };
    zip(path, &manifest, writes);
}

fn zip(path: &Path, manifest: &PatchManifest, writes: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file(PATCH_MANIFEST, options).unwrap();
    zip.write_all(&serde_json::to_vec(manifest).unwrap())
        .unwrap();
    for (path, bytes) in writes {
        zip.start_file(format!("payload/{path}"), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn fixture(base: &Path) -> (Library, PathBuf) {
    let library = Library::new(base.join("library"));
    let root = library.slot_dir("custom").join("fixture");
    fs::create_dir_all(&root).unwrap();
    let mut index = library.index();
    index
        .slots
        .entry("custom".into())
        .or_default()
        .variants
        .push(Variant {
            id: "fixture".into(),
            name: "测试改版".into(),
            version: Some("1.0.0".into()),
            ..Variant::default()
        });
    library.save_index(&index).unwrap();
    (library, root)
}

#[test]
fn aggregate_prefix_counts_each_original_file_once_and_backup_restores_it() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let (library, root) = fixture(temp.path());
    fs::write(root.join("keep.txt"), b"unchanged").unwrap();
    fs::write(root.join("modify.txt"), b"old").unwrap();
    fs::write(root.join("removed.txt"), b"gone").unwrap();
    let a = temp.path().join("a.zip");
    let b = temp.path().join("b.zip");
    let aggregate = temp.path().join("aggregate.zip");
    bundle(
        &a,
        "1.0.0",
        "1.1.0",
        &[("modify.txt", b"middle"), ("New.SC2Map", b"map")],
        &["removed.txt"],
    );
    bundle(
        &b,
        "1.1.0",
        "1.2.0",
        &[("modify.txt", b"new")],
        &["New.SC2Map"],
    );
    export_aggregate(&[a, b], &["1.0.0".into(), "1.1.0".into()], &aggregate).unwrap();
    let (package, targets) = targets(&library, &aggregate).unwrap().unwrap();
    assert_eq!(package.latest_version, "1.2.0");
    assert_eq!(targets[0].target_versions, ["1.1.0", "1.2.0"]);
    let latest = preview(&library, &aggregate, "custom", "fixture", None).unwrap();
    assert_eq!(latest.target_version, "1.2.0");
    assert_eq!(latest.existing_bytes, 7);
    assert_eq!(latest.entries.len(), 2);
    let applied = apply(
        &library,
        &aggregate,
        "custom",
        "fixture",
        Some("1.1.0"),
        None,
    )
    .unwrap();
    let backup = applied.backup.unwrap();
    assert_eq!(backup.size_bytes, 7);
    assert_eq!(fs::read(root.join("modify.txt")).unwrap(), b"middle");
    assert!(!root.join("removed.txt").exists());
    assert_eq!(library.variant("custom", "fixture").unwrap().map_count, 1);
    assert_eq!(
        list_backups(&library, "custom", "fixture").unwrap()[0].id,
        backup.id
    );
    restore_backup(&library, "custom", "fixture", &backup.id).unwrap();
    assert_eq!(fs::read(root.join("modify.txt")).unwrap(), b"old");
    assert_eq!(fs::read(root.join("removed.txt")).unwrap(), b"gone");
    assert_eq!(fs::read(root.join("keep.txt")).unwrap(), b"unchanged");
    assert!(!root.join("New.SC2Map").exists());
    assert_eq!(
        library
            .variant("custom", "fixture")
            .unwrap()
            .version
            .as_deref(),
        Some("1.0.0")
    );
    assert!(
        list_backups(&library, "custom", "fixture")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn exactly_fifty_mb_requires_choice_and_discard_leaves_no_backup() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let (library, root) = fixture(temp.path());
    File::create(root.join("large.txt"))
        .unwrap()
        .set_len(BACKUP_THRESHOLD)
        .unwrap();
    let patch = temp.path().join("patch.zip");
    bundle(&patch, "1.0.0", "1.1.0", &[], &["large.txt"]);
    let plan = preview(&library, &patch, "custom", "fixture", None).unwrap();
    assert_eq!(plan.existing_bytes, 50_000_000);
    assert_eq!(plan.backup_policy, BackupPolicy::ChoiceRequired);
    assert!(apply(&library, &patch, "custom", "fixture", None, None).is_err());
    assert!(root.join("large.txt").exists());
    let result = apply(
        &library,
        &patch,
        "custom",
        "fixture",
        None,
        Some(BackupChoice::Discard),
    )
    .unwrap();
    assert!(result.backup.is_none());
    assert!(!root.join("large.txt").exists());
}

#[test]
fn rejects_tampered_payload_and_restores_files_when_index_write_fails() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let (library, root) = fixture(temp.path());
    fs::write(root.join("original.txt"), b"old").unwrap();
    let patch = temp.path().join("patch.zip");
    zip(
        &patch,
        &PatchManifest {
            format: 1,
            mod_name: "测试改版".into(),
            from_version: "1.0.0".into(),
            to_version: "1.1.0".into(),
            writes: vec![PatchWrite {
                path: "original.txt".into(),
                sha256: "0".repeat(64),
                size: 3,
            }],
            deletes: Vec::new(),
        },
        &[("original.txt", b"new")],
    );
    assert!(
        apply(&library, &patch, "custom", "fixture", None, None)
            .unwrap_err()
            .to_string()
            .contains("SHA-256")
    );
    bundle(
        &patch,
        "1.0.0",
        "1.1.0",
        &[("original.txt", b"new"), ("nested/added.txt", b"data")],
        &[],
    );
    fs::create_dir(library.index_path().with_extension("tmp")).unwrap();
    assert!(apply(&library, &patch, "custom", "fixture", None, None).is_err());
    assert_eq!(fs::read(root.join("original.txt")).unwrap(), b"old");
    assert!(!root.join("nested").exists());
    assert_eq!(
        library
            .variant("custom", "fixture")
            .unwrap()
            .version
            .as_deref(),
        Some("1.0.0")
    );
    assert!(
        list_backups(&library, "custom", "fixture")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn regular_zip_provides_the_listing_for_campaign_inspection() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("战役.zip");
    let mut zip = zip::ZipWriter::new(File::create(&file).unwrap());
    zip.start_file("地图.SC2Map", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"map").unwrap();
    zip.finish().unwrap();
    let entries = full_import_listing(&file).unwrap().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "地图.SC2Map");
    assert_eq!(entries[0].size, 3);
    assert!(inspect(&file).unwrap().is_none());
    assert!(full_import_listing(temp.path()).unwrap().is_none());
}

#[test]
fn complete_package_update_rejects_incremental_zip_before_removing_existing_version() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    use crate::sc2::{DiscoverySource, Installation};

    let temp = tempfile::tempdir().unwrap();
    let (library, root) = fixture(temp.path());
    fs::write(root.join("original.txt"), b"original").unwrap();
    let game = temp.path().join("game");
    fs::create_dir(&game).unwrap();
    crate::sc2::test_support::write_install_markers(&game);
    let installation = Installation::from_root(&game, DiscoverySource::Manual).unwrap();
    let patch = temp.path().join("patch.zip");
    bundle(&patch, "1.0.0", "1.1.0", &[("New.SC2Map", b"map")], &[]);

    let error = crate::library::replace_variant_with_password(
        &library,
        &installation,
        "custom",
        "fixture",
        &patch,
        None,
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("请通过「导入战役包」应用增量补丁")
    );
    assert_eq!(fs::read(root.join("original.txt")).unwrap(), b"original");
    assert_eq!(
        library
            .variant("custom", "fixture")
            .unwrap()
            .version
            .as_deref(),
        Some("1.0.0")
    );
}

#[test]
fn rejects_conflicts_and_private_panel_paths() {
    let temp = tempfile::tempdir().unwrap();
    let (library, _) = fixture(temp.path());
    let patch = temp.path().join("patch.zip");
    for writes in [
        vec![("Dir/a", b"a".as_slice()), ("dir/b", b"b".as_slice())],
        vec![(".miyin-data/private.txt", b"x".as_slice())],
        vec![("COM1.txt", b"x".as_slice())],
    ] {
        bundle(&patch, "1.0.0", "1.1.0", &writes, &[]);
        assert!(preview(&library, &patch, "custom", "fixture", None).is_err());
    }
}
