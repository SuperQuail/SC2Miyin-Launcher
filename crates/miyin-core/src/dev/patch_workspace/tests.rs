use std::fs::FileTimes;
use std::io::Read;

use super::*;

mod path_edits;

fn write(root: &Path, name: &str, contents: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(parent(&path)).unwrap();
    fs::write(path, contents).unwrap();
}

fn spec(root: &Path) -> WorkspaceSpec {
    WorkspaceSpec {
        mod_name: "Aeon".into(),
        source_root: root.to_owned(),
        selections: vec![
            TrackedPath {
                path: "src".into(),
                is_dir: true,
            },
            TrackedPath {
                path: "src/change.txt".into(),
                is_dir: false,
            },
            TrackedPath {
                path: "selected.txt".into(),
                is_dir: false,
            },
        ],
        remaps: vec![
            PrefixRemap {
                from: "src".into(),
                to: "Mods/例子".into(),
            },
            PrefixRemap {
                from: "src/special".into(),
                to: "Maps".into(),
            },
        ],
    }
}

fn whole_root(root: &Path) -> WorkspaceSpec {
    WorkspaceSpec {
        mod_name: "Aeon".into(),
        source_root: root.to_owned(),
        selections: vec![TrackedPath {
            path: String::new(),
            is_dir: true,
        }],
        remaps: Vec::new(),
    }
}

#[test]
#[ignore = "需要可读取的星际尖塔试点目录"]
fn star_spire_read_only_baseline() {
    let root = PathBuf::from(std::env::var_os("MIYIN_STAR_SPIRE_TEST_ROOT").expect("试点目录"));
    let temp = tempfile::tempdir().expect("临时索引目录");
    let index_path = temp.path().join("baseline.json");
    let spec = WorkspaceSpec {
        mod_name: "星际尖塔".into(),
        ..whole_root(&root)
    };
    let index = initialize(&index_path, &spec, "1.0").expect("创建基线");
    assert!(!index.files.is_empty());
    let patch = preview(&index_path, "1.1", HashMode::Fast).expect("对照基线");
    assert!(patch.writes.is_empty());
    assert!(patch.deletes.is_empty());
    println!("试点基线：{} 项文件", index.files.len());
}

#[test]
fn index_and_tree_share_root_ignore_rules_and_prune_excluded_parents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    for name in [
        "root.txt",
        "nested/root.txt",
        "nested/.miyinignore",
        "nested/note.log",
        "nested/keep.log",
        "nested/traces/a/dump.bin",
        "cache/keep.txt",
        "reopened/keep.txt",
        "reopened/skip.txt",
        "partial/keep.txt",
        "partial/skip.txt",
        "!literal.txt",
        "#literal.txt",
        "folder-only",
        "nested/folder-only/hidden.txt",
    ] {
        write(&root, name, b"body");
    }
    write(&root, "nested/.miyinignore", b"*\n");
    let rules = concat!(
        "\u{feff}# Root rules\r\n/root.txt\r\n*.log\r\n!keep.log\r\n",
        "nested/**/dump.bin\r\ncache/\r\n!cache/keep.txt\r\n",
        "reopened/\r\n!reopened/\r\nreopened/*\r\n!reopened/keep.txt\r\n",
        "partial/*\r\n!partial/keep.txt\r\n",
        "\\!literal.txt\r\n\\#literal.txt\r\nfolder-only/\r\n!.miyinignore\r\n",
    );
    write_ignore(&root, rules).unwrap();
    let mut spec = whole_root(&root);
    // Explicit, overlapping selections cannot resurrect a pruned entry.
    spec.selections.push(TrackedPath {
        path: "cache/keep.txt".into(),
        is_dir: false,
    });
    spec.remaps.push(PrefixRemap {
        from: "partial".into(),
        to: "payload".into(),
    });
    let index = initialize(&dir.path().join("index.json"), &spec, "1").unwrap();
    let expected = [
        "folder-only",
        "nested/.miyinignore",
        "nested/keep.log",
        "nested/root.txt",
        "payload/keep.txt",
        "reopened/keep.txt",
    ];
    assert_eq!(
        index.files.keys().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
    assert!(list_source_children(&root, "cache").unwrap().is_empty());

    let mut directories = vec![String::new()];
    let mut listed_files = Vec::new();
    while let Some(relative) = directories.pop() {
        for child in list_source_children(&root, &relative).unwrap() {
            if child.is_dir {
                directories.push(child.path);
            } else {
                listed_files.push(paths::remap(&spec, &child.path));
            }
        }
    }
    listed_files.sort();
    assert_eq!(listed_files, expected);
}

#[test]
fn adding_ignore_to_an_existing_index_does_not_delete_published_files() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    write(&root, "private/file.txt", b"published");
    write(&root, "delete.txt", b"published");
    let index_path = dir.path().join("index.json");
    let baseline = initialize(&index_path, &whole_root(&root), "1").unwrap();
    assert_eq!(baseline.format, 1);
    assert_eq!(read_ignore(&root).unwrap(), "");

    write_ignore(&root, "private/\n").unwrap();
    write(&root, "private/file.txt", b"changed");
    fs::remove_file(root.join("delete.txt")).unwrap();
    let dest = dir.path().join("patch.zip");
    let manifest = export_patch(&index_path, "2", HashMode::Strict, &dest).unwrap();
    assert!(manifest.writes.is_empty());
    assert_eq!(manifest.deletes, ["delete.txt"]);
    let next = load_index(&index_path).unwrap();
    assert_eq!(next.format, baseline.format);
    assert_eq!(
        next.files["private/file.txt"],
        baseline.files["private/file.txt"]
    );

    write_ignore(&root, "").unwrap();
    let manifest = preview(&index_path, "3", HashMode::Fast).unwrap();
    assert_eq!(manifest.writes[0].path, "private/file.txt");
    assert_eq!(manifest.writes.len(), 1);
    assert!(manifest.deletes.is_empty());
}

#[test]
fn ignore_config_round_trips_and_rejects_invalid_or_non_file_targets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    fs::create_dir(&root).unwrap();
    let target = root.join(IGNORE_FILE);
    let rules = "# 作者规则\r\n*.log\r\n";
    write_ignore(&root, rules).unwrap();
    assert_eq!(read_ignore(&root).unwrap(), rules);
    assert!(write_ignore(&root, "broken\\\n").is_err());
    assert_eq!(read_ignore(&root).unwrap(), rules);
    fs::remove_file(&target).unwrap();
    fs::create_dir(&target).unwrap();
    assert!(read_ignore(&root).is_err());
    assert!(write_ignore(&root, rules).is_err());
    assert!(target.is_dir());
    assert!(write_ignore(&root.join("missing"), rules).is_err());
}

#[test]
fn ignore_config_refuses_redirecting_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    fs::create_dir(&root).unwrap();
    let outside = dir.path().join("outside.txt");
    fs::write(&outside, b"outside").unwrap();
    let config = root.join(IGNORE_FILE);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &config).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&outside, &config) {
        if error.raw_os_error() == Some(1314) {
            return; // Windows may require Developer Mode or an elevated process.
        }
        panic!("{error}");
    }
    assert!(read_ignore(&root).is_err());
    assert!(write_ignore(&root, "*.tmp").is_err());
    assert_eq!(fs::read(outside).unwrap(), b"outside");
}

fn zip_entry(path: &Path, name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

#[test]
fn exports_changes_and_advances_only_after_archive_success() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/change.txt", b"old");
    write(root, "src/delete.txt", b"removed");
    write(root, "src/same.txt", b"same");
    write(root, "selected.txt", b"selected");
    write(root, "ignore.txt", b"untracked");
    let index = root.join("output/index.json");
    let before = initialize(&index, &spec(root), "1.0.0").unwrap();
    assert_eq!(before.files.len(), 4);
    assert!(initialize(&index, &spec(root), "1.0.0").is_err());
    let index_bytes = fs::read(&index).unwrap();

    write(root, "src/change.txt", b"abc");
    write(root, "src/special/new.SC2Map", &vec![0x42; 70_000]);
    write(root, "ignore.txt", b"still untracked");
    fs::remove_file(root.join("src/delete.txt")).unwrap();
    fs::remove_file(root.join("selected.txt")).unwrap();
    let diff = preview(&index, "1.1.0", HashMode::Strict).unwrap();
    assert_eq!(diff.format, 1);
    assert_eq!(diff.mod_name, "Aeon");
    assert_eq!(diff.from_version, "1.0.0");
    assert_eq!(diff.to_version, "1.1.0");
    assert_eq!(diff.deletes, ["Mods/例子/delete.txt", "selected.txt"]);
    assert_eq!(diff.writes.len(), 2);
    assert_eq!(diff.writes[0].path, "Maps/new.SC2Map");
    assert_eq!(diff.writes[0].size, 70_000);
    assert_eq!(
        diff.writes[1],
        PatchWrite {
            path: "Mods/例子/change.txt".into(),
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            size: 3,
        }
    );
    assert_eq!(fs::read(&index).unwrap(), index_bytes);

    let blocked = root.join("output/is-directory.zip");
    fs::create_dir(&blocked).unwrap();
    assert!(export_patch(&index, "1.1.0", HashMode::Strict, &blocked).is_err());
    assert!(export_patch(&index, "1.1.0", HashMode::Strict, &index).is_err());
    assert_eq!(fs::read(&index).unwrap(), index_bytes);

    let dest = root.join("output/patch.zip");
    fs::write(&dest, b"previous output").unwrap();
    assert_eq!(
        export_patch(&index, "1.1.0", HashMode::Strict, &dest).unwrap(),
        diff
    );
    let json: serde_json::Value =
        serde_json::from_slice(&zip_entry(&dest, PATCH_MANIFEST)).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 6);
    assert_eq!(json, serde_json::to_value(&diff).unwrap());
    assert_eq!(zip_entry(&dest, "payload/Mods/例子/change.txt"), b"abc");
    assert_eq!(
        zip_entry(&dest, "payload/Maps/new.SC2Map"),
        vec![0x42; 70_000]
    );
    assert_eq!(load_index(&index).unwrap().version, "1.1.0");
    let plan = plan_aggregate(&[dest], &["1.0.0".into()]).unwrap();
    assert_eq!(plan.to_version, "1.1.0");
    assert_eq!(plan.plans[0].patches, ["patches/0001.zip"]);
    let next = preview(&index, "1.2.0", HashMode::Strict).unwrap();
    assert!(next.writes.is_empty() && next.deletes.is_empty());
}

#[test]
fn selected_export_leaves_unchecked_changes_pending_at_the_new_version() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in [
        "src/change.txt",
        "src/other-change.txt",
        "src/delete.txt",
        "src/other-delete.txt",
        "selected.txt",
    ] {
        write(root, name, b"old");
    }
    let index = root.join("index.json");
    let before = initialize(&index, &spec(root), "1").unwrap();

    write(root, "src/change.txt", b"selected change");
    write(root, "src/other-change.txt", b"deferred change");
    write(root, "src/special/new.SC2Map", b"selected addition");
    write(root, "src/special/other-new.SC2Map", b"deferred addition");
    fs::remove_file(root.join("src/delete.txt")).unwrap();
    fs::remove_file(root.join("src/other-delete.txt")).unwrap();

    let selected = [
        "Mods/例子/delete.txt".into(),
        "Mods/例子/change.txt".into(),
        "Maps/new.SC2Map".into(),
    ];
    let all = preview(&index, "2", HashMode::Strict).unwrap();
    assert_eq!((all.writes.len(), all.deletes.len()), (4, 2));
    let expected = preview_selected(&index, "2", HashMode::Strict, Some(&selected)).unwrap();
    assert_eq!(
        expected.writes,
        [all.writes[0].clone(), all.writes[2].clone()]
    );
    assert_eq!(expected.deletes, ["Mods/例子/delete.txt"]);
    assert_eq!(load_index(&index).unwrap(), before);

    let dest = root.join("patch.zip");
    let exported =
        export_selected_patch(&index, "2", HashMode::Strict, &dest, Some(&selected)).unwrap();
    assert_eq!(exported, expected);
    let archived: PatchManifest =
        serde_json::from_slice(&zip_entry(&dest, PATCH_MANIFEST)).unwrap();
    assert_eq!(archived, expected);
    let archive = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    let mut payloads: Vec<_> = archive
        .file_names()
        .filter(|name| name.starts_with("payload/") && !name.ends_with('/'))
        .collect();
    payloads.sort_unstable();
    assert_eq!(
        payloads,
        ["payload/Maps/new.SC2Map", "payload/Mods/例子/change.txt"]
    );
    assert_eq!(
        zip_entry(&dest, "payload/Maps/new.SC2Map"),
        b"selected addition"
    );
    assert_eq!(
        zip_entry(&dest, "payload/Mods/例子/change.txt"),
        b"selected change"
    );

    let next = load_index(&index).unwrap();
    assert_eq!(next.version, "2");
    assert!(!next.files.contains_key("Mods/例子/delete.txt"));
    assert!(!next.files.contains_key("Maps/other-new.SC2Map"));
    for path in [
        "Mods/例子/other-change.txt",
        "Mods/例子/other-delete.txt",
        "selected.txt",
    ] {
        assert_eq!(next.files[path], before.files[path]);
    }
    let pending = preview(&index, "3", HashMode::Fast).unwrap();
    assert_eq!(pending.from_version, "2");
    assert_eq!(
        pending.writes,
        [all.writes[1].clone(), all.writes[3].clone()]
    );
    assert_eq!(pending.deletes, ["Mods/例子/other-delete.txt"]);
}

#[test]
fn preview_filters_exact_paths_and_export_rejects_empty_or_unknown_selection() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/change.txt", b"old");
    write(root, "selected.txt", b"unchanged");
    let index = root.join("index.json");
    let before = initialize(&index, &spec(root), "1").unwrap();
    let dest = root.join("patch.zip");
    fs::write(&dest, b"previous output").unwrap();
    assert!(export_patch(&index, "2", HashMode::Strict, &dest).is_err());

    write(root, "src/change.txt", b"new");
    let selected = "Mods/例子/change.txt".to_owned();
    let all = preview(&index, "2", HashMode::Strict).unwrap();
    assert_eq!(all.writes.len(), 1);
    let empty = preview_selected(&index, "2", HashMode::Strict, Some(&[])).unwrap();
    assert!(empty.writes.is_empty() && empty.deletes.is_empty());
    assert!(export_selected_patch(&index, "2", HashMode::Strict, &dest, Some(&[])).is_err());

    for unknown in [
        "src/change.txt",
        "Mods/例子",
        "Mods/例子/CHANGE.txt",
        "selected.txt",
    ] {
        let requested = [selected.clone(), unknown.into()];
        let preview = preview_selected(&index, "2", HashMode::Strict, Some(&requested)).unwrap();
        assert_eq!(preview, all);
        let error = export_selected_patch(&index, "2", HashMode::Strict, &dest, Some(&requested))
            .unwrap_err();
        assert!(matches!(error, Error::PackageRejected(message) if message.ends_with(unknown)));
    }
    assert_eq!(load_index(&index).unwrap(), before);
    assert_eq!(fs::read(dest).unwrap(), b"previous output");
}

#[cfg(windows)]
#[test]
fn publication_failure_preserves_the_zip_and_index() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/change.txt", b"old");
    write(root, "selected.txt", b"selected");
    let index = root.join("index.json");
    initialize(&index, &spec(root), "1").unwrap();
    let index_bytes = fs::read(&index).unwrap();
    write(root, "src/change.txt", b"new");

    let dest = root.join("patch.zip");
    fs::write(&dest, b"previous output").unwrap();
    // FILE_SHARE_READ | FILE_SHARE_WRITE, without FILE_SHARE_DELETE.
    let locked = File::options()
        .read(true)
        .share_mode(0x3)
        .open(&dest)
        .unwrap();
    let error = export_patch(&index, "2", HashMode::Strict, &dest).unwrap_err();
    assert!(
        matches!(error, Error::Io(ref error) if matches!(error.raw_os_error(), Some(5 | 32))),
        "{error}"
    );
    drop(locked);
    assert_eq!(fs::read(&dest).unwrap(), b"previous output");
    assert_eq!(fs::read(&index).unwrap(), index_bytes);
    assert!(!fs::read_dir(root).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".miyin-patch-")
    }));
    export_patch(&index, "2", HashMode::Strict, &dest).unwrap();
    assert_eq!(load_index(&index).unwrap().version, "2");
}

#[test]
fn strict_hash_detects_equal_length_equality_of_mtime() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/change.txt", b"old");
    write(root, "selected.txt", b"selected");
    let index = root.join("index.json");
    let before = initialize(&index, &spec(root), "1").unwrap();
    let changed = root.join("src/change.txt");
    fs::write(&changed, b"new").unwrap();
    let mtime = before.files["Mods/例子/change.txt"].modified.unwrap();
    File::options()
        .write(true)
        .open(&changed)
        .unwrap()
        .set_times(FileTimes::new().set_modified(mtime))
        .unwrap();
    assert!(
        preview(&index, "2", HashMode::Fast)
            .unwrap()
            .writes
            .is_empty()
    );
    assert_eq!(
        preview(&index, "2", HashMode::Strict).unwrap().writes.len(),
        1
    );
}

#[test]
fn rejects_unsafe_paths_colliding_remaps_and_tracked_output() {
    for path in [
        "/absolute",
        "../escape",
        "C:/absolute",
        "x/./y",
        "x//y",
        "x\\y",
        "a:stream",
        "NUL.txt",
        "a. ",
    ] {
        assert!(paths::validate_relative(path, false).is_err(), "{path}");
    }
    assert!(paths::validate_file_paths(["Data/x", "data/y"]).is_err());
    assert!(paths::validate_file_paths(["Data/x/y", "Data/x"]).is_err());
    assert!(paths::validate_relative("Maps/例子..txt", false).is_ok());
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/change.txt", b"change");
    write(root, "selected.txt", b"selected");
    let mut spec = spec(root);
    assert!(initialize(&root.join("src/index.json"), &spec, "1").is_err());
    spec.remaps.push(PrefixRemap {
        from: "selected.txt".into(),
        to: "Mods/例子/change.txt".into(),
    });
    assert!(initialize(&root.join("index.json"), &spec, "1").is_err());
}

#[test]
fn rejects_a_link_in_a_selected_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    fs::create_dir(&root).unwrap();
    let outside = dir.path().join("outside");
    write(&outside, "file", b"outside");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_dir(&outside, root.join("link")) {
        if error.raw_os_error() == Some(1314) {
            return; // Windows may require Developer Mode or an elevated process.
        }
        panic!("{error}");
    }
    let spec = WorkspaceSpec {
        mod_name: "Aeon".into(),
        source_root: root,
        selections: vec![TrackedPath {
            path: "link/file".into(),
            is_dir: false,
        }],
        remaps: Vec::new(),
    };
    assert!(initialize(&dir.path().join("index.json"), &spec, "1").is_err());
}

fn fixture(root: &Path, from: &str, to: &str) -> PathBuf {
    let staging = Staging::new().unwrap();
    let manifest = PatchManifest {
        format: 1,
        mod_name: "Aeon".into(),
        from_version: from.into(),
        to_version: to.into(),
        writes: Vec::new(),
        deletes: vec!["Mods/old.SC2Mod".into()],
    };
    staging
        .write_text(PATCH_MANIFEST, &serde_json::to_string(&manifest).unwrap())
        .unwrap();
    let path = root.join(format!("{from}-{to}.zip"));
    staging.pack(&path).unwrap();
    path
}

#[test]
fn output_directory_keeps_previous_files_and_scans_only_single_incremental_zips() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let output = root.join("输出");
    fs::create_dir(&output).unwrap();
    write(root, "src/change.txt", b"old");
    write(root, "selected.txt", b"old");
    let index = root.join("index.json");
    initialize(&index, &spec(root), "1").unwrap();
    write(root, "src/change.txt", b"new");
    write(root, "selected.txt", b"new");

    let collision = output.join("patch-1-2.zip");
    fs::write(&collision, b"previous output").unwrap();
    fs::create_dir(output.join("patch-1-2-2.zip")).unwrap();
    let selected = ["selected.txt".to_owned()];
    assert!(export_patch_to_directory(&index, "../2", HashMode::Strict, &output, None).is_err());
    assert!(
        export_patch_to_directory(&index, "2", HashMode::Strict, &root.join("src"), None).is_err()
    );
    assert_eq!(load_index(&index).unwrap().version, "1");
    let (manifest, zip_path) =
        export_patch_to_directory(&index, "2", HashMode::Strict, &output, Some(&selected)).unwrap();
    assert_eq!(zip_path.file_name().unwrap(), "patch-1-2-3.zip");
    assert_eq!(fs::read(&collision).unwrap(), b"previous output");
    assert_eq!(manifest.writes.len(), 1);
    assert_eq!(manifest.writes[0].path, "selected.txt");
    assert_eq!(load_index(&index).unwrap().version, "2");
    let renamed = output.join("历史补丁.ZIP");
    fs::rename(&zip_path, &renamed).unwrap();

    export_aggregate(
        std::slice::from_ref(&renamed),
        &[],
        &output.join("bundle.zip"),
    )
    .unwrap();
    let ordinary = Staging::new().unwrap();
    ordinary.write_text("readme.txt", "ordinary ZIP").unwrap();
    ordinary.pack(&output.join("ordinary.zip")).unwrap();
    let nested = output.join("nested");
    fs::create_dir(&nested).unwrap();
    fixture(&nested, "3", "4");
    let assets = scan_output_directory(&output).unwrap();
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].path, crate::safety::resolve(&renamed).unwrap());
    assert_eq!(assets[0].mod_name, "Aeon");
    assert_eq!(assets[0].from_version, "1");
    assert_eq!(assets[0].to_version, "2");
    assert!(scan_output_directory(&output.join("missing")).is_err());
}

#[test]
fn aggregate_uses_numeric_order_and_preserves_nested_zips() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let inputs = [
        fixture(root, "1.2", "1.10"),
        fixture(root, "1.0", "1.2"),
        fixture(root, "1.0", "1.9"),
        fixture(root, "0.5", "0.6"),
    ];
    let starts = [];
    let plan = plan_aggregate(&inputs, &starts).unwrap();
    assert_eq!(plan.to_version, "1.10");
    assert_eq!(
        plan.plans[0].patches,
        ["patches/0002.zip", "patches/0001.zip"]
    );
    assert_eq!(plan.plans[1].patches, ["patches/0001.zip"]);
    let output = root.join("bundle.zip");
    assert_eq!(export_aggregate(&inputs, &starts, &output).unwrap(), plan);
    let json: AggregateManifest =
        serde_json::from_slice(&zip_entry(&output, AGGREGATE_MANIFEST)).unwrap();
    assert_eq!(json, plan);
    for (patch, input) in plan.patches.iter().zip(inputs) {
        assert_eq!(zip_entry(&output, &patch.path), fs::read(input).unwrap());
    }
    let archive = zip::ZipArchive::new(File::open(output).unwrap()).unwrap();
    assert!(
        !archive
            .file_names()
            .any(|name| name == "patches/0003.zip" || name == "patches/0004.zip")
    );
}

#[test]
fn aggregate_rejects_ambiguous_duplicate_and_disconnected_paths() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let a = fixture(root, "1", "2");
    let b = fixture(root, "2", "3");
    let shortcut = fixture(root, "1", "3");
    let disconnected = fixture(root, "8", "9");
    assert!(plan_aggregate(&[a.clone(), b.clone(), shortcut], &["1".into()]).is_err());
    assert!(plan_aggregate(&[a.clone(), a.clone()], &["1".into()]).is_err());
    assert!(plan_aggregate(&[a, b, disconnected], &["1".into(), "8".into()]).is_err());
}
