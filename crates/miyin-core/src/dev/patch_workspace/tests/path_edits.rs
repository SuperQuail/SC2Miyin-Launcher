use super::*;

fn edit(from: &str, to: &str) -> PathEdit {
    PathEdit {
        from: from.into(),
        to: to.into(),
    }
}

fn write_paths(manifest: &PatchManifest) -> Vec<&str> {
    manifest
        .writes
        .iter()
        .map(|write| write.path.as_str())
        .collect()
}

#[test]
fn path_edits_publish_exact_zip_paths_and_follow_subsequent_source_changes() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let index_path = root.join("index.json");
    let original = "Mods/例子/change.txt";
    let moved = "Maps/New/changed.txt";
    let new = "Maps/new.SC2Map";
    let new_target = "Maps/New/renamed.SC2Map";
    write(root, "src/change.txt", b"old");
    write(root, "src/deferred-delete.txt", b"old");
    write(root, "selected.txt", b"old");
    let before = initialize(&index_path, &spec(root), "1").unwrap();
    let index_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
    assert!(index_json.get("path_overrides").is_none());
    assert!(load_index(&index_path).unwrap().path_overrides.is_empty());

    write(root, "src/change.txt", b"changed bytes");
    write(root, "src/special/new.SC2Map", b"new bytes");
    write(root, "selected.txt", b"deferred write");
    fs::remove_file(root.join("src/deferred-delete.txt")).unwrap();
    let selected = [original.into(), new.into()];
    let edits = [
        edit(original, moved),
        edit(new, new_target),
        edit("selected.txt", moved),
    ];
    let expected =
        preview_with_path_edits(&index_path, "2", HashMode::Strict, Some(&selected), &edits)
            .unwrap();
    assert_eq!(write_paths(&expected), [moved, new_target]);
    assert_eq!(expected.deletes, [original]);
    assert_eq!(load_index(&index_path).unwrap(), before);

    let dest = root.join("patch.zip");
    let exported = export_patch_with_path_edits(
        &index_path,
        "2",
        HashMode::Strict,
        &dest,
        Some(&selected),
        &edits,
    )
    .unwrap();
    assert_eq!(exported, expected);
    let archived: PatchManifest =
        serde_json::from_slice(&zip_entry(&dest, PATCH_MANIFEST)).unwrap();
    assert_eq!(archived, expected);
    assert_eq!(
        zip_entry(&dest, &format!("payload/{moved}")),
        b"changed bytes"
    );
    assert_eq!(
        zip_entry(&dest, &format!("payload/{new_target}")),
        b"new bytes"
    );
    let archive = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
    assert_eq!(
        archive
            .file_names()
            .filter(|name| !name.ends_with('/'))
            .count(),
        3
    );
    let next = load_index(&index_path).unwrap();
    assert_eq!(next.version, "2");
    assert_eq!(
        next.path_overrides,
        BTreeMap::from([
            ("src/change.txt".into(), moved.into()),
            ("src/special/new.SC2Map".into(), new_target.into()),
        ])
    );
    assert_eq!(next.files[moved].source_path, "src/change.txt");
    assert_eq!(next.files[new_target].source_path, "src/special/new.SC2Map");
    assert!(!next.files.contains_key(original));
    assert!(!next.files.contains_key(new));
    for path in ["selected.txt", "Mods/例子/deferred-delete.txt"] {
        assert_eq!(next.files[path], before.files[path]);
    }
    for mode in [HashMode::Strict, HashMode::Fast] {
        let pending = preview(&index_path, "3", mode).unwrap();
        assert_eq!(write_paths(&pending), ["selected.txt"]);
        assert_eq!(pending.deletes, ["Mods/例子/deferred-delete.txt"]);
    }

    write(root, "src/change.txt", b"changed a second time");
    fs::remove_file(root.join("src/special/new.SC2Map")).unwrap();
    let pending = preview(&index_path, "3", HashMode::Fast).unwrap();
    assert_eq!(write_paths(&pending), [moved, "selected.txt"]);
    assert_eq!(
        pending.deletes,
        [new_target, "Mods/例子/deferred-delete.txt"]
    );
    let edits = [edit(moved, original)];
    let expected = preview_with_path_edits(&index_path, "3", HashMode::Fast, None, &edits).unwrap();
    let (exported, dest) = export_patch_to_directory_with_path_edits(
        &index_path,
        "3",
        HashMode::Fast,
        root,
        None,
        &edits,
    )
    .unwrap();
    assert_eq!(exported, expected);
    assert_eq!(dest.file_name().unwrap(), "patch-2-3.zip");
    assert_eq!(write_paths(&exported), [original, "selected.txt"]);
    assert_eq!(
        exported.deletes,
        [moved, new_target, "Mods/例子/deferred-delete.txt"]
    );
    assert_eq!(
        zip_entry(&dest, &format!("payload/{original}")),
        b"changed a second time"
    );
    let next = load_index(&index_path).unwrap();
    assert!(!next.path_overrides.contains_key("src/change.txt"));
    assert!(!next.files.contains_key(new_target));
    assert!(next.files.contains_key(original));
    let empty = preview(&index_path, "4", HashMode::Strict).unwrap();
    assert!(empty.writes.is_empty() && empty.deletes.is_empty());

    write(root, "src/special/new.SC2Map", b"restored source");
    let restored = preview(&index_path, "4", HashMode::Strict).unwrap();
    assert_eq!(write_paths(&restored), [new_target]);
    assert!(restored.deletes.is_empty());
}

#[test]
fn path_edits_reject_unsafe_and_occupied_destinations_without_publishing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    let index = dir.path().join("index.json");
    let output = dir.path().join("output.zip");
    for name in ["first.txt", "published/file.txt", "delete.txt"] {
        write(&root, name, b"old");
    }
    let before = initialize(&index, &whole_root(&root), "1").unwrap();
    write(&root, "first.txt", b"changed");
    write(&root, "new.txt", b"new");
    fs::remove_file(root.join("delete.txt")).unwrap();
    fs::write(&output, b"prior ZIP").unwrap();
    let selected = ["first.txt".into()];

    for edits in [
        vec![edit("first.txt", "../escape")],
        vec![edit("first.txt", "C:/absolute")],
        vec![edit("first.txt", ".MIYIN-DATA/private.json")],
        vec![edit("first.txt", "FIRST.txt")],
        vec![edit("first.txt", "first.txt/child")],
        vec![edit("first.txt", "published/file.txt")],
        vec![edit("first.txt", "Published/other.txt")],
        vec![edit("first.txt", "published")],
        vec![edit("first.txt", "published/file.txt/child")],
        vec![edit("first.txt", "delete.txt")],
        vec![edit("first.txt", "new.txt")],
        vec![edit("first.txt", "NEW.txt/child")],
        vec![edit("delete.txt", "another.txt")],
        vec![edit("First.txt", "another.txt")],
        vec![edit("first.txt", "a.txt"), edit("first.txt", "b.txt")],
    ] {
        assert!(
            preview_with_path_edits(&index, "2", HashMode::Strict, Some(&selected), &edits)
                .is_err(),
            "{edits:?}"
        );
        assert!(
            export_patch_with_path_edits(
                &index,
                "2",
                HashMode::Strict,
                &output,
                Some(&selected),
                &edits
            )
            .is_err(),
            "{edits:?}"
        );
    }
    let duplicate_targets = [
        edit("first.txt", "shared.txt"),
        edit("new.txt", "shared.txt"),
    ];
    assert!(
        preview_with_path_edits(&index, "2", HashMode::Strict, None, &duplicate_targets).is_err()
    );
    assert_eq!(fs::read(output).unwrap(), b"prior ZIP");
    assert_eq!(load_index(&index).unwrap(), before);
}

#[test]
fn simultaneous_path_edits_use_the_final_tree() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    let index = dir.path().join("index.json");
    for name in ["a.txt", "b.txt", "removed.txt"] {
        write(&root, name, b"old");
    }
    initialize(&index, &whole_root(&root), "1").unwrap();
    write(&root, "a.txt", b"a changed");
    write(&root, "b.txt", b"b changed");
    write(&root, "c.txt", b"c added");
    fs::remove_file(root.join("removed.txt")).unwrap();
    let edits = [
        edit("a.txt", "b.txt"),
        edit("b.txt", "a.txt"),
        edit("c.txt", "removed.txt"),
    ];
    let output = dir.path().join("patch.zip");
    let expected = preview_with_path_edits(&index, "2", HashMode::Strict, None, &edits).unwrap();
    let manifest =
        export_patch_with_path_edits(&index, "2", HashMode::Strict, &output, None, &edits).unwrap();
    assert_eq!(manifest, expected);
    assert_eq!(write_paths(&manifest), ["a.txt", "b.txt", "removed.txt"]);
    assert!(manifest.deletes.is_empty());
    assert_eq!(zip_entry(&output, "payload/a.txt"), b"b changed");
    assert_eq!(zip_entry(&output, "payload/b.txt"), b"a changed");
    assert_eq!(zip_entry(&output, "payload/removed.txt"), b"c added");
    let next = load_index(&index).unwrap();
    assert_eq!(next.files["a.txt"].source_path, "b.txt");
    assert_eq!(next.files["b.txt"].source_path, "a.txt");
    assert_eq!(next.files["removed.txt"].source_path, "c.txt");
    let empty = preview(&index, "3", HashMode::Fast).unwrap();
    assert!(empty.writes.is_empty() && empty.deletes.is_empty());
}
