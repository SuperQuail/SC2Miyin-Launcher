//! Round-trip a metadata-free campaign through the authoring and player APIs.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use miyin_core::dev::patch_workspace::{self as author, HashMode, TrackedPath, WorkspaceSpec};
use miyin_core::library::{self, ImportMode, Library, VariantChanges, incremental_patch as patch};
use miyin_core::sc2::{DiscoverySource, Installation};
use sha2::{Digest, Sha256};

const OLD: &[u8] = b"old mod";
const NEW: &[u8] = b"new mod contents";
const REMOVED: &[u8] = b"retired map";
const MAIN: &[u8] = b"main map";
const EXTRA: &[u8] = b"extra map";
const DEFERRED: &[u8] = b"deferred map";

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, bytes).unwrap();
}

fn tree(root: &Path, prefixes: &[String]) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for prefix in prefixes {
        let start = root.join(prefix);
        if !start.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(start) {
            let entry = entry.unwrap();
            assert!(entry.file_type().is_dir() || entry.file_type().is_file());
            if entry.file_type().is_file() {
                let path = entry.path().strip_prefix(root).unwrap().to_str().unwrap();
                files.insert(path.replace('\\', "/"), fs::read(entry.path()).unwrap());
            }
        }
    }
    files
}

fn verify(root: &Path, prefixes: &[String], expected: &[(&str, &[u8])], label: &str) {
    let actual = tree(root, prefixes);
    for (path, bytes) in &actual {
        println!("{label} {path} {} {:x}", bytes.len(), Sha256::digest(bytes));
    }
    assert_eq!(
        actual,
        expected
            .iter()
            .map(|&(p, b)| (p.into(), b.into()))
            .collect(),
        "{label}"
    );
}

fn mount(
    library: &Library,
    installation: &Installation,
    id: &str,
    prefixes: &[String],
    expected: &[(&str, &[u8])],
    label: &str,
) {
    verify(&installation.root, prefixes, &[], "before activation");
    let plan = library::preview(library, installation, "custom", id).unwrap();
    assert!(plan.overwrite.is_empty() && plan.takeover.is_empty() && plan.delete.is_empty());
    assert!(!plan.add.is_empty());
    for entry in &plan.add {
        assert!(
            prefixes
                .iter()
                .any(|p| entry.target.starts_with(&format!("{p}/")))
        );
    }
    assert!(
        library::activate(library, installation, "custom", Some(id))
            .unwrap()
            .is_empty()
    );
    verify(&installation.root, prefixes, expected, label);
}

fn unmount(library: &Library, installation: &Installation, prefixes: &[String]) {
    assert!(
        library::activate(library, installation, "custom", None)
            .unwrap()
            .is_empty()
    );
    verify(&installation.root, prefixes, &[], "after deactivation");
    for prefix in prefixes {
        assert!(
            !installation.root.join(prefix).exists(),
            "empty namespace left behind: {prefix}"
        );
    }
}

fn exercise(work: &Path, installation: &Installation, namespace: &str) {
    let map_prefix = format!("Maps/{namespace}");
    let mod_prefix = format!("Mods/{namespace}");
    let prefixes = [map_prefix.clone(), mod_prefix.clone()];
    for prefix in &prefixes {
        let target = installation.root.join(prefix);
        assert_eq!(
            fs::symlink_metadata(target).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }
    let main = format!("{map_prefix}/Main.SC2Map");
    let removed = format!("{map_prefix}/Retired.SC2Map");
    let extra = format!("{map_prefix}/Extra.SC2Map");
    let deferred = format!("{map_prefix}/Deferred.SC2Map");
    let unit = format!("{mod_prefix}/Fixture.SC2Mod/Base.SC2Data/GameData/UnitData.xml");
    let package = work.join(namespace);
    let source = work.join("author");
    for root in [&package, &source] {
        put(root, &main, MAIN);
        put(root, &removed, REMOVED);
        put(root, &unit, OLD);
    }
    let baseline = [
        (main.as_str(), MAIN),
        (removed.as_str(), REMOVED),
        (unit.as_str(), OLD),
    ];
    let middle = [
        (main.as_str(), MAIN),
        (extra.as_str(), EXTRA),
        (unit.as_str(), NEW),
    ];
    let latest = [
        middle[0],
        middle[1],
        middle[2],
        (deferred.as_str(), DEFERRED),
    ];
    let index = work.join("baseline.json");
    author::initialize(
        &index,
        &WorkspaceSpec {
            mod_name: namespace.into(),
            source_root: source.clone(),
            selections: vec![TrackedPath {
                path: String::new(),
                is_dir: true,
            }],
            remaps: vec![],
        },
        "1.0.0",
    )
    .unwrap();
    put(&source, &unit, NEW);
    put(&source, &extra, EXTRA);
    put(&source, &deferred, DEFERRED);
    fs::remove_file(source.join(&removed)).unwrap();
    let a = work.join("first.zip");
    let b = work.join("second.zip");
    let c = work.join("third.zip");
    let full = work.join("full.zip");
    let broken = work.join("broken-chain.zip");
    let preview = author::preview(&index, "1.1.0", HashMode::Strict).unwrap();
    assert_eq!(preview.writes.len(), 3);
    let selected = author::export_selected_patch(
        &index,
        "1.1.0",
        HashMode::Strict,
        &a,
        Some(&[unit.clone(), extra.clone(), removed.clone()]),
    )
    .unwrap();
    assert_eq!(selected.writes.len(), 2);
    assert_eq!(selected.deletes, std::slice::from_ref(&removed));
    let next = author::export_patch(&index, "1.2.0", HashMode::Strict, &b).unwrap();
    assert_eq!(
        next.writes.iter().map(|w| &w.path).collect::<Vec<_>>(),
        [&deferred]
    );
    put(&source, &unit, b"third mod");
    author::export_patch(&index, "1.3.0", HashMode::Strict, &c).unwrap();
    author::export_aggregate(&[a.clone(), b], &[], &full).unwrap();
    let chain = author::export_aggregate(&[a.clone(), c], &[], &broken).unwrap();
    assert_eq!(chain.patches.len(), 1);
    assert_eq!(chain.plans[0].from_version, "1.2.0");

    let library = Library::new(work.join("library"));
    let variant = library::import_for_installation(
        &library,
        installation,
        &package,
        "custom",
        ImportMode::Rename,
        None,
        None,
    )
    .unwrap()
    .variant;
    let id = &variant.id;
    let imported = library.slot_dir("custom").join(id);
    assert_eq!(variant.name, namespace);
    assert_eq!(variant.version, None);
    assert!(!imported.join("metadata.json").exists());
    verify(&imported, &prefixes, &baseline, "imported");
    assert!(patch::targets(&library, &a).unwrap().unwrap().1.is_empty());
    let error = patch::apply(&library, &a, "custom", id, None, None).unwrap_err();
    assert!(error.to_string().contains("未记录版本号"), "{error}");
    verify(&imported, &prefixes, &baseline, "unversioned refusal");
    library::update_variant(
        &library,
        "custom",
        id,
        VariantChanges {
            version: Some("1.0.0".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let read_version = || library.variant("custom", id).unwrap().version;
    let before = fs::read(library.index_path()).unwrap();
    assert!(
        patch::targets(&library, &broken)
            .unwrap()
            .unwrap()
            .1
            .is_empty()
    );
    assert!(patch::apply(&library, &broken, "custom", id, None, None).is_err());
    let invalid = work.join("invalid.zip");
    fs::write(&invalid, b"not a ZIP").unwrap();
    assert!(patch::apply(&library, &invalid, "custom", id, None, None).is_err());
    assert_eq!(before, fs::read(library.index_path()).unwrap());
    verify(
        &imported,
        &prefixes,
        &baseline,
        "invalid and broken-chain refusal",
    );

    mount(
        &library,
        installation,
        id,
        &prefixes,
        &baseline,
        "mounted baseline",
    );
    let active_before = fs::read(library.index_path()).unwrap();
    assert!(
        patch::apply(&library, &a, "custom", id, None, None)
            .unwrap_err()
            .to_string()
            .contains("先停用")
    );
    assert_eq!(active_before, fs::read(library.index_path()).unwrap());
    verify(&installation.root, &prefixes, &baseline, "active refusal");
    unmount(&library, installation, &prefixes);
    let targets = patch::targets(&library, &a).unwrap().unwrap().1;
    assert_eq!(targets[0].target_versions, ["1.1.0"]);
    let preview = patch::preview(&library, &a, "custom", id, None).unwrap();
    assert_eq!(preview.existing_bytes, (OLD.len() + REMOVED.len()) as u64);
    assert_eq!(preview.entries.len(), 3);
    for (path, action) in [
        (&unit, patch::PatchAction::Replace),
        (&extra, patch::PatchAction::Add),
        (&removed, patch::PatchAction::Delete),
    ] {
        assert!(
            preview
                .entries
                .iter()
                .any(|e| &e.path == path && e.action == action)
        );
    }
    let applied = patch::apply(&library, &a, "custom", id, None, None).unwrap();
    assert_eq!(read_version().as_deref(), Some("1.1.0"));
    let backup = applied.backup.unwrap();
    let archived = library
        .root()
        .join("version-backups/custom")
        .join(id)
        .join(&backup.id)
        .join("files");
    verify(
        &archived,
        &prefixes,
        &[baseline[1], baseline[2]],
        "single backup",
    );
    verify(&imported, &prefixes, &middle, "single applied");
    mount(
        &library,
        installation,
        id,
        &prefixes,
        &middle,
        "mounted single patch",
    );
    assert!(patch::restore_backup(&library, "custom", id, &backup.id).is_err());
    unmount(&library, installation, &prefixes);
    patch::restore_backup(&library, "custom", id, &backup.id).unwrap();
    assert_eq!(read_version().as_deref(), Some("1.0.0"));
    verify(&imported, &prefixes, &baseline, "single rollback");
    let plan = patch::preview(&library, &full, "custom", id, Some("1.1.0")).unwrap();
    assert_eq!(plan.entries.len(), 3);
    assert_eq!(plan.target_versions, ["1.1.0", "1.2.0"]);
    let applied = patch::apply(&library, &full, "custom", id, None, None).unwrap();
    assert_eq!(read_version().as_deref(), Some("1.2.0"));
    assert!(!imported.join("metadata.json").exists());
    verify(&imported, &prefixes, &latest, "aggregate applied");
    mount(
        &library,
        installation,
        id,
        &prefixes,
        &latest,
        "mounted aggregate",
    );
    unmount(&library, installation, &prefixes);
    patch::restore_backup(&library, "custom", id, &applied.backup.unwrap().id).unwrap();
    assert!(
        patch::list_backups(&library, "custom", id)
            .unwrap()
            .is_empty()
    );
    verify(&imported, &prefixes, &baseline, "aggregate rollback");
    assert_eq!(read_version().as_deref(), Some("1.0.0"));
    mount(
        &library,
        installation,
        id,
        &prefixes,
        &baseline,
        "mounted rolled-back baseline",
    );
    unmount(&library, installation, &prefixes);
}

#[test]
fn metadata_free_campaign_patch_lifecycle() {
    if !miyin_core::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let game = temp.path().join("game");
    put(&game, "StarCraft II.exe", b"");
    miyin_core::sc2::test_support::write_install_markers(&game);
    let mut installation = Installation::from_root(&game, DiscoverySource::Manual).unwrap();
    installation.documents_root = None;
    exercise(temp.path(), &installation, "PatchFixture");
}
