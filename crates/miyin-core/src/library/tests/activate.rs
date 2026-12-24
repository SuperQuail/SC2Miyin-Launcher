//! 启用 / 停用 / 切换 / 回滚，以及两个战役抢同一个目标时的激活冲突。

use super::fixture::*;
use crate::library::{ImportMode, activate, conflicts, import, remove_variant};
use std::path::PathBuf;

#[test]
fn map_launch_reuses_intact_files_but_repairs_changed_or_missing_payloads() {
    use crate::library::{activation::prepare_map_launch, install::AbortOnBusy};
    use std::fs;

    let f = fixture();
    let pack = build_zip(
        f.work.path(),
        "custom.zip",
        &[
            ("maps/one.SC2Map", "one"),
            ("maps/two.SC2Map", "two"),
            ("Mods/Test.SC2Mod/Base.SC2Data/x", "mod"),
        ],
    );
    let v = import(&f.library, &pack, "custom", ImportMode::Rename).unwrap();
    let launch = || {
        prepare_map_launch(
            &f.library,
            &f.installation,
            "custom",
            &v.id,
            &mut AbortOnBusy,
        )
        .expect("打开关卡")
    };
    launch();
    let component = f.installation.mods_root.join("Test.SC2Mod/Base.SC2Data/x");
    let link = f.work.path().join("original");
    fs::hard_link(&component, &link).unwrap();
    launch();
    // 写入旧文件的硬链接，只有未撤装时游戏目录中的文件才会同步变化。
    fs::write(&link, "bad").unwrap();
    assert_eq!(fs::read(&component).unwrap(), b"bad");
    launch();
    assert_eq!(fs::read(&component).unwrap(), b"mod");
    fs::remove_file(&component).unwrap();
    launch();
    assert_eq!(fs::read(&component).unwrap(), b"mod");
    f.library.set_mounted_mods("custom", &v.id, &[]).unwrap();
    launch();
    assert!(!component.exists(), "取消挂载后不能复用旧计划");
}

#[test]
fn map_launch_restores_the_campaign_group_even_when_already_installed() {
    use crate::library::{activation::prepare_map_launch, install::AbortOnBusy};
    use crate::saves;
    use std::fs;

    let mut f = fixture();
    let docs = f.work.path().join("documents");
    let banks = docs.join("Banks");
    f.installation.documents_root = Some(docs);
    fs::create_dir_all(&banks).unwrap();
    let progress = banks.join("progress.SC2Bank");
    fs::write(&progress, b"original").unwrap();
    let root = f.library.root();
    let original = saves::set_isolation(root, &banks, true)
        .unwrap()
        .active
        .unwrap();
    let pack = package(&f, "custom.zip", "剧情", &["story.SC2Map"]);
    let v = import(&f.library, &pack, "custom", ImportMode::Rename).unwrap();
    activate(&f.library, &f.installation, "custom", Some(&v.id)).unwrap();
    fs::create_dir_all(&banks).unwrap();
    fs::write(&progress, b"story").unwrap();
    saves::switch(root, &banks, &original).unwrap();
    assert_eq!(fs::read(&progress).unwrap(), b"original");
    prepare_map_launch(
        &f.library,
        &f.installation,
        "custom",
        &v.id,
        &mut AbortOnBusy,
    )
    .unwrap();
    assert_eq!(fs::read(&progress).unwrap(), b"story");
}

#[test]
fn activate_then_deactivate_restores_vanilla() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let variant = import(
        &fixture.library,
        &package(&fixture, "a.zip", "重生", &["01.SC2Map", "02.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import");

    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&variant.id),
    )
    .expect("activate");

    // 自由之翼的地图直接放在 Maps/Campaign 根下
    let target = fixture.installation.campaign_maps_root.join("01.SC2Map");
    assert!(target.is_file(), "启用后地图应出现在官方战役目录");

    let wol = slot(&fixture, "wol");
    assert_eq!(wol.active.as_deref(), Some(variant.id.as_str()));
    assert_eq!(wol.active_name.as_deref(), Some("重生"));

    activate(&fixture.library, &fixture.installation, "wol", None).expect("deactivate");

    assert!(!target.exists(), "切回原版后我们放的文件必须被清理");
    assert_eq!(slot(&fixture, "wol").active, None);
}

#[test]
fn switching_between_versions_swaps_files() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let a = import(
        &fixture.library,
        &package(&fixture, "a.zip", "版本A", &["A.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import a");
    let b = import(
        &fixture.library,
        &package(&fixture, "b.zip", "版本B", &["B.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import b");

    activate(&fixture.library, &fixture.installation, "wol", Some(&a.id)).expect("activate a");
    assert!(
        fixture
            .installation
            .campaign_maps_root
            .join("A.SC2Map")
            .is_file()
    );

    activate(&fixture.library, &fixture.installation, "wol", Some(&b.id)).expect("activate b");
    assert!(
        !fixture
            .installation
            .campaign_maps_root
            .join("A.SC2Map")
            .exists(),
        "切换后原版本的文件应消失"
    );
    assert!(
        fixture
            .installation
            .campaign_maps_root
            .join("B.SC2Map")
            .is_file()
    );
}

#[test]
fn official_map_is_backed_up_and_restored() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();

    // 造一个"官方地图"
    std::fs::create_dir_all(&fixture.installation.campaign_maps_root).expect("mkdir");
    let official = fixture.installation.campaign_maps_root.join("01.SC2Map");
    std::fs::write(&official, b"OFFICIAL").expect("write official");

    let variant = import(
        &fixture.library,
        &package(&fixture, "a.zip", "重生", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import");
    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&variant.id),
    )
    .expect("activate");

    assert_eq!(std::fs::read(&official).expect("read"), b"stub");

    activate(&fixture.library, &fixture.installation, "wol", None).expect("deactivate");
    assert_eq!(
        std::fs::read(&official).expect("read"),
        b"OFFICIAL",
        "官方地图必须被原样还原"
    );
}

#[test]
fn removing_active_version_switches_back_to_vanilla_first() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let variant = import(
        &fixture.library,
        &package(&fixture, "a.zip", "重生", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import");
    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&variant.id),
    )
    .expect("activate");

    remove_variant(&fixture.library, &fixture.installation, "wol", &variant.id).expect("remove");

    assert!(
        !fixture
            .installation
            .campaign_maps_root
            .join("01.SC2Map")
            .exists()
    );
    let wol = slot(&fixture, "wol");
    assert!(wol.variants.is_empty());
    assert_eq!(wol.active, None);
}

#[test]
fn different_owners_do_not_clobber_each_other() {
    use crate::library::install::{Manifest, Owner, Plan};

    let fixture = fixture();
    let data = fixture.library.root();
    let work = fixture.work.path();

    let a = work.join("a.SC2Map");
    let b = work.join("b.SC2Map");
    std::fs::write(&a, b"aaa").expect("写");
    std::fs::write(&b, b"bbb").expect("写");

    let mut manifest = Manifest::load_migrating(data, &fixture.installation);

    // 战役 A 铺一张地图
    let mut plan_a = Plan::new(Owner::Campaign {
        slot: "wol".to_string(),
        variant: "v1".to_string(),
    });
    plan_a.push(&a, "Maps/Campaign/alpha.SC2Map");
    manifest
        .apply(data, &fixture.installation, &plan_a)
        .expect("装 A");

    // 战役 B（**另一个槽位**）也铺一张 —— 撤装按槽位进行，不应影响 A 的文件
    let mut plan_b = Plan::new(Owner::Campaign {
        slot: "lotv".to_string(),
        variant: "v1".to_string(),
    });
    plan_b.push(&b, "Maps/Campaign/void/beta.SC2Map");
    let warnings = manifest
        .apply(data, &fixture.installation, &plan_b)
        .expect("装 B");
    assert!(
        warnings.is_empty(),
        "目标不冲突时不应给出警告：{warnings:?}"
    );

    let alpha = fixture.installation.campaign_maps_root.join("alpha.SC2Map");
    let beta = fixture
        .installation
        .campaign_maps_root
        .join("void")
        .join("beta.SC2Map");
    assert!(alpha.is_file(), "A 的地图应仍存在");
    assert!(beta.is_file(), "B 的地图也应安装 —— 两个槽位互不干扰");

    // 撤掉 A：只撤 A 的
    manifest
        .remove(
            data,
            &fixture.installation,
            &Owner::Campaign {
                slot: "wol".to_string(),
                variant: "v1".to_string(),
            },
        )
        .expect("撤 A");
    assert!(!alpha.exists(), "A 的地图应被撤下");
    assert!(beta.is_file(), "B 的文件不应被改动");
}

#[test]
fn conflicting_targets_warn_instead_of_silently_overwriting() {
    use crate::library::install::{Manifest, Owner, Plan};

    let fixture = fixture();
    let data = fixture.library.root();
    let work = fixture.work.path();

    let a = work.join("a.SC2Mod");
    let b = work.join("b.SC2Mod");
    std::fs::write(&a, b"first").expect("写");
    std::fs::write(&b, b"second").expect("写");

    let mut manifest = Manifest::load_migrating(data, &fixture.installation);

    // 战役要往 Mods/Shared.SC2Mod 放
    let mut plan_a = Plan::new(Owner::Campaign {
        slot: "wol".to_string(),
        variant: "v1".to_string(),
    });
    plan_a.push(&a, "Mods/Shared.SC2Mod");
    manifest
        .apply(data, &fixture.installation, &plan_a)
        .expect("装 A");

    // 独立模组也要往**同一个位置**放 —— 应当给出警告，而不是静默覆盖
    let mut plan_b = Plan::new(Owner::Mod {
        id: "m1".to_string(),
    });
    plan_b.push(&b, "Mods/Shared.SC2Mod");
    let warnings = manifest
        .apply(data, &fixture.installation, &plan_b)
        .expect("装 B");

    assert_eq!(warnings.len(), 1, "抢占同一位置应给出警告：{warnings:?}");
    assert!(warnings[0].contains("Mods/Shared.SC2Mod"));

    // 后装的赢，内容确实是它的
    let content = std::fs::read(fixture.installation.mods_root.join("Shared.SC2Mod")).expect("读");
    assert_eq!(content, b"second");

    // A 已不再拥有该位置（安装记录已转给 B）
    assert!(
        manifest
            .of(&Owner::Campaign {
                slot: "wol".to_string(),
                variant: "v1".to_string(),
            })
            .is_empty(),
        "位置被接管后，原 owner 不应再持有该记录"
    );
}

/// 位置冲突时只让出**那一条**，不撤掉对方的整套文件 ——
/// 全撤会导致索引仍标「启用中」而游戏目录已为空。
#[test]
fn a_conflict_takes_over_one_path_not_the_whole_owner() {
    use crate::library::install::{Manifest, Owner, Plan};

    let fixture = fixture();
    let data = fixture.library.root();
    let work = fixture.work.path();

    let only = work.join("wol-only.SC2Mod");
    let shared = work.join("shared.SC2Mod");
    let newcomer = work.join("new.SC2Mod");
    std::fs::write(&only, b"wol").expect("写");
    std::fs::write(&shared, b"shared").expect("写");
    std::fs::write(&newcomer, b"new").expect("写");

    let campaign = Owner::Campaign {
        slot: "wol".to_string(),
        variant: "v1".to_string(),
    };
    let mut manifest = Manifest::load_migrating(data, &fixture.installation);

    // 战役占两个位置
    let mut plan_a = Plan::new(campaign.clone());
    plan_a.push(&only, "Mods/WolOnly.SC2Mod");
    plan_a.push(&shared, "Mods/Shared.SC2Mod");
    manifest
        .apply(data, &fixture.installation, &plan_a)
        .expect("装 A");

    // 独立模组只抢其中一个
    let mut plan_b = Plan::new(Owner::Mod {
        id: "m1".to_string(),
    });
    plan_b.push(&newcomer, "Mods/Shared.SC2Mod");
    let warnings = manifest
        .apply(data, &fixture.installation, &plan_b)
        .expect("装 B");
    assert_eq!(warnings.len(), 1, "抢占同一位置应给出警告");

    let mods = fixture.installation.mods_root.clone();
    assert_eq!(
        std::fs::read(mods.join("Shared.SC2Mod")).expect("读"),
        b"new",
        "后安装者胜出"
    );
    assert!(
        mods.join("WolOnly.SC2Mod").is_file(),
        "冲突只让出一条，其余文件仍在"
    );
    assert_eq!(manifest.of(&campaign).len(), 1, "安装清单中只剩该条记录");
}

/// 造一个「带同一个模组」的战役包；槽位决定 metadata 里声明的资料片。
fn conflict_package(
    fixture: &Fixture,
    file: &str,
    slot: &str,
    title: &str,
    mod_dir: &str,
) -> PathBuf {
    let campaign = if slot == "hots" { "HOTS" } else { "WOL" };
    let owned = [
        (
            "Reborn/metadata.txt".to_string(),
            format!("title={title}\nauthor=Creator\ncampaign={campaign}\nversion=1.0\n"),
        ),
        ("Reborn/maps/a.SC2Map".to_string(), "stub".to_string()),
        (
            format!("Reborn/Mods/{mod_dir}/Base.SC2Data/x"),
            "stub".to_string(),
        ),
    ];
    let borrowed: Vec<(&str, &str)> = owned
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();
    build_zip(fixture.work.path(), file, &borrowed)
}

#[test]
fn activation_conflicts_report_targets_owned_by_another_active_campaign() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let wol = import(
        &fixture.library,
        &conflict_package(
            &fixture,
            "wol.zip",
            "wol",
            "自由之翼：重生",
            "Shared.SC2Mod",
        ),
        "wol",
        ImportMode::Rename,
    )
    .expect("import wol");
    let hots = import(
        &fixture.library,
        &conflict_package(
            &fixture,
            "hots.zip",
            "hots",
            "虫群之心：进化",
            "Shared.SC2Mod",
        ),
        "hots",
        ImportMode::Rename,
    )
    .expect("import hots");

    // 一个都还没启用：谁也没占位置
    assert!(
        conflicts(&fixture.library, &fixture.installation, "hots", &hots.id)
            .expect("check")
            .is_empty(),
        "没启用任何东西时不该报冲突"
    );

    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&wol.id),
    )
    .expect("activate wol");
    // 自由之翼那个版本此时已经把 Mods/Shared.SC2Mod 铺进游戏目录了
    assert!(
        fixture
            .installation
            .mods_root
            .join("Shared.SC2Mod")
            .exists(),
        "前提：启用 wol 之后那个模组确实在游戏目录里"
    );

    let found =
        conflicts(&fixture.library, &fixture.installation, "hots", &hots.id).expect("check");
    assert_eq!(found.len(), 1, "应当正好报一条冲突：{found:?}");
    assert_eq!(found[0].target, "Mods/Shared.SC2Mod");
    assert_eq!(found[0].slot, "wol");
    assert_eq!(found[0].slot_name, "自由之翼");
    assert_eq!(found[0].variant, wol.id);
    assert_eq!(found[0].variant_name, "自由之翼：重生");

    // **检查本身不写盘**：不应出现虫群之心的文件，启用状态也不应改变
    assert!(
        !fixture
            .installation
            .mods_root
            .join("Evolution.SC2Mod")
            .exists(),
        "仅做检查，不应写入游戏目录"
    );
    assert!(
        slot(&fixture, "hots").active.is_none(),
        "检查冲突不应改变启用状态"
    );

    // 真的启用虫群之心之后：那个位置归它自己了，再查就不算冲突
    activate(
        &fixture.library,
        &fixture.installation,
        "hots",
        Some(&hots.id),
    )
    .expect("activate hots");
    assert!(
        conflicts(&fixture.library, &fixture.installation, "hots", &hots.id)
            .expect("check")
            .is_empty(),
        "自己上次留下的不算冲突"
    );
}

#[test]
fn activation_conflicts_only_consider_what_is_actually_active() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    // 同一个槽位里两个版本：A 带 Shared 模组，B 带别的
    let a = import(
        &fixture.library,
        &conflict_package(&fixture, "a.zip", "wol", "重生 A", "Shared.SC2Mod"),
        "wol",
        ImportMode::Rename,
    )
    .expect("import a");
    let b = import(
        &fixture.library,
        &conflict_package(&fixture, "b.zip", "wol", "重生 B", "Other.SC2Mod"),
        "wol",
        ImportMode::Rename,
    )
    .expect("import b");
    let hots = import(
        &fixture.library,
        &conflict_package(&fixture, "hots.zip", "hots", "进化", "Shared.SC2Mod"),
        "hots",
        ImportMode::Rename,
    )
    .expect("import hots");

    // A 启用时确实会撞
    activate(&fixture.library, &fixture.installation, "wol", Some(&a.id)).expect("activate a");
    assert_eq!(
        conflicts(&fixture.library, &fixture.installation, "hots", &hots.id)
            .expect("check")
            .len(),
        1
    );

    // 换成 B：A 的东西已经撤下去了 —— 库里 A 还在，但它没启用，不该再报冲突
    activate(&fixture.library, &fixture.installation, "wol", Some(&b.id)).expect("activate b");
    assert!(
        conflicts(&fixture.library, &fixture.installation, "hots", &hots.id)
            .expect("check")
            .is_empty(),
        "没启用的版本不占任何位置，不该报冲突"
    );
}

#[test]
fn activation_conflicts_compare_paths_the_way_the_platform_does() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    // 同一个模组，只有大小写不同
    let wol = import(
        &fixture.library,
        &conflict_package(&fixture, "wol.zip", "wol", "重生", "Shared.SC2Mod"),
        "wol",
        ImportMode::Rename,
    )
    .expect("import wol");
    let hots = import(
        &fixture.library,
        &conflict_package(&fixture, "hots.zip", "hots", "进化", "shared.sc2mod"),
        "hots",
        ImportMode::Rename,
    )
    .expect("import hots");

    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&wol.id),
    )
    .expect("activate wol");
    let found =
        conflicts(&fixture.library, &fixture.installation, "hots", &hots.id).expect("check");
    if cfg!(windows) {
        assert_eq!(
            found.len(),
            1,
            "Windows 不区分大小写，这是同一个位置：{found:?}"
        );
        assert_eq!(found[0].target, "Mods/shared.sc2mod");
    } else {
        assert!(found.is_empty(), "区分大小写的平台上这是两个位置");
    }
}

#[test]
fn same_path_follows_platform_rules() {
    // 直接固定判据本身，避免大小写折叠规则被误改
    use crate::library::activation::same_path;
    assert_eq!(
        same_path("Mods/Foo.SC2Mod", "mods/foo.sc2mod"),
        cfg!(windows)
    );
    assert!(same_path("Mods/Foo.SC2Mod", "Mods/Foo.SC2Mod"));
    assert!(!same_path("Mods/Foo.SC2Mod", "Mods/Bar.SC2Mod"));
}
