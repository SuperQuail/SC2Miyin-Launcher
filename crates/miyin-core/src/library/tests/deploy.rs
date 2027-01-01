//! 部署前快速冲突检查与清空 Maps / Mods。

use super::fixture::*;
use crate::library::install::{AbortOnBusy, Manifest};
use crate::library::{
    ClearMode, DeployConflictKind, ImportMode, activate, clear_maps_and_mods, deployment_conflicts,
    disable_conflicting_mods, import,
};

fn custom_zip(
    f: &Fixture,
    file: &str,
    title: &str,
    id: &str,
    entries: Vec<(String, String)>,
) -> std::path::PathBuf {
    let mut owned = vec![(
        "metadata.txt".to_string(),
        format!("title={title}\nid={id}\ncampaign=custom\nversion=1.0\n"),
    )];
    owned.extend(entries);
    let borrowed: Vec<(&str, &str)> = owned
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    build_zip(f.work.path(), file, &borrowed)
}

#[test]
fn deployment_conflicts_flags_other_enabled_mod_and_unmanaged_files() {
    let f = fixture();
    let lib = &f.library;
    let installation = &f.installation;

    let a = import(
        lib,
        &custom_zip(
            &f,
            "a.zip",
            "A Mod",
            "a.mod",
            vec![
                (
                    "Maps/ArchipelagoCampaign/WoL/shared.SC2Map/DocumentInfo".into(),
                    "a".into(),
                ),
                ("Maps/SlayZhCNRuntime/WoL/runtime.SC2Map".into(), "a".into()),
                ("Mods/Shared.SC2Mod/DocumentInfo".into(), "a".into()),
            ],
        ),
        "custom",
        ImportMode::Rename,
    )
    .expect("import A");
    let b = import(
        lib,
        &custom_zip(
            &f,
            "b.zip",
            "B Mod",
            "b.mod",
            vec![
                (
                    "Maps/ArchipelagoCampaign/WoL/shared.SC2Map/DocumentInfo".into(),
                    "b".into(),
                ),
                (
                    "Maps/ArchipelagoCampaign/WoL/only-b.SC2Map/DocumentInfo".into(),
                    "b".into(),
                ),
                ("Maps/SlayZhCNRuntime/WoL/runtime.SC2Map".into(), "b".into()),
                ("Mods/Shared.SC2Mod/DocumentInfo".into(), "b".into()),
            ],
        ),
        "custom",
        ImportMode::Rename,
    )
    .expect("import B");

    // 空游戏目录里没有冲突
    assert!(
        deployment_conflicts(lib, installation, "custom", &b.id)
            .expect("check")
            .is_empty()
    );
    activate(lib, installation, "custom", Some(&a.id)).expect("activate A");

    // 同一自制槽位的另一个 Mod 占用同名目标：三个重复目标都要报出来
    let found = deployment_conflicts(lib, installation, "custom", &b.id).expect("check");
    let shared: Vec<_> = found
        .iter()
        .filter(|item| item.kind == DeployConflictKind::OtherMod)
        .collect();
    assert_eq!(shared.len(), 3, "应报出 3 个被 A Mod 占用的目标：{found:?}");
    assert!(shared.iter().all(|item| {
        item.owner
            .as_deref()
            .is_some_and(|owner| owner.contains("A Mod"))
    }));

    // 目标位置有未托管的现有文件：属于冲突，但不读取包内文件内容
    let unmanaged = installation
        .root
        .join("Maps/ArchipelagoCampaign/WoL/only-b.SC2Map");
    std::fs::create_dir_all(&unmanaged).expect("create unmanaged");
    std::fs::write(unmanaged.join("leftover"), b"x").expect("write unmanaged");
    let found = deployment_conflicts(lib, installation, "custom", &b.id).expect("check");
    let flagged = found
        .iter()
        .find(|item| item.target == "Maps/ArchipelagoCampaign/WoL/only-b.SC2Map")
        .expect("unmanaged target reported");
    assert_eq!(flagged.kind, DeployConflictKind::Unmanaged);
    assert_eq!(flagged.owner, None);
}

#[test]
fn clearing_maps_and_mods_removes_records_and_unblocks_deployment() {
    let f = fixture();
    let lib = &f.library;
    let installation = &f.installation;

    let a = import(
        lib,
        &custom_zip(
            &f,
            "a.zip",
            "A Mod",
            "a.mod",
            vec![
                (
                    "Maps/ArchipelagoCampaign/WoL/shared.SC2Map/DocumentInfo".into(),
                    "a".into(),
                ),
                ("Mods/Shared.SC2Mod/DocumentInfo".into(), "a".into()),
            ],
        ),
        "custom",
        ImportMode::Rename,
    )
    .expect("import A");
    let b = import(
        lib,
        &custom_zip(
            &f,
            "b.zip",
            "B Mod",
            "b.mod",
            vec![
                (
                    "Maps/ArchipelagoCampaign/WoL/shared.SC2Map/DocumentInfo".into(),
                    "b".into(),
                ),
                (
                    "Maps/ArchipelagoCampaign/WoL/only-b.SC2Map/DocumentInfo".into(),
                    "b".into(),
                ),
                ("Mods/Shared.SC2Mod/DocumentInfo".into(), "b".into()),
            ],
        ),
        "custom",
        ImportMode::Rename,
    )
    .expect("import B");

    activate(lib, installation, "custom", Some(&a.id)).expect("activate A");
    std::fs::create_dir_all(installation.root.join("Maps/Control")).expect("manual map");
    std::fs::write(installation.root.join("Maps/Control/keep.SC2Map"), b"x").expect("manual map");
    assert!(
        !deployment_conflicts(lib, installation, "custom", &b.id)
            .expect("check")
            .is_empty()
    );

    clear_maps_and_mods(lib, installation, ClearMode::Delete).expect("clear");
    // Maps / Mods 仍在，但内容已清空
    assert!(installation.root.join("Maps").is_dir());
    assert!(installation.root.join("Mods").is_dir());
    assert_eq!(
        std::fs::read_dir(installation.root.join("Maps"))
            .expect("read")
            .count(),
        0
    );
    assert_eq!(
        std::fs::read_dir(installation.root.join("Mods"))
            .expect("read")
            .count(),
        0
    );
    // 安装清单里 Maps / Mods 下的记录一并移除，槽位启用标记清空
    let manifest = Manifest::load(lib.root());
    assert!(manifest.files.iter().all(|item| {
        let top = item.target.split('/').next().unwrap_or("");
        top != "Maps" && top != "Mods"
    }));
    assert!(manifest.dirs.iter().all(|dir| {
        let top = dir.split('/').next().unwrap_or("");
        top != "Maps" && top != "Mods"
    }));
    assert!(slot(&f, "custom").active.is_none());

    // 清空后重新检查不再有冲突，可以正常部署 B，且 A 不再算启用
    assert!(
        deployment_conflicts(lib, installation, "custom", &b.id)
            .expect("check")
            .is_empty()
    );
    activate(lib, installation, "custom", Some(&b.id)).expect("activate B");
    assert!(
        installation
            .root
            .join("Mods/Shared.SC2Mod/DocumentInfo")
            .is_file()
    );
    assert!(
        !crate::library::activation::variant_enabled(lib, Some(installation), "custom", &a.id),
        "A 的文件已被清空，不应仍算启用"
    );
}

#[test]
fn disabling_conflicting_mods_keeps_its_content_and_unblocks_deployment() {
    let f = fixture();
    let lib = &f.library;
    let installation = &f.installation;
    let a = import(
        lib,
        &custom_zip(
            &f,
            "a.zip",
            "A Mod",
            "a.mod",
            vec![
                (
                    "Maps/ArchipelagoCampaign/WoL/shared.SC2Map/DocumentInfo".into(),
                    "a".into(),
                ),
                ("Mods/Shared.SC2Mod/DocumentInfo".into(), "a".into()),
            ],
        ),
        "custom",
        ImportMode::Rename,
    )
    .expect("import A");
    let b = import(
        lib,
        &custom_zip(
            &f,
            "b.zip",
            "B Mod",
            "b.mod",
            vec![
                (
                    "Maps/ArchipelagoCampaign/WoL/shared.SC2Map/DocumentInfo".into(),
                    "b".into(),
                ),
                (
                    "Maps/ArchipelagoCampaign/WoL/only-b.SC2Map/DocumentInfo".into(),
                    "b".into(),
                ),
                ("Mods/Shared.SC2Mod/DocumentInfo".into(), "b".into()),
            ],
        ),
        "custom",
        ImportMode::Rename,
    )
    .expect("import B");
    activate(lib, installation, "custom", Some(&a.id)).expect("activate A");

    // 存在未托管冲突时不能只靠停用 Mod 处理
    let leftover = installation
        .root
        .join("Maps/ArchipelagoCampaign/WoL/only-b.SC2Map");
    std::fs::create_dir_all(leftover.parent().expect("parent")).expect("mkdir");
    std::fs::write(&leftover, b"x").expect("write");
    assert!(
        disable_conflicting_mods(lib, installation, "custom", &b.id, &mut AbortOnBusy).is_err()
    );
    std::fs::remove_file(&leftover).expect("cleanup");

    // 停用冲突的 A：A 的文件撤下，Mod 仍留在库里，可以重新启用
    disable_conflicting_mods(lib, installation, "custom", &b.id, &mut AbortOnBusy)
        .expect("disable conflicts");
    assert!(
        deployment_conflicts(lib, installation, "custom", &b.id)
            .expect("check")
            .is_empty()
    );
    assert!(!installation.root.join("Mods/Shared.SC2Mod").exists());
    assert!(
        !crate::library::activation::variant_enabled(lib, Some(installation), "custom", &a.id),
        "A 的文件已撤下，不应仍算启用"
    );
    assert!(
        slot(&f, "custom")
            .variants
            .iter()
            .any(|item| item.id == a.id),
        "A 的 Mod 目录仍保留在库里"
    );

    activate(lib, installation, "custom", Some(&b.id)).expect("activate B");
    activate(lib, installation, "custom", Some(&a.id)).expect("A 可重新启用");
}
