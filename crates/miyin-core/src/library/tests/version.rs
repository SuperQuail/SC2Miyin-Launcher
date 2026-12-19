//! 版本比较、导入冲突、覆盖更新与重命名后导入。

use super::fixture::*;
use crate::library::{
    ImportMode, VariantChanges, VersionRelation, activate, compare_versions, conflict_for, import,
    update_variant,
};

#[test]
fn version_comparison_is_lenient() {
    use std::cmp::Ordering;

    assert_eq!(compare_versions("1.4.2", "1.4.10"), Some(Ordering::Less));
    assert_eq!(compare_versions("1.5.0", "1.4.2"), Some(Ordering::Greater));
    assert_eq!(compare_versions("v0.53", "0.53"), Some(Ordering::Equal));
    assert_eq!(compare_versions("1.32", "1.3"), Some(Ordering::Greater));

    // 认不出来就返回 None，绝不瞎猜
    assert_eq!(compare_versions("正式版", "1.0"), None);
    assert_eq!(compare_versions("", "1.0"), None);
    assert_eq!(compare_versions("abc", "def"), None);
}

#[test]
fn conflict_detection_matches_by_id_then_name() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let package = build_zip(
        fixture.work.path(),
        "golden.zip",
        &[
            (
                "metadata.txt",
                "title=黄金之遗\nid=HTXL.golden\ncampaign=Lotv\nversion=1.32\n",
            ),
            ("paiur01.SC2Map", "stub"),
        ],
    );
    let variant = import(&fixture.library, &package, "lotv", ImportMode::Rename).expect("import");
    assert_eq!(variant.registration_id.as_deref(), Some("HTXL.golden"));

    // 同一个注册 ID -> 命中，且能比较版本
    let conflict = conflict_for(
        &fixture.library,
        "lotv",
        Some("htxl.GOLDEN"),
        "改了个名字",
        Some("1.40"),
    )
    .expect("应当命中同 ID 的已有版本");
    assert!(conflict.same_id);
    assert_eq!(conflict.existing_id, variant.id);
    assert_eq!(conflict.relation, VersionRelation::Newer);

    // 没有 ID 时按名字兜底
    let by_name = conflict_for(&fixture.library, "lotv", None, "黄金之遗", Some("1.30"))
        .expect("应当按名字命中");
    assert!(!by_name.same_id);
    assert_eq!(by_name.relation, VersionRelation::Older);

    // 都不匹配 -> 没有冲突
    assert!(conflict_for(&fixture.library, "lotv", None, "别的战役", Some("9.9")).is_none());
}

#[test]
fn rename_mode_keeps_both_versions() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let first = import(
        &fixture.library,
        &package(&fixture, "a.zip", "重生", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("first");
    let second = import(
        &fixture.library,
        &package(&fixture, "b.zip", "重生", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("second");

    assert_ne!(first.id, second.id);
    assert_eq!(
        slot(&fixture, "wol").variants.len(),
        2,
        "重命名模式应当两者并存"
    );
}

#[test]
fn overwrite_mode_replaces_in_place_and_keeps_identity() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let old = build_zip(
        fixture.work.path(),
        "old.zip",
        &[
            (
                "metadata.txt",
                "title=重生\nid=creator.reborn\ncampaign=WOL\nversion=1.0\n",
            ),
            ("maps/old.SC2Map", "stub"),
        ],
    );
    let first = import(&fixture.library, &old, "wol", ImportMode::Rename).expect("first");
    assert_eq!(first.version.as_deref(), Some("1.0"));

    let new = build_zip(
        fixture.work.path(),
        "new.zip",
        &[
            (
                "metadata.txt",
                "title=重生\nid=creator.reborn\ncampaign=WOL\nversion=2.0\n",
            ),
            ("maps/new.SC2Map", "stub"),
        ],
    );
    let second = import(&fixture.library, &new, "wol", ImportMode::Overwrite).expect("overwrite");

    // 覆盖更新沿用同一个目录名，因此挂在它身上的补丁绑定不受影响
    assert_eq!(second.id, first.id);
    assert_eq!(second.version.as_deref(), Some("2.0"));
    assert_eq!(
        slot(&fixture, "wol").variants.len(),
        1,
        "覆盖更新不应留下旧记录"
    );

    let installed = fixture.library.slot_dir("wol").join(&second.id);
    assert!(installed.join("metadata.txt").is_file());
    assert!(
        !installed.join("maps").join("old.SC2Map").exists(),
        "旧版本内容应当被换掉"
    );
    assert!(installed.join("maps").join("new.SC2Map").is_file());
}

/// 覆盖更新换的是整个版本目录，但面板数据目录（`.miyin-data/`）得跟着搬过去。
#[test]
fn overwrite_keeps_panel_data() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let old = build_zip(
        fixture.work.path(),
        "panel-old.zip",
        &[
            (
                "metadata.txt",
                "title=面板战役\nid=creator.panel\ncampaign=WOL\nversion=1.0\n",
            ),
            ("maps/old.SC2Map", "stub"),
        ],
    );
    let first = import(&fixture.library, &old, "wol", ImportMode::Rename).expect("first");

    // 面板会写的东西放在 `.miyin-data/` 下
    let data = fixture
        .library
        .slot_dir("wol")
        .join(&first.id)
        .join(crate::library::PANEL_DATA_DIR);
    std::fs::create_dir_all(data.join("Config")).expect("config dir");
    std::fs::write(data.join("Config/settings.json"), "keep").expect("config");
    std::fs::create_dir_all(data.join("Runs/1")).expect("runs");

    let new = build_zip(
        fixture.work.path(),
        "panel-new.zip",
        &[
            (
                "metadata.txt",
                "title=面板战役\nid=creator.panel\ncampaign=WOL\nversion=2.0\n",
            ),
            ("maps/new.SC2Map", "stub"),
        ],
    );
    let second = import(&fixture.library, &new, "wol", ImportMode::Overwrite).expect("overwrite");

    assert_eq!(second.id, first.id);
    assert_eq!(
        std::fs::read_to_string(data.join("Config/settings.json")).expect("数据应当还在"),
        "keep"
    );
    assert!(data.join("Runs/1").is_dir(), "面板数据整棵搬过来");
    assert!(
        !data
            .parent()
            .expect("版本目录")
            .join("maps/old.SC2Map")
            .exists(),
        "旧内容仍然要换掉"
    );
}

/// 新包标题变更仍沿用原版本标识，并保留面板数据。
#[test]
fn replace_moves_panel_data_to_the_new_version_directory() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let old = build_zip(
        fixture.work.path(),
        "swap-old.zip",
        &[
            (
                "metadata.txt",
                "title=面板战役\nid=creator.swap\ncampaign=WOL\nversion=1.0\n",
            ),
            ("maps/old.SC2Map", "stub"),
        ],
    );
    let first = import(&fixture.library, &old, "wol", ImportMode::Rename).expect("first");
    let slot_dir = fixture.library.slot_dir("wol");
    let data = slot_dir
        .join(&first.id)
        .join(crate::library::PANEL_DATA_DIR);
    std::fs::create_dir_all(data.join("Config")).expect("config dir");
    std::fs::write(data.join("Config/settings.json"), "keep").expect("config");

    let new = build_zip(
        fixture.work.path(),
        "swap-new.zip",
        &[
            (
                "metadata.txt",
                "title=新版面板战役\nid=creator.swap2\ncampaign=WOL\nversion=2.0\n",
            ),
            ("maps/new.SC2Map", "stub"),
        ],
    );
    let replaced = crate::library::replace_variant(
        &fixture.library,
        &fixture.installation,
        "wol",
        &first.id,
        &new,
    )
    .expect("replace");

    assert_eq!(replaced.variant.id, first.id);
    assert_eq!(replaced.variant.name, "新版面板战役");
    assert_eq!(
        crate::saves::isolation_key(&fixture.library, "wol", Some(&first.id)),
        "wol/creator.swap"
    );
    let moved = slot_dir
        .join(&replaced.variant.id)
        .join(crate::library::PANEL_DATA_DIR);
    assert_eq!(
        std::fs::read_to_string(moved.join("Config/settings.json")).expect("数据应当还在"),
        "keep"
    );
    assert!(
        !std::fs::read_dir(&slot_dir)
            .expect("read slot")
            .flatten()
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .starts_with(".panel-data-")),
        "暂存目录不该留下"
    );
}

#[test]
fn overwrite_reactivates_a_previously_installed_variant() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let old = build_zip(
        fixture.work.path(),
        "active-old.zip",
        &[
            (
                "metadata.txt",
                "title=Active Reborn\nid=creator.active\ncampaign=WOL\nversion=1.0\n",
            ),
            ("maps/old.SC2Map", "old"),
        ],
    );
    let first = import(&fixture.library, &old, "wol", ImportMode::Rename).expect("first");
    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&first.id),
    )
    .expect("activate");

    let new = build_zip(
        fixture.work.path(),
        "active-new.zip",
        &[
            (
                "metadata.txt",
                "title=Active Reborn\nid=creator.active\ncampaign=WOL\nversion=2.0\n",
            ),
            ("maps/new.SC2Map", "new"),
        ],
    );
    let imported = crate::library::import_for_installation(
        &fixture.library,
        &fixture.installation,
        &new,
        "wol",
        ImportMode::Overwrite,
        None,
        None,
    )
    .expect("overwrite active");

    assert_eq!(imported.variant.id, first.id);
    assert_eq!(
        slot(&fixture, "wol").active.as_deref(),
        Some(first.id.as_str())
    );
    assert!(
        !fixture
            .installation
            .campaign_maps_root
            .join("old.SC2Map")
            .exists()
    );
    assert!(
        fixture
            .installation
            .campaign_maps_root
            .join("new.SC2Map")
            .is_file()
    );
}

#[test]
fn overwrite_reactivates_only_the_affected_custom_variant() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let first_package = build_zip(
        fixture.work.path(),
        "custom-first.zip",
        &[
            (
                "metadata.txt",
                "title=Custom One\nid=creator.custom-one\ncampaign=custom\nversion=1.0\n",
            ),
            ("Maps/CustomCampaigns/One/one.SC2Map", "one"),
        ],
    );
    let second_package = build_zip(
        fixture.work.path(),
        "custom-second.zip",
        &[
            (
                "metadata.txt",
                "title=Custom Two\nid=creator.custom-two\ncampaign=custom\nversion=1.0\n",
            ),
            ("Maps/CustomCampaigns/Two/two.SC2Map", "two"),
        ],
    );
    let first = import(
        &fixture.library,
        &first_package,
        "custom",
        ImportMode::Rename,
    )
    .expect("first");
    let second = import(
        &fixture.library,
        &second_package,
        "custom",
        ImportMode::Rename,
    )
    .expect("second");
    activate(
        &fixture.library,
        &fixture.installation,
        "custom",
        Some(&first.id),
    )
    .expect("activate first");
    activate(
        &fixture.library,
        &fixture.installation,
        "custom",
        Some(&second.id),
    )
    .expect("activate second");
    assert!(
        crate::library::activation::enabled_variants(&fixture.library, &fixture.installation)
            .contains(&("custom".to_string(), first.id.clone()))
    );

    let replacement = build_zip(
        fixture.work.path(),
        "custom-first-new.zip",
        &[
            (
                "metadata.txt",
                "title=Custom One\nid=creator.custom-one\ncampaign=custom\nversion=2.0\n",
            ),
            ("Maps/CustomCampaigns/One/new.SC2Map", "new"),
        ],
    );
    let imported = crate::library::import_for_installation(
        &fixture.library,
        &fixture.installation,
        &replacement,
        "custom",
        ImportMode::Overwrite,
        None,
        None,
    )
    .expect("overwrite custom");
    assert_eq!(imported.variant.id, first.id);
    assert_eq!(
        slot(&fixture, "custom").active.as_deref(),
        Some(second.id.as_str())
    );
    let enabled =
        crate::library::activation::enabled_variants(&fixture.library, &fixture.installation);
    assert!(
        enabled.contains(&("custom".to_string(), first.id.clone())),
        "{enabled:?}"
    );
    assert!(
        enabled.contains(&("custom".to_string(), second.id.clone())),
        "{enabled:?}"
    );
}

#[test]
fn editing_metadata_keeps_content_and_directory() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let variant = import(
        &fixture.library,
        &package(&fixture, "a.zip", "原名", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import");

    let updated = update_variant(
        &fixture.library,
        "wol",
        &variant.id,
        VariantChanges {
            name: Some("改过的名字".to_string()),
            author: Some("某位作者".to_string()),
            registration_id: Some("someone.reborn".to_string()),
            version: Some("1.2.3".to_string()),
            description: Some("新描述".to_string()),
            declared_mods: None,
        },
    )
    .expect("update");

    assert_eq!(updated.name, "改过的名字");
    assert_eq!(updated.author.as_deref(), Some("某位作者"));
    assert_eq!(updated.registration_id.as_deref(), Some("someone.reborn"));
    // 版本号能改，而且存的是规范形式
    assert_eq!(updated.version.as_deref(), Some("1.2.3"));
    assert_eq!(updated.description.as_deref(), Some("新描述"));

    // 改名不动目录：补丁绑定的锚点必须稳定
    assert_eq!(updated.id, variant.id);
    let dir = fixture.library.slot_dir("wol").join(&updated.id);
    assert!(dir.join("metadata.txt").is_file(), "包内容不应被动过");

    // 改动要落盘
    let reloaded = slot(&fixture, "wol");
    assert_eq!(reloaded.variants[0].name, "改过的名字");

    // 空名字要被拒绝，而不是写进去
    let rejected = update_variant(
        &fixture.library,
        "wol",
        &variant.id,
        VariantChanges {
            name: Some("   ".to_string()),
            ..VariantChanges::default()
        },
    );
    assert!(rejected.is_err(), "空战役名应当被拒绝");

    // 作者留空 = 清空，界面上会显示成未知作者
    let cleared = update_variant(
        &fixture.library,
        "wol",
        &variant.id,
        VariantChanges {
            author: Some(String::new()),
            ..VariantChanges::default()
        },
    )
    .expect("clear author");
    assert_eq!(cleared.author, None);
}

#[derive(Clone, Copy, Debug)]
enum Failure {
    InvalidPackage,
    Extraction,
    Panel,
    Index,
    Reinstall,
    MissingBackup,
    Manifest,
}

fn failed_update(failure: Failure, explicit: bool) {
    use crate::library::{Binding, Manifest, PANEL_DATA_DIR, binding_key, incremental_patch};
    use crate::progress::{Stage, with_reporter};
    use std::fs;

    let f = fixture();
    let lib = &f.library;
    let maps = &f.installation.campaign_maps_root;
    fs::create_dir_all(maps).unwrap();
    fs::write(maps.join("old.SC2Map"), "original").unwrap();
    fs::write(maps.join("a.SC2Map"), "other").unwrap();
    let old = package(&f, "old.zip", "Campaign", &["old.SC2Map"]);
    let first = import(lib, &old, "wol", ImportMode::Rename).unwrap();
    let root = lib.slot_dir("wol").join(&first.id);
    let panel = root.join(PANEL_DATA_DIR).join("settings");
    fs::write(&panel, "user").unwrap();
    let mut index = lib.index();
    index.bindings.insert(
        binding_key("wol", &first.id),
        vec![Binding {
            patch_id: "saved".into(),
            enabled: false,
            priority: 7,
        }],
    );
    lib.save_index(&index).unwrap();
    let backup = lib
        .root()
        .join("version-backups/wol")
        .join(&first.id)
        .join("1");
    fs::create_dir_all(&backup).unwrap();
    fs::write(backup.join("backup.json"), r#"[{"id":"1","from_version":"0.9","to_version":"1.0","size_bytes":0,"created_at":1},{"payloads":[],"map_count":1,"mod_count":0,"size_bytes":4},[]]"#).unwrap();
    activate(lib, &f.installation, "wol", Some(&first.id)).unwrap();
    let before = fs::read(lib.index_path()).unwrap();
    let manifest = Manifest::path(lib.root());
    let installed = fs::read(&manifest).unwrap();
    let original = lib
        .backup_dir()
        .join(Manifest::load(lib.root()).files[0].backup.as_ref().unwrap());

    let new = f.work.path().join("new");
    fs::create_dir(&new).unwrap();
    let title = if explicit { "Renamed" } else { "Campaign" };
    fs::write(
        new.join("metadata.txt"),
        format!("title={title}\ncampaign=WOL\nversion=2.0\n"),
    )
    .unwrap();
    if !matches!(failure, Failure::InvalidPackage) {
        fs::write(new.join("a.SC2Map"), "a").unwrap();
        fs::write(new.join("z.SC2Map"), "z").unwrap();
    }
    match failure {
        Failure::MissingBackup => fs::rename(&original, original.with_extension("saved")).unwrap(),
        Failure::Index => fs::create_dir(lib.index_path().with_extension("tmp")).unwrap(),
        Failure::Manifest => fs::create_dir(manifest.with_extension("tmp")).unwrap(),
        Failure::Panel => fs::write(new.join(PANEL_DATA_DIR), "invalid").unwrap(),
        _ => {}
    }
    let source = new.clone();
    let target = root.clone();
    let result = with_reporter(
        move |event| {
            // 真实的中途读失败：清单已经列完，复制第二项前让源文件消失。
            let missing = match (failure, event.stage, event.files) {
                (Failure::Extraction, Stage::Install, 1) => source.join("z.SC2Map"),
                (Failure::Reinstall, Stage::InstallToGame, 1) => target.join("z.SC2Map"),
                _ => return,
            };
            fs::rename(&missing, missing.with_extension("gone")).unwrap();
        },
        || {
            if explicit {
                crate::library::replace_variant(lib, &f.installation, "wol", &first.id, &new)
                    .map(|_| ())
            } else {
                crate::library::import_for_installation(
                    lib,
                    &f.installation,
                    &new,
                    "wol",
                    ImportMode::Overwrite,
                    None,
                    None,
                )
                .map(|_| ())
            }
        },
    );

    let err = result.expect_err("更新应中止");
    if matches!(failure, Failure::MissingBackup) {
        assert!(err.to_string().contains("缺少原件备份"), "{err}");
        fs::rename(original.with_extension("saved"), &original).unwrap();
    }
    assert_eq!(
        fs::read_to_string(root.join("maps/old.SC2Map")).unwrap(),
        "stub"
    );
    assert_eq!(fs::read_to_string(panel).unwrap(), "user");
    assert_eq!(fs::read(lib.index_path()).unwrap(), before);
    assert_eq!(fs::read(&manifest).unwrap(), installed);
    assert_eq!(fs::read_to_string(&original).unwrap(), "original");
    assert_eq!(fs::read_to_string(maps.join("old.SC2Map")).unwrap(), "stub");
    assert_eq!(fs::read_to_string(maps.join("a.SC2Map")).unwrap(), "other");
    assert!(!maps.join("z.SC2Map").exists());
    assert_eq!(
        incremental_patch::list_backups(lib, "wol", &first.id)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(fs::read_dir(lib.slot_dir("wol")).unwrap().count(), 1);
    assert!(!fs::read_dir(&f.installation.root).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".miyin-update-")
    }));
    assert_eq!(slot(&f, "wol").active.as_deref(), Some(first.id.as_str()));
}

#[test]
fn replace_rejects_empty_package_before_removing_old_version() {
    failed_update(Failure::InvalidPackage, true);
}

#[test]
fn replace_preserves_old_version_on_extraction_error() {
    failed_update(Failure::Extraction, true);
}

#[test]
fn update_rejects_panel_data_collision() {
    for explicit in [false, true] {
        failed_update(Failure::Panel, explicit);
    }
}

#[test]
fn update_restores_old_version_on_index_write_error() {
    for explicit in [false, true] {
        failed_update(Failure::Index, explicit);
    }
}

#[test]
fn update_restores_old_version_on_manifest_write_error() {
    for explicit in [false, true] {
        failed_update(Failure::Manifest, explicit);
    }
}

#[test]
fn update_restores_old_version_after_partial_reinstall() {
    for explicit in [false, true] {
        failed_update(Failure::Reinstall, explicit);
    }
}

#[test]
fn update_stops_when_an_original_backup_is_missing() {
    failed_update(Failure::MissingBackup, true);
}

#[test]
fn rollback_collision_preserves_both_files_and_the_original_manifest() {
    use crate::library::{Manifest, replace_variant};
    use crate::progress::{Stage, with_reporter};
    use std::fs;

    let f = fixture();
    let lib = &f.library;
    let old = package(&f, "old.zip", "Campaign", &["old.SC2Map"]);
    let first = import(lib, &old, "wol", ImportMode::Rename).unwrap();
    activate(lib, &f.installation, "wol", Some(&first.id)).unwrap();
    let before = fs::read(Manifest::path(lib.root())).unwrap();
    let maps = f.installation.campaign_maps_root.clone();
    let occupied = maps.join("old.SC2Map");
    let new = package(&f, "new.zip", "Renamed", &["new.SC2Map"]);
    let source = lib.slot_dir("wol").join(&first.id).join("maps/new.SC2Map");
    let err = with_reporter(
        move |event| {
            if event.stage == Stage::InstallToGame {
                fs::create_dir_all(occupied.parent().unwrap()).unwrap();
                fs::write(&occupied, "external").unwrap();
                fs::rename(&source, source.with_extension("gone")).unwrap();
            }
        },
        || replace_variant(lib, &f.installation, "wol", &first.id, &new),
    )
    .unwrap_err();

    let recovery = fs::read_dir(&f.installation.root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.join("installed.json").is_file())
        .unwrap();
    assert!(
        err.to_string().contains(&recovery.display().to_string()),
        "{err}"
    );
    assert_eq!(fs::read(recovery.join("installed.json")).unwrap(), before);
    assert_eq!(
        fs::read_to_string(recovery.join("files/Maps/Campaign/old.SC2Map")).unwrap(),
        "stub"
    );
    assert_eq!(
        fs::read_to_string(maps.join("old.SC2Map")).unwrap(),
        "external"
    );
    assert!(
        lib.slot_dir("wol")
            .join(first.id)
            .join("maps/old.SC2Map")
            .exists()
    );
}

#[test]
fn overwrite_does_not_replace_an_unreadable_index() {
    let f = fixture();
    let path = package(&f, "new.zip", "Campaign", &["new.SC2Map"]);
    let index = f.library.index_path();
    std::fs::create_dir_all(f.library.root()).unwrap();
    std::fs::write(&index, "{broken").unwrap();
    import(&f.library, &path, "wol", ImportMode::Overwrite).unwrap_err();
    assert_eq!(std::fs::read_to_string(index).unwrap(), "{broken");
}

#[cfg(windows)]
#[test]
fn failed_component_copy_restores_the_old_tree_and_backup() {
    use crate::library::replace_variant;
    use crate::progress::{Stage, with_reporter};
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;

    let f = fixture();
    let folder = f.installation.campaign_maps_root.join("demo.SC2Map");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("original"), "original").unwrap();
    let old = package(&f, "old.zip", "Campaign", &["demo.SC2Map/old"]);
    let first = import(&f.library, &old, "wol", ImportMode::Rename).unwrap();
    activate(&f.library, &f.installation, "wol", Some(&first.id)).unwrap();
    // 让被占用的文件和其它文件落在同一批并行复制任务中。
    let maps: Vec<_> = (0..64).map(|i| format!("demo.SC2Map/{i}")).collect();
    let entries: Vec<_> = maps.iter().map(String::as_str).collect();
    let new = package(&f, "new.zip", "Campaign", &entries);
    let source = f
        .library
        .slot_dir("wol")
        .join(&first.id)
        .join("maps/demo.SC2Map/31");
    let mut held = None;
    with_reporter(
        move |event| {
            if event.stage == Stage::InstallToGame && held.is_none() {
                held = Some(
                    fs::OpenOptions::new()
                        .read(true)
                        .share_mode(0)
                        .open(&source)
                        .unwrap(),
                );
            }
        },
        || replace_variant(&f.library, &f.installation, "wol", &first.id, &new),
    )
    .unwrap_err();
    assert_eq!(fs::read_to_string(folder.join("old")).unwrap(), "stub");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    activate(&f.library, &f.installation, "wol", None).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("original")).unwrap(),
        "original"
    );
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
}
