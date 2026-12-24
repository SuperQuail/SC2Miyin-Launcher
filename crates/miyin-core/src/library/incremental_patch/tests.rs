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
    let retained = crate::library::versions::list(&library, "custom", "fixture").unwrap();
    assert_eq!(retained.history[0].version.as_deref(), Some("1.1.0"));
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
            .contains("请在「管理此 Mod → 版本管理」导入增量更新包")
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
fn author_notes_follow_patch_and_rollback() {
    let temp = tempfile::tempdir().unwrap();
    let (library, _) = fixture(temp.path());
    let patch = temp.path().join("notes.zip");
    bundle(&patch, "1.0.0", "1.1.0", &[("README.md", b"-test")], &[]);
    let result = apply(&library, &patch, "custom", "fixture", None, None).unwrap();
    let notes = library.variant_author_notes("custom", "fixture").unwrap();
    assert_eq!(notes[0].text, "-test");
    restore_backup(&library, "custom", "fixture", &result.backup.unwrap().id).unwrap();
    let restored = library.variant("custom", "fixture").unwrap();
    assert_eq!(restored.note_files, Some(vec![]));
    assert!(
        library
            .variant_author_notes("custom", "fixture")
            .unwrap()
            .is_empty()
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

#[test]
fn versions_reject_wrong_baseline_and_preserve_both_directions() {
    exercise_versions(false);
}

#[test]
fn split_zip_versions_round_trip() {
    exercise_versions(true);
}

fn exercise_versions(split: bool) {
    use crate::library::versions::{self as history, Action};
    use crate::sc2::{DiscoverySource, Installation};
    let tmp = tempfile::tempdir().unwrap();
    let game = tmp.path().join("game");
    fs::create_dir(&game).unwrap();
    crate::sc2::test_support::write_install_markers(&game);
    let mut install = Installation::from_root(&game, DiscoverySource::Manual).unwrap();
    install.documents_root = None;
    let (lib, root) = fixture(tmp.path());
    fs::write(root.join("untouched.SC2Mod"), "same").unwrap();
    fs::write(root.join("replace.SC2Map"), "old").unwrap();
    fs::write(root.join("delete.txt"), "old").unwrap();
    let path = tmp.path().join("delta.zip");
    bundle(&path, "1.1.0", "1.2.0", &[("replace.SC2Map", b"new")], &[]);
    let inspect = || history::preview(&lib, "custom", "fixture", &path);
    assert!(inspect().is_err());
    bundle(
        &path,
        "1.0.0",
        "1.1.0",
        &[("replace.SC2Map", b"new"), ("manual.pdf", b"manual")],
        &["delete.txt"],
    );
    let path = if split {
        let data = fs::read(&path).unwrap();
        for (i, chunk) in data.chunks(128).enumerate() {
            fs::write(path.with_extension(format!("zip.{:03}", i + 1)), chunk).unwrap();
        }
        path.with_extension("zip.001")
    } else {
        path
    };
    let inspect = || history::preview(&lib, "custom", "fixture", &path);
    let preview = inspect().unwrap();
    assert!(preview.incremental);
    assert_eq!((preview.writes, preview.deletes), (2, 1));
    let list = || history::list(&lib, "custom", "fixture").unwrap();
    let apply = |action, path| {
        history::manage(
            &lib,
            &install,
            "custom",
            "fixture",
            &list().current.id,
            action,
            path,
        )
        .unwrap()
    };
    apply(Action::Import { preview }, Some(&path));
    assert_eq!(lib.doc_bytes("custom", "fixture").unwrap(), b"manual");
    assert!(inspect().is_err());
    for (version, content) in [("1.0.0", "old"), ("1.1.0", "new")] {
        let id = list().history[0].id.clone();
        apply(Action::Switch { id }, None);
        assert_eq!(list().current.version.as_deref(), Some(version));
        assert_eq!(
            fs::read_to_string(root.join("replace.SC2Map")).unwrap(),
            content
        );
        assert_eq!(root.join("delete.txt").exists(), content == "old");
        assert_eq!(root.join("manual.pdf").exists(), content == "new");
        assert_eq!(
            fs::read_to_string(root.join("untouched.SC2Mod")).unwrap(),
            "same"
        );
    }
}

#[test]
fn active_update_keeps_live_maps_notes_and_history_together() {
    use crate::library::{
        ImportMode, activate, import,
        versions::{self as history, Action},
    };
    use crate::sc2::{DiscoverySource, Installation};
    let tmp = tempfile::tempdir().unwrap();
    let game = tmp.path().join("game");
    fs::create_dir(&game).unwrap();
    crate::sc2::test_support::write_install_markers(&game);
    let mut install = Installation::from_root(&game, DiscoverySource::Manual).unwrap();
    install.documents_root = None;
    let lib = Library::new(tmp.path().join("library"));
    let original = tmp.path().join("package");
    fs::create_dir_all(original.join("maps")).unwrap();
    fs::write(
        original.join("metadata.txt"),
        "title=测试改版\ncampaign=wol\nversion=1.0.0\n",
    )
    .unwrap();
    fs::write(original.join("maps/story.SC2Map"), "one").unwrap();
    fs::write(original.join("说明.txt"), "旧版说明").unwrap();
    let id = import(&lib, &original, "wol", ImportMode::Rename)
        .unwrap()
        .id;
    activate(&lib, &install, "wol", Some(&id)).unwrap();
    let path = tmp.path().join("update.zip");
    bundle(
        &path,
        "1.0.0",
        "1.1.0",
        &[
            ("maps/story.SC2Map", b"two"),
            ("作者指令.txt", "-help 新增指令".as_bytes()),
        ],
        &["说明.txt"],
    );
    let list = || history::list(&lib, "wol", &id).unwrap();
    let apply = |action, source| {
        history::manage(
            &lib,
            &install,
            "wol",
            &id,
            &list().current.id,
            action,
            source,
        )
        .unwrap()
    };
    let check = |map: &str, note: &str| {
        assert_eq!(
            fs::read_to_string(install.campaign_maps_root.join("story.SC2Map")).unwrap(),
            map
        );
        assert_eq!(
            lib.index().slots["wol"].active.as_deref(),
            Some(id.as_str())
        );
        let notes = lib.variant_author_notes("wol", &id).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].text, note);
    };
    check("one", "旧版说明");
    let preview = history::preview(&lib, "wol", &id, &path).unwrap();
    apply(Action::Import { preview }, Some(&path));
    check("two", "-help 新增指令");
    apply(
        Action::Switch {
            id: list().history[0].id.clone(),
        },
        None,
    );
    check("one", "旧版说明");
    apply(
        Action::Switch {
            id: list().history[0].id.clone(),
        },
        None,
    );
    check("two", "-help 新增指令");
}

#[test]
fn aggregate_selected_intermediate_then_legacy_restore_keeps_active_card() {
    use crate::library::{
        ImportMode, activate, import,
        versions::{self as history, Action},
    };
    use crate::sc2::{DiscoverySource, Installation};
    let tmp = tempfile::tempdir().unwrap();
    let game = tmp.path().join("game");
    fs::create_dir(&game).unwrap();
    crate::sc2::test_support::write_install_markers(&game);
    let mut installation = Installation::from_root(&game, DiscoverySource::Manual).unwrap();
    installation.documents_root = None;
    let lib = Library::new(tmp.path().join("library"));
    let data = tmp.path().join("data");
    fs::create_dir_all(data.join("maps")).unwrap();
    fs::write(
        data.join("metadata.txt"),
        "title=测试改版\ncampaign=wol\nversion=1.0.0\n",
    )
    .unwrap();
    fs::write(data.join("maps/story.SC2Map"), "one").unwrap();
    let id = import(&lib, &data, "wol", ImportMode::Rename).unwrap().id;
    let a = tmp.path().join("a.zip");
    let b = tmp.path().join("b.zip");
    let aggregate = tmp.path().join("combined.zip");
    bundle(
        &a,
        "1.0.0",
        "1.1.0",
        &[("maps/story.SC2Map", b"middle")],
        &[],
    );
    bundle(&b, "1.1.0", "1.2.0", &[("maps/story.SC2Map", b"new")], &[]);
    export_aggregate(
        &[a, b.clone()],
        &["1.0.0".into(), "1.1.0".into()],
        &aggregate,
    )
    .unwrap();
    let preview = history::preview_selected(&lib, "wol", &id, &aggregate, Some("1.1.0")).unwrap();
    assert_eq!(preview.version, "1.1.0");
    assert_eq!(preview.targets, ["1.1.0", "1.2.0"]);
    let before = history::list(&lib, "wol", &id).unwrap();
    history::manage(
        &lib,
        &installation,
        "wol",
        &id,
        &before.current.id,
        Action::Import { preview },
        Some(&aggregate),
    )
    .unwrap();
    let root = lib.slot_dir("wol").join(&id);
    assert_eq!(fs::read(root.join("maps/story.SC2Map")).unwrap(), b"middle");
    let old_backup = apply(&lib, &b, "wol", &id, None, None)
        .unwrap()
        .backup
        .unwrap();
    activate(&lib, &installation, "wol", Some(&id)).unwrap();
    let game_map = installation.campaign_maps_root.join("story.SC2Map");
    assert_eq!(fs::read(&game_map).unwrap(), b"new");
    restore_for_installation(&lib, Some(&installation), "wol", &id, &old_backup.id).unwrap();
    assert_eq!(fs::read(game_map).unwrap(), b"middle");
    let state = history::list(&lib, "wol", &id).unwrap();
    assert_eq!(state.current.version.as_deref(), Some("1.1.0"));
    assert_eq!(state.history.len(), 2);
    assert!(
        state
            .history
            .iter()
            .any(|v| v.version.as_deref() == Some("1.2.0"))
    );
}
