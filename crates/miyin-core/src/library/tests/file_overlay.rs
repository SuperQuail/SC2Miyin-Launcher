//! 模拟展开战役和只含局部改动的无声明补丁。
use super::fixture::*;
use crate::campaign::{metadata::PackageKind, package};
use crate::library::{ImportMode, Manifest, activate, compose, import, patch};
use std::fs;

fn base(f: &Fixture) -> String {
    let zip = build_zip(
        f.work.path(),
        "base.zip",
        &[
            ("metadata.txt", "title=展开战役\ncampaign=WOL"),
            ("A.SC2Map/MapInfo", "must stay"),
            ("A.SC2Map/MapScript.galaxy", "base"),
            ("Kit.SC2Mod/DocumentInfo", "must stay"),
            ("Kit.SC2Mod/Base.SC2Data/Old.xml", "base xml"),
            ("Kit.SC2Mod/Base.SC2Data/Untouched.xml", "untouched"),
        ],
    );
    import(&f.library, &zip, "wol", ImportMode::Rename)
        .unwrap()
        .id
}

fn partial(f: &Fixture) -> std::path::PathBuf {
    build_zip(
        f.work.path(),
        "update.zip",
        &[
            ("wrap/Maps/Campaign/a.SC2Map/mapscript.galaxy", "new"),
            ("wrap/Mods/kit.SC2Mod/base.SC2Data/Old.xml", "new xml"),
            ("wrap/Mods/kit.SC2Mod/base.SC2Data/New/b.txt", "extra"),
            ("wrap/说明.txt", "not a game file"),
        ],
    )
}

#[test]
fn split_overlay_requires_all_volumes_and_only_changes_target_members() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let target = patch::Target::new(lib, &f.installation, "wol", &id);
    let map = f.installation.campaign_maps_root.join("A.SC2Map");
    let first = f.work.path().join("patch.zip.001");
    let last = f.work.path().join("patch.zip.002");
    let bytes = fs::read(partial(&f)).unwrap();
    let (a, b) = bytes.split_at(bytes.len() / 2);
    fs::write(&last, b).unwrap();
    let group = || crate::archive::volumes::groups(vec![last.clone()]).remove(0);
    assert!(group().error.is_some());
    assert!(lib.index().patches.is_empty());
    assert_eq!(fs::read(map.join("MapScript.galaxy")).unwrap(), b"base");

    fs::write(&first, a).unwrap();
    let pack = group();
    assert!(pack.error.is_none());
    assert_eq!(pack.path, first);
    assert_eq!(pack.count, 2);
    let patch = target.import(&pack.path, None, None).unwrap();
    assert!(patch.file_overlay);
    assert_eq!(fs::read(map.join("MapScript.galaxy")).unwrap(), b"new");
    assert_eq!(fs::read(map.join("MapInfo")).unwrap(), b"must stay");
    target.unbind(&patch.id).unwrap();
    assert_eq!(fs::read(map.join("MapScript.galaxy")).unwrap(), b"base");
}

#[test]
fn loose_archive_preserves_components_on_install_refresh_and_removal() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let zip = partial(&f);
    let inspected = package::inspect(&zip).unwrap();
    assert_eq!(inspected.kind, PackageKind::Patch);
    assert!(inspected.file_overlay);
    assert!(import(lib, &zip, "wol", ImportMode::Rename).is_err());
    let target = patch::Target::new(lib, &f.installation, "wol", &id);
    let p = target.import(&zip, None, None).unwrap();
    assert!(p.file_overlay);
    let game = &f.installation.root;
    let map = game.join("Maps/Campaign/A.SC2Map");
    let kit = game.join("Mods/Kit.SC2Mod/Base.SC2Data");
    assert!(!map.exists());
    let check = |enabled: bool| {
        assert_eq!(
            fs::read_to_string(map.join("MapInfo")).unwrap(),
            "must stay"
        );
        assert_eq!(
            fs::read_to_string(map.join("MapScript.galaxy")).unwrap(),
            if enabled { "new" } else { "base" }
        );
        assert_eq!(
            fs::read_to_string(kit.join("Old.xml")).unwrap(),
            if enabled { "new xml" } else { "base xml" }
        );
        assert_eq!(
            fs::read_to_string(kit.join("Untouched.xml")).unwrap(),
            "untouched"
        );
        assert_eq!(kit.join("New/b.txt").exists(), enabled);
        assert!(!game.join("说明.txt").exists());
        assert_eq!(Manifest::load(lib.root()).files.len(), 2);
        assert_eq!(
            fs::read_to_string(
                lib.slot_dir("wol")
                    .join(&id)
                    .join("A.SC2Map/MapScript.galaxy")
            )
            .unwrap(),
            "base"
        );
    };
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    check(true);
    target.configure_binding(&p.id, Some(false), None).unwrap();
    check(false);
    target.configure_binding(&p.id, Some(true), None).unwrap();
    check(true);
    target.unbind(&p.id).unwrap();
    check(false);
    assert!(compose::bindings_of(lib, "wol", &id).is_empty());
    target.bind(&p.id).unwrap();
    check(true);
    target.unbind(&p.id).unwrap();
    patch::remove_patch(lib, &p.id).unwrap();
    check(false);
    activate(lib, &f.installation, "wol", None).unwrap();
    assert!(!map.exists() && !kit.exists());
}

#[test]
fn mismatched_or_packed_mod_is_rejected_before_saving_any_binding() {
    let mut f = fixture();
    f.installation.documents_root = None;
    for file in ["A.SC2Map", "B.SC2Map"] {
        let zip = package(&f, "packed.zip", file, &[file]);
        let v = import(&f.library, &zip, "wol", ImportMode::Rename).unwrap();
        let t = patch::Target::new(&f.library, &f.installation, "wol", &v.id);
        let index = fs::read(f.library.index_path()).unwrap();
        let update = build_zip(
            f.work.path(),
            "map.zip",
            &[("Maps/Campaign/A.SC2Map/MapScript.galaxy", "partial")],
        );
        assert!(t.import(&update, None, None).is_err());
        assert_eq!(index, fs::read(f.library.index_path()).unwrap());
        assert!(f.library.index().patches.is_empty());
    }
}

#[test]
fn two_overlays_compose_files_in_priority_order_and_preview_actual_conflicts() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    let a = t.import(&partial(&f), None, None).unwrap();
    let b = build_zip(
        f.work.path(),
        "second.zip",
        &[
            ("Maps/Campaign/A.SC2Map/MAPSCRIPT.GALAXY", "highest"),
            ("Maps/Campaign/A.SC2Map/Extra.galaxy", "second extra"),
        ],
    );
    let b = t.import(&b, None, None).unwrap();
    t.configure_binding(&b.id, None, Some(200)).unwrap();
    let v = lib.index().slots["wol"].variants[0].clone();
    let preview = compose::compose(lib, "wol", &v, None)
        .unwrap()
        .into_preview();
    let script = "Maps/Campaign/A.SC2Map/MapScript.galaxy";
    assert_eq!(
        preview
            .overridden
            .iter()
            .filter(|p| p.target == script)
            .count(),
        2
    );
    assert_eq!(preview.overridden.len(), 3);
    let winner = preview.files.iter().find(|p| p.target == script).unwrap();
    assert!(matches!(&winner.layer,compose::Layer::Patch{id,..} if *id==b.id));
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let active = f.installation.root.join(script);
    assert_eq!(fs::read_to_string(&active).unwrap(), "highest");
    assert_eq!(
        fs::read_to_string(
            f.installation
                .mods_root
                .join("Kit.SC2Mod/Base.SC2Data/New/b.txt")
        )
        .unwrap(),
        "extra"
    );
    t.configure_binding(&a.id, None, Some(300)).unwrap();
    assert_eq!(fs::read_to_string(&active).unwrap(), "new");
    assert!(active.with_file_name("Extra.galaxy").exists());
    let actual = fs::read_dir(active.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect::<Vec<_>>();
    assert!(actual.contains(&"MapScript.galaxy".into()));
    t.unbind(&a.id).unwrap();
    assert_eq!(fs::read_to_string(&active).unwrap(), "highest");
    assert!(
        !f.installation
            .mods_root
            .join("Kit.SC2Mod/Base.SC2Data/New")
            .exists()
    );
    t.unbind(&b.id).unwrap();
    assert_eq!(fs::read_to_string(&active).unwrap(), "base");
    assert!(!active.with_file_name("Extra.galaxy").exists());
}

#[test]
fn export_preserves_the_original_or_merges_effective_members_on_request() {
    use crate::library::export::{self, ExportFormat, ExportOptions};
    use std::io::Read;
    let f = fixture();
    let id = base(&f);
    let t = patch::Target::new(&f.library, &f.installation, "wol", &id);
    let p = t.import(&partial(&f), None, None).unwrap();
    let v = f.library.index().slots["wol"].variants[0].clone();
    for merge in [false, true] {
        let destination = f.work.path().join(format!("package-{merge}.zip"));
        export::export(
            &f.library,
            "wol",
            &v,
            &ExportOptions {
                destination: destination.clone(),
                merge_patches: merge,
                format: ExportFormat::Miyin,
            },
        )
        .unwrap();
        let mut archive = zip::ZipArchive::new(fs::File::open(destination).unwrap()).unwrap();
        let mut buf = String::new();
        archive
            .by_name("A.SC2Map/MapScript.galaxy")
            .unwrap()
            .read_to_string(&mut buf)
            .unwrap();
        assert_eq!(buf, if merge { "new" } else { "base" });
        assert!(archive.by_name("A.SC2Map/MapInfo").is_ok());
        assert!(
            archive
                .by_name("Kit.SC2Mod/Base.SC2Data/Untouched.xml")
                .is_ok()
        );
        assert_eq!(
            archive.by_name("Kit.SC2Mod/Base.SC2Data/New/b.txt").is_ok(),
            merge
        );
    }
    let path = f.work.path().join("again.zip");
    export::export_patch(&f.library, &p, &path).unwrap();
    t.unbind(&p.id).unwrap();
    let again = t.import(&path, None, None).unwrap();
    assert!(again.file_overlay);
    assert_eq!(again.payloads.len(), p.payloads.len());
}

#[test]
fn a_path_type_collision_or_mismatched_target_preserves_all_current_files() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let id = base(&f);
    let t = patch::Target::new(&f.library, &f.installation, "wol", &id);
    activate(&f.library, &f.installation, "wol", Some(&id)).unwrap();
    t.import(&partial(&f), None, None).unwrap();
    let before = fs::read(f.library.index_path()).unwrap();
    let original = fs::read(Manifest::path(f.library.root())).unwrap();
    for collision in [
        "Maps/Campaign/a.SC2Map/MapScript.galaxy/extra",
        "Maps/Campaign/absent.SC2Map/MapScript.galaxy",
    ] {
        let bad = build_zip(
            f.work.path(),
            "bad.zip",
            &[
                ("Mods/Kit.SC2Mod/Base.SC2Data/Old.xml", "do not apply"),
                (collision, "wrong"),
            ],
        );
        assert!(t.import(&bad, None, None).is_err());
        assert_eq!(fs::read(f.library.index_path()).unwrap(), before);
        assert_eq!(
            fs::read(Manifest::path(f.library.root())).unwrap(),
            original
        );
        assert_eq!(
            fs::read_to_string(
                f.installation
                    .mods_root
                    .join("Kit.SC2Mod/Base.SC2Data/Old.xml")
            )
            .unwrap(),
            "new xml"
        );
    }
}

fn files_only(f: &Fixture) -> std::path::PathBuf {
    build_zip(
        f.work.path(),
        "files.zip",
        &[
            ("Maps/Campaign/a.SC2Map/mapscript.galaxy", "new"),
            ("Mods/kit.SC2Mod/base.SC2Data/Old.xml", "new xml"),
            ("Mods/kit.SC2Mod/base.SC2Data/New.txt", "added"),
        ],
    )
}

#[test]
fn live_file_edits_leave_untouched_members_and_backups_in_place() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    let map = f.installation.campaign_maps_root.join("A.SC2Map");
    let kit = f.installation.mods_root.join("Kit.SC2Mod/Base.SC2Data");
    fs::create_dir_all(&map).unwrap();
    fs::write(map.join("external"), "user").unwrap();
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let manifest = fs::read(Manifest::path(lib.root())).unwrap();
    fs::write(map.join("MapInfo"), "local edit").unwrap();
    let source = lib.slot_dir("wol").join(&id).join("A.SC2Map");
    let patch = t.import(&files_only(&f), None, None).unwrap();
    let other = build_zip(
        f.work.path(),
        "other.zip",
        &[("Maps/Campaign/A.SC2Map/MapScript.galaxy", "higher")],
    );
    let top = t.import(&other, None, None).unwrap();
    t.configure_binding(&top.id, None, Some(200)).unwrap();
    assert_eq!(fs::read(map.join("MapScript.galaxy")).unwrap(), b"higher");
    t.unbind(&top.id).unwrap();
    assert_eq!(fs::read(map.join("MapScript.galaxy")).unwrap(), b"new");
    assert_eq!(fs::read(kit.join("Old.xml")).unwrap(), b"new xml");
    assert_eq!(fs::read(kit.join("New.txt")).unwrap(), b"added");
    assert_eq!(fs::read(map.join("MapInfo")).unwrap(), b"local edit");
    t.unbind(&patch.id).unwrap();
    assert_eq!(fs::read(map.join("MapScript.galaxy")).unwrap(), b"base");
    assert_eq!(fs::read(kit.join("Old.xml")).unwrap(), b"base xml");
    assert!(!kit.join("New.txt").exists());
    assert_eq!(fs::read(map.join("MapInfo")).unwrap(), b"local edit");
    assert_eq!(fs::read(source.join("MapInfo")).unwrap(), b"must stay");
    assert_eq!(fs::read(source.join("MapScript.galaxy")).unwrap(), b"base");
    assert_eq!(fs::read(Manifest::path(lib.root())).unwrap(), manifest);
    activate(lib, &f.installation, "wol", None).unwrap();
    assert_eq!(fs::read(map.join("external")).unwrap(), b"user");
}

#[test]
fn reject_manual_changes_and_untracked_new_paths_before_any_replacement() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let first = f
        .installation
        .campaign_maps_root
        .join("A.SC2Map/MapScript.galaxy");
    let kit = f.installation.mods_root.join("Kit.SC2Mod/Base.SC2Data");
    let index = fs::read(lib.index_path()).unwrap();
    let zip = files_only(&f);
    for name in ["Old.xml", "New.txt"] {
        let changed = kit.join(name);
        fs::write(&changed, "user xml").unwrap();
        let error = t.import(&zip, None, None).unwrap_err().to_string();
        assert!(error.contains("手动改动"), "{error}");
        assert_eq!(fs::read(&changed).unwrap(), b"user xml");
        assert_eq!(fs::read(&first).unwrap(), b"base");
        assert_eq!(fs::read(lib.index_path()).unwrap(), index);
        fs::write(kit.join("Old.xml"), "base xml").unwrap();
    }
}

#[cfg(windows)]
#[test]
fn preexisting_windows_parent_casing_works_with_live_overlay() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    let parent = f.installation.root.join("maps/cAmPaIgN");
    fs::create_dir_all(&parent).unwrap();
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let p = t.import(&files_only(&f), None, None).unwrap();
    let map = parent.join("A.SC2Map/MapScript.galaxy");
    assert_eq!(fs::read(&map).unwrap(), b"new");
    t.unbind(&p.id).unwrap();
    assert_eq!(fs::read(&map).unwrap(), b"base");
}

#[cfg(windows)]
#[test]
fn busy_later_member_rolls_back_prior_replacements_and_added_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let index = fs::read(lib.index_path()).unwrap();
    let manifest = fs::read(Manifest::path(lib.root())).unwrap();
    let kit = f.installation.mods_root.join("Kit.SC2Mod/Base.SC2Data");
    // 允许预检读取，拒绝改名。排在它前面的地图与新增文件都必须恢复。
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(kit.join("Old.xml"))
        .unwrap();
    let zip = files_only(&f);
    let error = t.import(&zip, None, None).unwrap_err().to_string();
    assert!(error.contains("已恢复更新前"), "{error}");
    drop(held);
    assert_eq!(fs::read(lib.index_path()).unwrap(), index);
    assert_eq!(fs::read(Manifest::path(lib.root())).unwrap(), manifest);
    assert_eq!(fs::read(kit.join("Old.xml")).unwrap(), b"base xml");
    assert!(!kit.join("New.txt").exists());
    let first = f
        .installation
        .campaign_maps_root
        .join("A.SC2Map/MapScript.galaxy");
    assert_eq!(fs::read(&first).unwrap(), b"base");
    let p = t.import(&zip, None, None).unwrap();
    assert_eq!(fs::read(&first).unwrap(), b"new");
    t.unbind(&p.id).unwrap();
    assert_eq!(fs::read(&first).unwrap(), b"base");
}

#[cfg(windows)]
#[test]
fn failed_live_copy_restores_manifest_binding_and_external_directory_backup() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    let map = f.installation.campaign_maps_root.join("A.SC2Map");
    fs::create_dir_all(&map).unwrap();
    fs::write(map.join("outside"), "external").unwrap();
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let before = fs::read(lib.index_path()).unwrap();
    let original = fs::read(Manifest::path(lib.root())).unwrap();
    let source = lib
        .slot_dir("wol")
        .join(&id)
        .join("Kit.SC2Mod/Base.SC2Data/Untouched.xml");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&source)
        .unwrap();
    let zip = partial(&f);
    let error = t.import(&zip, None, None).unwrap_err().to_string();
    assert!(error.contains("已恢复更新前"), "{error}");
    drop(held);
    assert_eq!(before, fs::read(lib.index_path()).unwrap());
    assert_eq!(original, fs::read(Manifest::path(lib.root())).unwrap());
    assert_eq!(
        fs::read_to_string(map.join("MapScript.galaxy")).unwrap(),
        "base"
    );
    assert!(!map.join("outside").exists());
    let p = t.import(&zip, None, None).unwrap();
    t.unbind(&p.id).unwrap();
    activate(lib, &f.installation, "wol", None).unwrap();
    assert_eq!(fs::read_to_string(map.join("outside")).unwrap(), "external");
    assert!(!map.join("MapScript.galaxy").exists());
}

#[test]
fn sparse_source_index_reuses_originals_and_still_detects_same_stamp_edits() {
    use crate::dev::patch_workspace::IndexedFile;
    use std::collections::BTreeMap;
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let dir = lib.root().join("cache/overlay-files-v1");
    assert!(!dir.exists());
    let p = t.import(&files_only(&f), None, None).unwrap();
    let cache = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let read = || -> BTreeMap<String, IndexedFile> {
        serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap()
    };
    let cold = read();
    assert_eq!(cold.len(), 2);
    assert!(
        cold.keys()
            .all(|k| k.ends_with("/MapScript.galaxy") || k.ends_with("/Old.xml"))
    );
    assert!(
        cold.iter()
            .all(|(key, value)| value.source_path == *key && value.sha256.len() == 64)
    );
    t.unbind(&p.id).unwrap();
    let warm = read();
    assert!(cold.iter().all(|(k, v)| warm.get(k) == Some(v)));
    // 命中索引时不改写缓存。设定一个固定旧时间，避免依赖文件系统的时间精度。
    let stamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    fs::File::options()
        .write(true)
        .open(&cache)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    let map = f
        .installation
        .campaign_maps_root
        .join("A.SC2Map/MapScript.galaxy");
    let before = fs::metadata(&map).unwrap().modified().unwrap();
    fs::write(&map, "user").unwrap();
    fs::File::options()
        .write(true)
        .open(&map)
        .unwrap()
        .set_modified(before)
        .unwrap();
    assert_eq!(fs::metadata(&map).unwrap().modified().unwrap(), before);
    let index = fs::read(lib.index_path()).unwrap();
    assert!(t.bind(&p.id).unwrap_err().to_string().contains("手动改动"));
    assert_eq!(fs::read(&map).unwrap(), b"user");
    assert_eq!(fs::read(lib.index_path()).unwrap(), index);
    assert_eq!(read(), warm);
    fs::write(&map, "base").unwrap();
    t.bind(&p.id).unwrap();
    assert_eq!(fs::read(&map).unwrap(), b"new");
    assert_eq!(read(), warm);
    assert_eq!(fs::metadata(&cache).unwrap().modified().unwrap(), stamp);
    t.unbind(&p.id).unwrap();
    assert_eq!(fs::read(&map).unwrap(), b"base");

    // 损坏的缓存不可影响操作，也不应使手动改动绕过检查。
    fs::write(&cache, b"{").unwrap();
    fs::write(&map, "user").unwrap();
    assert!(t.bind(&p.id).is_err());
    assert_eq!(fs::read(&map).unwrap(), b"user");
    fs::write(&map, "base").unwrap();
    t.bind(&p.id).unwrap();
    assert_eq!(read(), cold);
    t.unbind(&p.id).unwrap();
}

#[test]
fn stale_source_index_is_rebuilt_when_library_content_changes() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let id = base(&f);
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let p = t.import(&files_only(&f), None, None).unwrap();
    t.unbind(&p.id).unwrap();
    let map = "A.SC2Map/MapScript.galaxy";
    let source = lib.slot_dir("wol").join(&id).join(map);
    let target = f.installation.campaign_maps_root.join(map);
    fs::write(&source, "updated script").unwrap();
    assert!(t.bind(&p.id).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"base");
    fs::write(&target, "updated script").unwrap();
    t.bind(&p.id).unwrap();
    t.unbind(&p.id).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"updated script");
    assert_eq!(fs::read(&source).unwrap(), b"updated script");
    let stamp = fs::metadata(&source).unwrap().modified().unwrap();
    for file in [&source, &target] {
        fs::write(file, "another script").unwrap();
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(stamp)
            .unwrap();
    }
    t.bind(&p.id).unwrap();
    t.unbind(&p.id).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"another script");
}

#[test]
fn independent_maps_are_checked_before_writes_without_a_writable_cache() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let names: Vec<_> = (0..12)
        .map(|i| format!("M{i:02}.SC2Map/MapScript.galaxy"))
        .collect();
    let mut originals: Vec<_> = names.iter().map(|n| (n.as_str(), "base")).collect();
    originals.push(("metadata.txt", "title=多地图\ncampaign=WOL"));
    let base_zip = build_zip(f.work.path(), "series.zip", &originals);
    let id = import(lib, &base_zip, "wol", ImportMode::Rename)
        .unwrap()
        .id;
    let update = build_zip(
        f.work.path(),
        "patch.zip",
        &names
            .iter()
            .map(|n| (n.as_str(), "next"))
            .collect::<Vec<_>>(),
    );
    let t = patch::Target::new(lib, &f.installation, "wol", &id);
    activate(lib, &f.installation, "wol", Some(&id)).unwrap();
    let cache = lib.root().join("cache");
    fs::write(&cache, b"keep").unwrap();
    let maps = &f.installation.campaign_maps_root;
    let last = maps.join(&names[11]);
    fs::write(&last, "user").unwrap();
    assert!(
        t.import(&update, None, None)
            .unwrap_err()
            .to_string()
            .contains("手动改动")
    );
    assert!(lib.index().patches.is_empty());
    assert_eq!(fs::read(&last).unwrap(), b"user");
    assert!(
        names[..11]
            .iter()
            .all(|n| fs::read(maps.join(n)).unwrap() == b"base")
    );
    fs::write(&last, "base").unwrap();
    let p = t.import(&update, None, None).unwrap();
    assert!(
        names
            .iter()
            .all(|n| fs::read(maps.join(n)).unwrap() == b"next")
    );
    t.unbind(&p.id).unwrap();
    assert!(
        names
            .iter()
            .all(|n| fs::read(maps.join(n)).unwrap() == b"base")
    );
    assert_eq!(fs::read(cache).unwrap(), b"keep");
}
