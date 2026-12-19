//! 导入、槽位落点与封面。

use super::fixture::*;
use crate::library::{
    ImportMode, activate, import, import_named_with_password, import_with_password,
};

#[test]
fn import_reports_progress_and_finishes_at_100() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    use std::cell::RefCell;
    use std::rc::Rc;

    let fixture = fixture();
    let updates = Rc::new(RefCell::new(Vec::new()));
    let sink = updates.clone();
    let path = package(
        &fixture,
        "progress.zip",
        "进度包",
        &["01.SC2Map", "02.SC2Map"],
    );

    crate::progress::with_reporter(
        move |snapshot| sink.borrow_mut().push(snapshot),
        || import(&fixture.library, &path, "wol", ImportMode::Rename),
    )
    .expect("import");

    let updates: Vec<_> = updates.borrow().clone();
    assert!(!updates.is_empty(), "解压过程要报进度");
    assert_eq!(
        updates.last().and_then(|snapshot| snapshot.percent),
        Some(100),
        "解压结束要报到 100%"
    );
}

/// 解压报 100% 之后还要把上万个小文件搬进库目录 —— 那一段必须有自己的阶段，
/// 100% 只能出现在真正结束的那一刻（用户反馈：进度条到 100% 后还要等很久）。
#[test]
fn import_does_not_stop_at_100_after_extract() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::progress::Stage;

    let fixture = fixture();
    let updates = Rc::new(RefCell::new(Vec::new()));
    let sink = updates.clone();
    let path = package(
        &fixture,
        "phases.zip",
        "阶段包",
        &["01.SC2Map", "02.SC2Map"],
    );

    crate::progress::with_reporter(
        move |snapshot| sink.borrow_mut().push(snapshot),
        || import(&fixture.library, &path, "wol", ImportMode::Rename),
    )
    .expect("import");

    let updates = updates.borrow().clone();
    let extracted = updates
        .iter()
        .position(|snapshot| snapshot.stage == Stage::Extract && snapshot.percent == Some(100))
        .expect("解压结束要报到 100%");

    // 解压之后是安装阶段：这一段在旧实现里是静默的，于是界面停在 100%。
    let installed: Vec<_> = updates[extracted + 1..]
        .iter()
        .filter(|snapshot| snapshot.stage == Stage::Install)
        .collect();
    assert!(!installed.is_empty(), "解压之后必须进入安装阶段");
    let total = installed[0].total_files;
    assert!(total >= 2, "安装阶段要知道文件总数，实际 {total}");
    assert!(
        installed
            .iter()
            .all(|snapshot| snapshot.files <= snapshot.total_files)
    );
    assert!(
        installed
            .windows(2)
            .all(|pair| pair[0].files < pair[1].files),
        "已搬走的文件数只增不减"
    );

    // 只有最后一条才是 finish —— 100% 属于结束，不属于解压结束。
    let last = updates.last().expect("进度");
    assert_eq!(last.stage, Stage::Finish);
    assert_eq!(last.percent, Some(100));
    assert!(
        updates[..updates.len() - 1]
            .iter()
            .all(|snapshot| snapshot.stage != Stage::Finish),
        "finish 只发一次，且在最后"
    );
}

#[test]
fn slots_follow_official_release_order() {
    let fixture = fixture();
    let slugs: Vec<String> = fixture
        .library
        .slots(Some(&fixture.installation))
        .into_iter()
        .map(|slot| slot.slug)
        .collect();

    // 主菜单 = 四大原版战役 + 自制战役（进化归虫群之心、序章归虚空之遗）
    assert_eq!(slugs, vec!["wol", "hots", "lotv", "nova", "custom"]);

    // 用户提的问题：虚空之遗必须排在诺娃前面
    let lotv = slugs.iter().position(|slug| slug == "lotv").expect("lotv");
    let nova = slugs.iter().position(|slug| slug == "nova").expect("nova");
    assert!(lotv < nova);
}

#[test]
fn imports_multiple_versions_of_the_same_campaign() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();

    let first = import(
        &fixture.library,
        &package(&fixture, "a.zip", "自由之翼：重生", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import first");
    let second = import(
        &fixture.library,
        &package(
            &fixture,
            "b.zip",
            "自由之翼：重生",
            &["01.SC2Map", "02.SC2Map"],
        ),
        "wol",
        ImportMode::Rename,
    )
    .expect("import second");

    assert_eq!(first.name, "自由之翼：重生");
    assert_ne!(first.id, second.id, "同名的两个版本必须能并存");
    assert_eq!(second.map_count, 2);

    let wol = slot(&fixture, "wol");
    assert_eq!(wol.variants.len(), 2);
    assert_eq!(wol.active, None, "默认应当是原版战役");
}

#[test]
fn import_can_take_a_user_edited_name() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();

    // 用户在导入页改的名字优先于包内标题
    let path = package(&fixture, "named.zip", "包内标题", &["01.SC2Map"]);
    let named = import_named_with_password(
        &fixture.library,
        &path,
        "wol",
        ImportMode::Rename,
        None,
        Some("  用户改的名字  "),
    )
    .expect("import");
    assert_eq!(named.name, "用户改的名字");

    // 空 / 只有空白时退回自动命名，不允许出现空名字
    let path = package(&fixture, "auto.zip", "包内标题", &["01.SC2Map"]);
    let auto = import_named_with_password(
        &fixture.library,
        &path,
        "wol",
        ImportMode::Rename,
        None,
        Some("   "),
    )
    .expect("import");
    assert_eq!(auto.name, "包内标题");
}

#[test]
fn companion_import_preserves_panel_assets_and_normalizes_content_root() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let manifest = serde_json::json!({
        "content": {"root": "content"},
        "launcher": {"dir": "launcher", "ui": "launcher/ui"},
        "panel": {
            "command": ["runtime/python/python.exe", "launcher/server.py", "--port", "{port}"],
            "url": "http://127.0.0.1:{port}/",
            "health": {"path": "/health", "expect": {"ok": true}}
        },
        "runtime": {"kind": "portable-python", "root": "runtime", "required": true},
        "requirements": {"os": ["windows"], "arch": ["x64"]}
    })
    .to_string();
    let metadata = r#"{"name":"Panel Campaign","campaign":"custom","miyin":{"format":3,"companion":{"version":1}}}"#;
    let path = build_zip(
        fixture.work.path(),
        "panel.zip",
        &[
            ("metadata.json", metadata),
            ("package.json", manifest.as_str()),
            ("launcher/ui/index.html", "panel"),
            ("launcher/server.py", "server"),
            ("runtime/python/python.exe", "runtime"),
            ("content/Maps/CustomCampaigns/Panel/a.SC2Map", "map"),
        ],
    );
    let variant = import(&fixture.library, &path, "custom", ImportMode::Rename).expect("import");
    let root = fixture.library.slot_dir("custom").join(&variant.id);
    assert!(root.join("launcher/ui/index.html").is_file());
    assert!(root.join("runtime/python/python.exe").is_file());
    assert!(root.join("Maps/CustomCampaigns/Panel/a.SC2Map").is_file());
    assert!(!root.join("content").exists());
    let installed: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("package.json")).expect("manifest"),
    )
    .expect("json");
    assert_eq!(installed["content"]["root"], ".");
    assert!(variant.companion.is_some());
}

/// 旧索引里没有 `companion` 字段（老版本导入、或导入时预检没拿到指针）时，
/// 读库要按版本目录的 `metadata.json` 补回来 —— 否则卡片上永远不出现「进入自定义启动器」。
#[test]
fn old_index_without_companion_is_backfilled_from_the_version_directory() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let manifest = serde_json::json!({
        "content": {"root": "content"},
        "launcher": {"dir": "launcher", "ui": "launcher/ui"},
        "panel": {
            "command": ["runtime/python/python.exe", "launcher/server.py", "--port", "{port}"],
            "url": "http://127.0.0.1:{port}/",
            "health": {"path": "/health", "expect": {"ok": true}}
        },
        "runtime": {"kind": "portable-python", "root": "runtime", "required": true},
        "requirements": {"os": ["windows"], "arch": ["x64"]}
    })
    .to_string();
    let metadata = r#"{"name":"Panel Campaign","campaign":"custom","miyin":{"format":3,"companion":{"version":1}}}"#;
    let path = build_zip(
        fixture.work.path(),
        "panel.zip",
        &[
            ("metadata.json", metadata),
            ("package.json", manifest.as_str()),
            ("launcher/ui/index.html", "panel"),
            ("launcher/server.py", "server"),
            ("runtime/python/python.exe", "runtime"),
            ("content/Maps/CustomCampaigns/Panel/a.SC2Map", "map"),
        ],
    );
    let imported = import(&fixture.library, &path, "custom", ImportMode::Rename).expect("import");
    assert!(imported.companion.is_some());

    // 退回旧索引的样子：这一条里没有 companion 字段
    let index_path = fixture.library.index_path();
    let mut index: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&index_path).expect("index")).expect("json");
    index["slots"]["custom"]["variants"][0]
        .as_object_mut()
        .expect("variant object")
        .remove("companion");
    std::fs::write(
        &index_path,
        serde_json::to_string_pretty(&index).expect("serialize"),
    )
    .expect("write index");

    let loaded = slot(&fixture, "custom")
        .variants
        .into_iter()
        .find(|variant| variant.id == imported.id)
        .expect("variant");
    assert_eq!(
        loaded.companion.as_ref().map(|item| item.version),
        Some(1),
        "旧索引应当从版本目录的 metadata.json 补回面板指针"
    );

    // 记录还在、目录没了：保持 None，不报错
    std::fs::remove_dir_all(fixture.library.slot_dir("custom").join(&imported.id)).expect("remove");
    assert!(
        slot(&fixture, "custom")
            .variants
            .iter()
            .all(|variant| variant.companion.is_none())
    );
}

#[test]
fn a_package_without_metadata_gets_all_its_mods_as_dependencies() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "plain-mods.zip",
        &[
            ("Maps/CustomCampaigns/Plain/mission01.SC2Map", "stub"),
            ("Mods/Alenger/1钢铁.SC2Mod", "stub"),
            ("Mods/Alenger/2贝希摩斯虫群.SC2Mod", "stub"),
            ("Mods/ExtraMod/x.SC2Mod", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "custom", ImportMode::Rename).expect("import");

    // **没有元数据**：这份记录是我们自己生成的，包里带的模组全算依赖；
    // 同一个模组目录下的多个文件归成一个键。
    let mut declared = variant.declared_mods.clone();
    declared.sort();
    assert_eq!(
        declared,
        vec!["Alenger".to_string(), "ExtraMod".to_string()]
    );
}

#[test]
fn metadata_without_mods_defaults_to_all_bundled_mods() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "meta-no-mods.zip",
        &[
            (
                "Reborn/metadata.txt",
                "title=有元数据但没写模组\ncampaign=WOL\nversion=1.0\n",
            ),
            ("Reborn/maps/01.SC2Map", "stub"),
            ("Reborn/Mods/Alenger/1钢铁.SC2Mod", "stub"),
            ("Reborn/Mods/Alenger/2贝希摩斯虫群.SC2Mod", "stub"),
            ("Reborn/Mods/ExtraMod/x.SC2Mod", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "wol", ImportMode::Rename).expect("import");

    // 有元数据但没写 mods=：和没元数据一样，默认全算依赖
    let mut declared = variant.declared_mods.clone();
    declared.sort();
    assert_eq!(
        declared,
        vec!["Alenger".to_string(), "ExtraMod".to_string()]
    );
}

#[test]
fn metadata_keeps_the_author_declared_dependencies() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "meta-mods.zip",
        &[
            (
                "Reborn/metadata.txt",
                "title=带元数据的战役\ncampaign=WOL\nversion=1.0\nmods=Alenger\n",
            ),
            ("Reborn/maps/01.SC2Map", "stub"),
            ("Reborn/Mods/Alenger/1钢铁.SC2Mod", "stub"),
            ("Reborn/Mods/ExtraMod/x.SC2Mod", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "wol", ImportMode::Rename).expect("import");

    // 作者写了元数据：只认声明的 Alenger，不替他加 ExtraMod
    assert_eq!(variant.declared_mods, vec!["Alenger".to_string()]);
}

#[test]
fn rejects_unknown_or_malicious_slots() {
    let fixture = fixture();
    let path = package(&fixture, "a.zip", "重生", &["01.SC2Map"]);

    for bad in ["nope", "../evil", "", "wol/../.."] {
        assert!(
            import(&fixture.library, &path, bad, ImportMode::Rename).is_err(),
            "槽位 {bad} 必须被拒绝"
        );
    }
}

#[test]
fn slot_for_routes_evolution_packages_to_hots() {
    use crate::campaign::metadata::CampaignType;
    use crate::library::slot_for;

    assert_eq!(slot_for(&CampaignType::Wol), Some("wol"));
    assert_eq!(slot_for(&CampaignType::Hots), Some("hots"));
    // 进化包自动归到「虫群之心」——这就是「自动判断是哪个战役」的依据
    assert_eq!(slot_for(&CampaignType::HotsEvolution), Some("hots"));
    assert_eq!(slot_for(&CampaignType::Lotv), Some("lotv"));
    assert_eq!(slot_for(&CampaignType::LotvPrologue), Some("lotv"));
    assert_eq!(slot_for(&CampaignType::Nova), Some("nova"));
    // 认不出来时必须返回 None，让界面去问用户
    assert_eq!(slot_for(&CampaignType::Other("???".into())), None);
}

#[test]
fn package_cover_is_picked_up() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "with-cover.zip",
        &[
            ("m/metadata.txt", "title=带封面的战役\ncampaign=WOL\n"),
            ("m/cover.png", "PNGDATA"),
            ("m/01.SC2Map", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "wol", ImportMode::Rename).expect("import");
    assert_eq!(
        variant.cover.as_deref(),
        Some("cover.png"),
        "包内自带 cover.png 时应当被识别为封面"
    );

    let stored = fixture
        .library
        .slot_dir("wol")
        .join(&variant.id)
        .join("cover.png");
    assert!(stored.is_file());
}

#[test]
fn package_without_cover_leaves_it_empty() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let variant = import(
        &fixture.library,
        &package(&fixture, "a.zip", "无封面", &["01.SC2Map"]),
        "wol",
        ImportMode::Rename,
    )
    .expect("import");

    assert_eq!(variant.cover, None, "没有封面时留空，由界面退回官方美术");
}

#[test]
fn evolution_package_targets_evolution_directory() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "evo.zip",
        &[
            ("m/metadata.txt", "title=进化重制\ncampaign=HOTSEVO\n"),
            ("m/01.SC2Map", "stub"),
        ],
    );

    // 进化包导入到「虫群之心」槽位……
    let variant = import(&fixture.library, &path, "hots", ImportMode::Rename).expect("import");
    assert_eq!(
        variant.target_sub.as_deref(),
        Some("swarm/evolution"),
        "启用时应当落到 Maps/Campaign/swarm/evolution"
    );

    // ……但启用后地图落在进化目录
    activate(
        &fixture.library,
        &fixture.installation,
        "hots",
        Some(&variant.id),
    )
    .expect("activate");
    assert!(
        fixture
            .installation
            .campaign_maps_root
            .join("swarm")
            .join("evolution")
            .join("01.SC2Map")
            .is_file()
    );
}

#[test]
fn hots_maps_land_in_swarm_subdirectory() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "hots.zip",
        &[
            ("m/metadata.txt", "title=虫群重制\ncampaign=HOTS\n"),
            ("m/01.SC2Map", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "hots", ImportMode::Rename).expect("import");
    activate(
        &fixture.library,
        &fixture.installation,
        "hots",
        Some(&variant.id),
    )
    .expect("activate");

    assert!(
        fixture
            .installation
            .campaign_maps_root
            .join("swarm")
            .join("01.SC2Map")
            .is_file(),
        "虫群之心的地图应当落到 Maps/Campaign/swarm"
    );
}

/// 带进化任务的虫群之心改版（真实样本：AI盟友虫群之心）：
/// 包内顶层 `evolution/…` 必须落到 `Maps/Campaign/swarm/evolution/`，
/// 不能和普通关卡一起拍进 swarm 根。
#[test]
fn hots_evolution_subfolder_keeps_its_directory() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "ai-hots.zip",
        &[
            (
                "metadata.txt",
                "title=AI盟友虫群之心\nauthor=Ylvae\ncampaign=HOTS\nversion=4\n",
            ),
            ("zchar01.SC2Map/Base.SC2Data/x", "stub"),
            ("evolution/zevolutionzergling.SC2Map/Base.SC2Data/x", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "hots", ImportMode::Rename).expect("import");
    activate(
        &fixture.library,
        &fixture.installation,
        "hots",
        Some(&variant.id),
    )
    .expect("activate");

    let swarm = fixture.installation.campaign_maps_root.join("swarm");
    assert!(
        swarm
            .join("zchar01.SC2Map")
            .join("Base.SC2Data")
            .join("x")
            .is_file(),
        "普通关卡应当落到 Maps/Campaign/swarm/"
    );
    assert!(
        swarm
            .join("evolution")
            .join("zevolutionzergling.SC2Map")
            .join("Base.SC2Data")
            .join("x")
            .is_file(),
        "进化任务必须落到 Maps/Campaign/swarm/evolution/，而不是 swarm 根"
    );
}

/// 真实样本「叛逃皇卫完结版」：游戏目录镜像外面多套了一层包名目录，
/// metadata.txt 却埋在 `Maps/Campaign/` 里。导入后同包的 `Mods/` 必须跟着进库 ——
/// 只装地图的话，地图里写死的模组依赖一个都找不到，游戏里根本进不去关卡。
#[test]
fn mirror_package_wrapped_in_a_named_folder_installs_its_mods() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = build_zip(
        fixture.work.path(),
        "defectors.zip",
        &[
            (
                "叛逃皇卫/Maps/Campaign/metadata.txt",
                "title=M3K\ncampaign=WoL\nversion=0.1\n",
            ),
            ("叛逃皇卫/Maps/Campaign/tarcade.SC2Map", "stub"),
            ("叛逃皇卫/Mods/CNightmareMod.SC2Mod", "stub"),
            ("叛逃皇卫/Mods/醒悟者.SC2Mod/DocumentHeader", "stub"),
        ],
    );

    let variant = import(&fixture.library, &path, "wol", ImportMode::Rename).expect("import");
    assert_eq!(variant.map_count, 1);
    assert_eq!(variant.mod_count, 2, "同包的模组不能被内容根切掉");

    activate(
        &fixture.library,
        &fixture.installation,
        "wol",
        Some(&variant.id),
    )
    .expect("activate");

    assert!(
        fixture
            .installation
            .campaign_maps_root
            .join("tarcade.SC2Map")
            .is_file(),
        "地图应当铺到 Maps/Campaign/"
    );
    assert!(
        fixture
            .installation
            .mods_root
            .join("CNightmareMod.SC2Mod")
            .is_file(),
        "地图依赖的模组必须铺进 Mods/"
    );
    assert!(
        fixture
            .installation
            .mods_root
            .join("醒悟者.SC2Mod")
            .join("DocumentHeader")
            .is_file(),
        "解开的模组目录也要原样铺进 Mods/"
    );
}

/// 「从文件夹导入」：用户选的是**包外面那一层**，唯一的子目录才是包。
///
/// 铺出来必须是 `maps/a.SC2Map`，不能带着 `MyCampaign/` 那层壳（游戏扫不到）。
#[test]
fn imports_a_folder_source() {
    let fixture = fixture();

    let root = fixture.work.path().join("root");
    let pack = root.join("MyCampaign");
    std::fs::create_dir_all(pack.join("maps")).expect("mkdir");
    std::fs::write(
        pack.join("metadata.txt"),
        "title=文件夹战役\nauthor=Creator\n",
    )
    .expect("write");
    std::fs::write(pack.join("maps/a.SC2Map"), b"stub").expect("write");

    let variant =
        import(&fixture.library, &root, "custom", ImportMode::Rename).expect("从文件夹导入");

    assert_eq!(variant.name, "文件夹战役");
    let dir = fixture.library.slot_dir("custom").join(&variant.id);
    assert!(dir.join("maps/a.SC2Map").is_file(), "地图要落在版本目录里");
    assert!(!dir.join("MyCampaign").exists(), "包外面那层不能跟着铺进去");
}

/// 加密包：没密码时报错且**不留下半个版本**；密码对了才进库。
#[test]
fn imports_an_encrypted_package_with_password() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let fixture = fixture();
    let path = encrypted_package(&fixture, "locked.zip", "miyin", "加密包");

    assert!(
        import(&fixture.library, &path, "wol", ImportMode::Rename).is_err(),
        "没密码必须拒绝"
    );
    assert!(
        slot(&fixture, "wol").variants.is_empty(),
        "失败不能留下记录"
    );

    let variant = import_with_password(
        &fixture.library,
        &path,
        "wol",
        ImportMode::Rename,
        Some("miyin"),
    )
    .expect("带密码导入");

    assert_eq!(variant.name, "加密包");
    assert_eq!(variant.map_count, 1);
    let dir = fixture.library.slot_dir("wol").join(&variant.id);
    assert!(dir.join("maps/01.SC2Map").is_file(), "内容要真的解出来");
}
