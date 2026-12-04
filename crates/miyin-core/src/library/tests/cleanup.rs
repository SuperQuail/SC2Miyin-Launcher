//! 卸载清理：我们建的空目录要跟着撤掉，用户的东西要留下（issue 反馈：空模组目录让游戏出错）。

use super::fixture::fixture;
use crate::library::install::{Manifest, Owner, Plan};

/// 装一个目录载荷，把目录链记下来；卸载后空的应当一起收掉。
#[test]
fn unloading_takes_our_empty_folders_with_it() {
    let fixture = fixture();
    let data = fixture.library.root();
    let work = fixture.work.path();

    let source = work.join("Archipelago.SC2Mod");
    std::fs::create_dir_all(source.join("Base.SC2Data")).expect("建源目录");
    std::fs::write(source.join("Base.SC2Data/Lib.galaxy"), b"x").expect("写");

    let mut manifest = Manifest::load_migrating(data, &fixture.installation);
    let owner = Owner::Mod {
        id: "archipelago".to_string(),
    };
    let mut plan = Plan::new(owner.clone());
    plan.push(&source, "Mods/Archipelago.SC2Mod");
    manifest
        .apply(data, &fixture.installation, &plan)
        .expect("装");

    assert!(
        manifest
            .dirs
            .iter()
            .any(|dir| dir == "Mods/Archipelago.SC2Mod/Base.SC2Data"),
        "新建的目录要记账",
    );

    let installed = fixture.installation.mods_root.join("Archipelago.SC2Mod");
    assert!(installed.join("Base.SC2Data/Lib.galaxy").is_file());

    manifest
        .remove(data, &fixture.installation, &owner)
        .expect("撤");

    assert!(!installed.exists(), "空文件夹应当随卸载一起收掉");
    assert!(
        !manifest
            .dirs
            .iter()
            .any(|dir| dir.starts_with("Mods/Archipelago")),
        "账上不该留已经收掉的目录",
    );
}

/// 同一个目录里还有用户自己的文件时，目录必须留下，账也留着（等以后空了再收）。
#[test]
fn user_files_keep_our_folders_alive() {
    let fixture = fixture();
    let data = fixture.library.root();
    let work = fixture.work.path();

    let source = work.join("Archipelago.SC2Mod");
    std::fs::create_dir_all(source.join("Base.SC2Data")).expect("建源目录");
    std::fs::write(source.join("Base.SC2Data/Lib.galaxy"), b"x").expect("写");

    let mut manifest = Manifest::load_migrating(data, &fixture.installation);
    let owner = Owner::Mod {
        id: "archipelago".to_string(),
    };
    let mut plan = Plan::new(owner.clone());
    plan.push(&source, "Mods/Archipelago.SC2Mod");
    manifest
        .apply(data, &fixture.installation, &plan)
        .expect("装");

    // 用户往 `Mods` 里放了自己的东西
    let user_file = fixture.installation.mods_root.join("user-readme.txt");
    std::fs::write(&user_file, b"keep").expect("写");

    manifest
        .remove(data, &fixture.installation, &owner)
        .expect("撤");

    assert!(
        fixture.installation.mods_root.is_dir(),
        "还有用户文件，目录不能删"
    );
    assert!(user_file.is_file(), "用户文件一个字节都不能动");
    assert!(
        manifest.dirs.iter().any(|dir| dir == "Mods"),
        "目录还在，账也要留着",
    );
}

/// 文件载荷：连父目录链一起记账，卸载后逐层收空。
#[test]
fn file_payload_removes_the_empty_parent_chain() {
    let fixture = fixture();
    let data = fixture.library.root();
    let work = fixture.work.path();

    let map = work.join("01.SC2Map");
    std::fs::write(&map, b"map").expect("写");

    let mut manifest = Manifest::load_migrating(data, &fixture.installation);
    let owner = Owner::Mod {
        id: "map-only".to_string(),
    };
    let mut plan = Plan::new(owner.clone());
    plan.push(&map, "Maps/Campaign/void/01.SC2Map");
    manifest
        .apply(data, &fixture.installation, &plan)
        .expect("装");

    let void = fixture.installation.campaign_maps_root.join("void");
    assert!(void.join("01.SC2Map").is_file());

    manifest
        .remove(data, &fixture.installation, &owner)
        .expect("撤");

    assert!(!void.exists(), "空的地图子目录要收掉");
    assert!(manifest.dirs.is_empty(), "整条链都收干净了");
}
