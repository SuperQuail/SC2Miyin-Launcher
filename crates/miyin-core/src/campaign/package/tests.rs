//! inspect 这一层：造小 zip，看它报什么。
//!
//! 路径推导本身在 paths / payloads 的测试里；这里只测编排起来的结果。

use super::*;
use std::io::Write;
use std::path::PathBuf;

#[test]
fn independent_map_reads_preserve_declaration_order_and_scan_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let mut payloads = Vec::new();
    let mut expected = Vec::new();
    for i in 0..MAX_SCANNED_MAPS + 2 {
        let name = format!("{i}.SC2Map");
        let path = tmp.path().join(&name);
        std::fs::create_dir(&path).unwrap();
        let story = if i % 2 == 0 {
            "Void Story"
        } else {
            "Swarm Story"
        };
        std::fs::write(
            path.join("DocumentHeader"),
            format!("bnet:{story} (Campaign)/0.0/999,\0"),
        )
        .unwrap();
        if i < MAX_SCANNED_MAPS {
            expected.push(story.to_string());
        }
        payloads.push(Payload {
            target: PayloadTarget::GamePath {
                path: format!("Maps/{name}"),
            },
            source: name,
            expanded: true,
            is_mod: false,
        });
    }
    let mut archive = contents::Contents::open_dir(tmp.path()).unwrap();
    let (entries, _, _) = scan_entries(&archive);
    for parallel in [false, true] {
        archive.independent_maps = parallel;
        assert_eq!(
            collect_map_declarations(&archive, &entries, "", &payloads),
            expected
        );
    }
}

/// issue #36 的复现：声明侧不带 `.SC2Mod`、实际侧带，两边必须认定为同一个模组。
#[test]
fn declared_mod_without_suffix_matches_payload_with_suffix() {
    let payload = |source: &str| Payload {
        source: source.to_string(),
        target: PayloadTarget::GamePath {
            path: source.to_string(),
        },
        expanded: true,
        is_mod: true,
    };
    let payloads = vec![payload("Mods/zeratul-zealot-kit.SC2Mod/Base.SC2Data/x")];

    // 作者写的是去掉后缀的名字 —— 必须认
    assert!(declared_mod_present(&payloads, "zeratul-zealot-kit"));
    // 带前缀 / 带后缀也认
    assert!(declared_mod_present(&payloads, "Mods/zeratul-zealot-kit"));
    // 真的没有的仍然要报
    assert!(!declared_mod_present(&payloads, "another-mod"));
}

/// 用指定条目构造一个 zip。
fn build_zip(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).expect("create zip");
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for (entry_name, content) in files {
        writer.start_file(*entry_name, options).expect("start file");
        writer.write_all(content).expect("write");
    }
    writer.finish().expect("finish");
    path
}

#[test]
fn directly_selected_component_directories_keep_their_payload_root() {
    let temp = tempfile::tempdir().expect("创建临时目录");
    for (index, (name, is_mod)) in [("地图.sC2mAp", false), ("模组.sC2mOd", true)]
        .into_iter()
        .enumerate()
    {
        let source = temp.path().join(name);
        let component = "Base.SC2Data/GameData/data.xml";
        std::fs::create_dir_all(source.join("Base.SC2Data/GameData")).expect("创建组件目录");
        std::fs::write(source.join(component), b"component").expect("写入组件");

        let inspection = inspect(&source).expect("预检组件目录");
        assert!(inspection.installable, "{:?}", inspection.issues);
        assert!(inspection.content_root.is_empty());
        assert_eq!(inspection.payloads.len(), 1);
        assert_eq!(inspection.payloads[0].source, name);
        assert_eq!(inspection.payloads[0].is_mod, is_mod);
        assert!(inspection.payloads[0].expanded);

        let target = temp.path().join(format!("unpacked-{index}"));
        let stats = extract_to(&source, &inspection.content_root, &target).expect("复制组件目录");
        assert_eq!(stats.files, 1);
        assert_eq!(
            (stats.maps, stats.mods),
            (usize::from(!is_mod), usize::from(is_mod))
        );
        assert_eq!(
            std::fs::read(target.join(name).join(component)).expect("读取组件"),
            b"component"
        );
    }
}

#[test]
fn inspects_ccm_package_with_nested_metadata() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
            dir.path(),
            "reborn.zip",
            &[
                (
                    "Reborn/metadata.txt",
                    "title=Wings of Liberty: Reborn\ndesc=重制版\nauthor=SomeCreator\ncampaign=WOL\nversion=1.4.2\n"
                        .as_bytes(),
                ),
                ("Reborn/maps/01.SC2Map", b"stub"),
                ("Reborn/maps/02.SC2Map", b"stub"),
                ("Reborn/Mods/extra.SC2Mod", b"stub"),
            ],
        );

    let inspection = inspect(&archive).expect("预检应成功");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.format, CampaignFormat::Ccm);
    assert_eq!(inspection.name.as_deref(), Some("Wings of Liberty: Reborn"));
    assert_eq!(inspection.author.as_deref(), Some("SomeCreator"));
    assert_eq!(inspection.version.as_deref(), Some("1.4.2"));
    assert_eq!(inspection.campaign_type, CampaignType::Wol);
    // 最常见的 CCM 布局：元数据在子目录里，解压时必须剥离这一层
    assert_eq!(inspection.content_root, "Reborn");
    assert_eq!(inspection.map_count, 2);
    assert_eq!(inspection.mod_count, 1);
    assert_eq!(
        inspection.suggested_dir_name.as_deref(),
        Some("Wings of Liberty_ Reborn")
    );
}

/// 真实样本「叛逃皇卫完结版」：包名一层里直接摆着 `Maps/` 和 `Mods/`，
/// `metadata.txt` 却在 `Maps/Campaign/` 里面。内容根必须取包名那层 ——
/// 取 metadata 所在目录会把同包的 `Mods/` 切掉，导入后模组一个都不剩。
#[test]
fn nested_metadata_inside_a_game_mirror_keeps_sibling_mods() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "defectors.zip",
        &[
            (
                "叛逃皇卫/Maps/Campaign/metadata.txt",
                b"title=M3K\ncampaign=WoL\nversion=0.1\n".as_slice(),
            ),
            ("叛逃皇卫/Maps/Campaign/tarcade.SC2Map", b"stub"),
            ("叛逃皇卫/Mods/叛逃者.SC2Mod", b"stub"),
            ("叛逃皇卫/Mods/醒悟者.SC2Mod/DocumentHeader", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.content_root, "叛逃皇卫");
    assert_eq!(inspection.map_count, 1);
    assert_eq!(inspection.mod_count, 2);

    let targets: Vec<String> = inspection
        .payloads
        .iter()
        .map(Payload::target_path)
        .collect();
    assert!(targets.contains(&"Maps/Campaign/tarcade.SC2Map".to_string()));
    assert!(targets.contains(&"Mods/叛逃者.SC2Mod".to_string()));
    assert!(targets.contains(&"Mods/醒悟者.SC2Mod".to_string()));
}

/// 真实样本「机翻版（中文启动）」：包根是游戏目录镜像（`Maps/` + `Mods/`），
/// `metadata.txt` 在 `Maps/` 里，地图直接躺在 `Maps/` 根上。
///
/// 以前这些地图被当成镜像路径，激活后落在 `<游戏>/Maps/xxx.SC2Map` ——
/// 游戏根本不扫那里：导入显示成功，战役一动不动。
#[test]
fn flat_maps_inside_a_game_mirror_land_in_campaign_maps() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "coop.zip",
        &[
            (
                "Maps/metadata.txt",
                "title=Coop AI Overhaul\ncampaign=WoL\nversion=Wol Coop AI 1.3\n".as_bytes(),
            ),
            ("Maps/thanson01.SC2Map", b"stub"),
            ("Maps/tzeratul04.SC2Map", b"stub"),
            ("Mods/SCEvo_Core.SC2Mod", b"stub"),
            ("Mods/UED.SC2Mod/DocumentHeader", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.format, CampaignFormat::Ccm);
    assert_eq!(inspection.campaign_type, CampaignType::Wol);
    assert_eq!(inspection.suggested_slot.as_deref(), Some("wol"));
    assert_eq!(inspection.content_root, "", "镜像包的内容根是包根");
    assert_eq!(inspection.map_count, 2);
    assert_eq!(inspection.mod_count, 2);

    let placement = crate::library::compose::Placement::of("wol", "coop", None);
    let landings: Vec<String> = inspection
        .payloads
        .iter()
        .filter_map(|payload| {
            crate::library::compose::payload_target_path(&payload.target, &placement)
        })
        .collect();

    for path in [
        "Maps/Campaign/thanson01.SC2Map",
        "Maps/Campaign/tzeratul04.SC2Map",
        "Mods/SCEvo_Core.SC2Mod",
        "Mods/UED.SC2Mod",
    ] {
        assert!(
            landings.iter().any(|landing| landing == path),
            "缺 {path}，实际：{landings:?}"
        );
    }
    assert!(
        !landings
            .iter()
            .any(|landing| landing == "Maps/thanson01.SC2Map"),
        "不许再落到游戏不扫的 Maps 根：{landings:?}"
    );
}

/// 没有元数据、包名那层里才是 `Maps/` + `Mods/`（真实样本「疯批帝国军械库2.4」）。
///
/// 内容根要剥掉包名那层 —— 以前靠落点解析在整条路径里搜 `Maps`/`Mods` 段兜底，
/// 包名会跟着进库（载荷源路径全带前缀），现在布局这一步就剥干净。
#[test]
fn metadata_less_wrapped_mirror_strips_the_package_folder() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "arms.zip",
        &[
            ("疯批帝国军械库2.3/Maps/Campaign/tarcade.SC2Map", b"stub"),
            ("疯批帝国军械库2.3/Mods/Alenger/1钢铁.SC2Mod", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert_eq!(inspection.content_root, "疯批帝国军械库2.3");
    assert_eq!(inspection.map_count, 1);
    assert_eq!(inspection.mod_count, 1);

    let targets: Vec<String> = inspection
        .payloads
        .iter()
        .map(Payload::target_path)
        .collect();
    assert_eq!(
        targets,
        vec![
            "Maps/Campaign/tarcade.SC2Map".to_string(),
            "Mods/Alenger/1钢铁.SC2Mod".to_string(),
        ]
    );
}

/// 复刻战役 SCMR 形态：根上有 `Mods/`，兄弟目录是 `Maps/` 里的内容。
///
/// 启动器地图按 `Maps/` 相对路径联动关卡（`GameSetNextMap("Starcraft Mass Recall/…")`），
/// 所以目录结构必须原样保留到 `<游戏>/Maps/…`。
#[test]
fn mirror_root_sibling_directories_are_maps_relative() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "scmr.zip",
        &[
            ("Mods/SCMRmod.SC2Mod", b"stub"),
            (
                "Starcraft Mass Recall/1. Rebel Yell/Terran01.SC2Map",
                b"stub",
            ),
            (
                "Starcraft Mass Recall/SCMR Campaign Launcher.SC2Map",
                b"stub",
            ),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert_eq!(inspection.content_root, "");
    assert_eq!(inspection.map_count, 2);
    assert!(
        inspection
            .issues
            .iter()
            .all(|issue| issue.code != "UNSAFE_ENTRY")
    );

    let targets: Vec<String> = inspection
        .payloads
        .iter()
        .map(Payload::target_path)
        .collect();
    assert!(
        targets.contains(&"Maps/Starcraft Mass Recall/1. Rebel Yell/Terran01.SC2Map".to_string())
    );
    assert!(
        targets.contains(&"Maps/Starcraft Mass Recall/SCMR Campaign Launcher.SC2Map".to_string())
    );
}

/// 作者省了 `Maps/` 的官方分类目录：`Campaign/…`、`CustomCampaigns/…` 要补上。
#[test]
fn campaign_directories_without_the_maps_prefix_are_game_paths() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "short.zip",
        &[
            ("metadata.txt", "title=短写\ncampaign=LOTV\n".as_bytes()),
            ("Campaign/void/paiur01.SC2Map", b"stub"),
            ("CustomCampaigns/某战役/第1关.SC2Map", b"stub"),
            ("Mods/X.SC2Mod", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    let targets: Vec<String> = inspection
        .payloads
        .iter()
        .map(Payload::target_path)
        .collect();
    assert!(targets.contains(&"Maps/Campaign/void/paiur01.SC2Map".to_string()));
    assert!(targets.contains(&"Maps/CustomCampaigns/某战役/第1关.SC2Map".to_string()));
    assert!(targets.contains(&"Mods/X.SC2Mod".to_string()));
}

/// 两个分类目录里各有一张同名地图：拍平后会撞到同一个落点，必须提前说。
#[test]
fn duplicate_targets_are_reported() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "dup.zip",
        &[
            ("metadata.txt", "title=重名\ncampaign=WOL\n".as_bytes()),
            ("maps/a.SC2Map", b"stub"),
            ("files/a.SC2Map", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert_eq!(inspection.map_count, 2);
    assert!(
        inspection
            .issues
            .iter()
            .any(|issue| issue.code == "DUPLICATE_TARGET"),
        "{:?}",
        inspection.issues
    );
}

/// 模组自己带的 `metadata.txt` 不是包的元数据：拿它解析，标题与归属会全错。
#[test]
fn metadata_inside_a_mod_is_ignored() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "modmeta.zip",
        &[
            ("metadata.txt", "title=真包\ncampaign=WOL\n".as_bytes()),
            (
                "Mods/X.SC2Mod/metadata.txt",
                "title=假包\ncampaign=LOTV\n".as_bytes(),
            ),
            ("Mods/X.SC2Mod/Base.SC2Data/a.xml", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert_eq!(inspection.name.as_deref(), Some("真包"));
    assert_eq!(inspection.campaign_type, CampaignType::Wol);
    assert_eq!(inspection.mod_count, 1);
}

/// 镜像包里每个战役目录各带一份元数据：取最浅、同层按路径排序（结果可复现），
/// 并且报一声 —— 到底以哪份为准，得让人看得见。
#[test]
fn multiple_metadata_files_are_reported_and_deterministic() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "multi.zip",
        &[
            (
                "Maps/Campaign/swarm/metadata.txt",
                "title=虫心包\ncampaign=HOTS\n".as_bytes(),
            ),
            (
                "Maps/CustomCampaigns/某战役/metadata.txt",
                "title=自制包\ncampaign=custom\n".as_bytes(),
            ),
            ("Maps/Campaign/swarm/zlab.SC2Map", b"stub"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    // 两份深度相同，按路径排序 Campaign/… 在 CustomCampaigns/… 前面
    assert_eq!(inspection.name.as_deref(), Some("虫心包"));
    assert_eq!(inspection.campaign_type, CampaignType::Hots);
    assert!(
        inspection
            .issues
            .iter()
            .any(|issue| issue.code == "MULTIPLE_METADATA"),
        "{:?}",
        inspection.issues
    );
}

#[test]
fn refuses_archive_containing_traversal_entry() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "evil.zip",
        &[
            ("metadata.txt", b"title=Evil\ncampaign=WOL\n"),
            ("../../escaped.txt", b"gotcha"),
        ],
    );

    let inspection = inspect(&archive).expect("预检应成功");
    assert!(!inspection.installable, "含越界条目的包必须被拒绝");
    assert!(
        inspection
            .issues
            .iter()
            .any(|issue| issue.code == "UNSAFE_ENTRY")
    );
}

#[test]
fn flags_package_without_metadata() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(dir.path(), "Plain Pack.zip", &[("maps/a.SC2Map", b"stub")]);

    let inspection = inspect(&archive).expect("预检应成功");
    assert_eq!(inspection.format, CampaignFormat::Plain);
    assert!(inspection.installable, "无元数据包仍可安装");
    assert!(
        inspection
            .issues
            .iter()
            .any(|issue| issue.code == "NO_METADATA")
    );
    // 没有 title 时退回压缩包文件名
    assert_eq!(inspection.suggested_dir_name.as_deref(), Some("Plain Pack"));
}

#[test]
fn reports_non_archive_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("not-a-zip.zip");
    std::fs::write(&path, b"hello world").expect("write");

    let inspection = inspect(&path).expect("预检应成功");
    assert!(!inspection.installable);
    assert!(
        inspection
            .issues
            .iter()
            .any(|issue| issue.code == "NOT_AN_ARCHIVE")
    );
}
/// 用 AES 加密造一个 zip（`zip` crate 默认带 aes-crypto，才有得测）。
fn build_encrypted_zip(dir: &Path, name: &str, password: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).expect("create zip");
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .with_aes_encryption(zip::AesMode::Aes256, password);

    for (entry_name, content) in files {
        writer.start_file(*entry_name, options).expect("start file");
        writer.write_all(content).expect("write");
    }
    writer.finish().expect("finish");

    path
}

/// 加密包：**没密码不是错误**，是"请给密码"；密码错换一条提示；对了才正常预检。
#[test]
fn encrypted_zip_asks_for_password_then_inspects() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_encrypted_zip(
        dir.path(),
        "locked.zip",
        "miyin",
        &[
            (
                "pack/metadata.txt",
                b"title=Locked\ncampaign=WOL\nversion=1.0\n",
            ),
            ("pack/maps/a.SC2Map", b"stub"),
        ],
    );

    let locked = inspect(&archive).expect("预检本身不该失败");
    assert!(!locked.installable);
    assert!(locked.needs_password, "界面靠它弹密码框");
    assert!(
        locked
            .issues
            .iter()
            .any(|issue| issue.code == "PASSWORD_REQUIRED"),
        "问题：{:?}",
        locked.issues
    );

    let wrong = inspect_with_password(&archive, Some("wrong")).expect("预检本身不该失败");
    assert!(wrong.needs_password);
    assert!(
        wrong
            .issues
            .iter()
            .any(|issue| issue.code == "PASSWORD_WRONG"),
        "问题：{:?}",
        wrong.issues
    );

    let ok = inspect_with_password(&archive, Some("miyin")).expect("预检");
    assert!(ok.installable, "问题：{:?}", ok.issues);
    assert!(!ok.needs_password);
    assert_eq!(ok.name.as_deref(), Some("Locked"));
    assert_eq!(ok.content_root, "pack");
    assert_eq!(ok.map_count, 1);
}

/// 「从文件夹导入」：目录直接就着盘读，不用先解到临时目录。
#[test]
fn inspects_a_directory_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("Folder Pack");
    std::fs::create_dir_all(root.join("maps")).expect("mkdir");
    std::fs::write(
        root.join("metadata.txt"),
        "title=Folder Pack\ncampaign=WOL\n",
    )
    .expect("write");
    std::fs::write(root.join("maps/a.SC2Map"), b"stub").expect("write");

    let inspection = inspect(&root).expect("预检");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.format, CampaignFormat::Ccm);
    assert_eq!(inspection.name.as_deref(), Some("Folder Pack"));
    assert_eq!(inspection.content_root, "");
    assert_eq!(inspection.map_count, 1);
    // 目录名里带空格也要能当安装目录名（file_stem 会把 "v1.2" 截坏）
    assert_eq!(
        inspection.suggested_dir_name.as_deref(),
        Some("Folder Pack")
    );
}

/// 唯一子文件夹兜底：用户选的那层是**包外面一层**，真正的内容根在唯一的子目录里。
///
/// 这里用子目录里的 `metadata.json` 证明兜底真的生效了 —— 按原有规则，
/// 不在包根的 metadata.json 一律忽略（只报 `NESTED_METADATA_JSON`）。
#[test]
fn falls_back_to_the_only_subfolder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outer = dir.path().join("downloads");
    let pack = outer.join("Void Story");
    std::fs::create_dir_all(&pack).expect("mkdir");
    std::fs::write(
        pack.join("metadata.json"),
        br#"{"name":"Void Story","version":"2.0","campaign":"void"}"#,
    )
    .expect("write");
    std::fs::write(pack.join("a.SC2Map"), b"stub").expect("write");

    let inspection = inspect(&outer).expect("预检");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.format, CampaignFormat::Standard);
    assert_eq!(inspection.name.as_deref(), Some("Void Story"));
    assert_eq!(inspection.suggested_slot.as_deref(), Some("lotv"));
    // 内容根必须补上那一层，之后 extract_to(outer, 这个值) 才自洽
    assert_eq!(inspection.content_root, "Void Story");
    // 路径仍是用户选的目录（导入时按它去读）
    assert_eq!(inspection.path, outer);
}

/// 兜底只管**一层**、且要求顶层真的只有一个子目录。
#[test]
fn does_not_fall_back_when_there_are_several_subfolders() {
    let dir = tempfile::tempdir().expect("tempdir");
    let outer = dir.path().join("downloads");
    std::fs::create_dir_all(outer.join("A")).expect("mkdir");
    std::fs::create_dir_all(outer.join("B")).expect("mkdir");
    std::fs::write(outer.join("A/metadata.json"), br#"{"name":"A"}"#).expect("write");
    std::fs::write(outer.join("B/metadata.json"), br#"{"name":"B"}"#).expect("write");

    let inspection = inspect(&outer).expect("预检");
    assert_eq!(inspection.format, CampaignFormat::Plain, "不该挑一个子目录");
}

fn companion_manifest(content_root: &str, runtime_required: bool) -> String {
    serde_json::json!({
        "content": {"root": content_root},
        "launcher": {"dir": "launcher", "ui": "launcher/ui"},
        "panel": {
            "command": ["runtime/python/python.exe", "launcher/server.py", "--port", "{port}"],
            "cwd": ".",
            "url": "http://127.0.0.1:{port}/",
            "health": {"path": "/health", "expect": {"ok": true}},
            "ready_timeout_ms": 45000
        },
        "runtime": {"kind": "portable-python", "root": "runtime", "required": runtime_required},
        "requirements": {"os": ["windows"], "arch": ["x64"]}
    })
    .to_string()
}

fn companion_package(dir: &Path, content_root: &str, runtime_required: bool) -> PathBuf {
    let manifest = companion_manifest(content_root, runtime_required);
    build_zip(dir, "companion.zip", &[
        ("metadata.json", r#"{"name":"Panel Campaign","campaign":"custom","miyin":{"format":3,"companion":{"version":1,"manifest":"package.json"}}}"#.as_bytes()),
        ("package.json", manifest.as_bytes()),
        ("launcher/ui/index.html", b"panel"),
        ("launcher/server.py", b"server"),
        ("runtime/python/python.exe", b"runtime"),
        ("content/Maps/CustomCampaigns/Panel/a.SC2Map", b"map"),
        ("content/Mods/Panel.SC2Mod", b"mod"),
    ])
}

#[test]
fn companion_content_root_drives_layout_and_payload_paths() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = companion_package(dir.path(), "content", true);
    let inspection = inspect(&archive).expect("预检");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.content_root, "content");
    assert_eq!(inspection.version_root, "");
    assert_eq!(inspection.map_count, 1);
    assert_eq!(inspection.mod_count, 1);
    if cfg!(windows) {
        assert!(
            inspection.companion_issue.is_none(),
            "{:?}",
            inspection.companion_issue
        );
    } else if cfg!(target_os = "macos") {
        // macOS 不带 portable-python 运行时：`reject_runtime_on_macos` 把它判成「面板不可用」，
        // 但内容仍可安装（installable 已在上面断言）。
        let issue = inspection
            .companion_issue
            .expect("macOS 上应有面板不可用说明");
        assert!(
            issue.message.contains("面板运行时不支持 macOS"),
            "{issue:?}"
        );
    } else {
        // 其它平台：requirements.os 只有 windows，`validate_requirements` 判成「面板只支持 …」。
        let issue = inspection
            .companion_issue
            .expect("非 Windows/macOS 上应有面板不可用说明");
        assert!(issue.message.contains("面板只支持"), "{issue:?}");
    }
    assert!(
        inspection
            .payloads
            .iter()
            .any(|payload| payload.source == "Maps/CustomCampaigns/Panel/a.SC2Map")
    );
    assert!(
        inspection
            .payloads
            .iter()
            .any(|payload| payload.source == "Mods/Panel.SC2Mod")
    );
}

#[test]
fn companion_panel_failure_does_not_block_content_installation() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let manifest = companion_manifest("content", true);
    let files = [
        ("metadata.json", r#"{"name":"Panel Campaign","campaign":"custom","miyin":{"format":3,"companion":{"version":1}}}"#.as_bytes()),
        ("package.json", manifest.as_bytes()),
        ("content/Maps/CustomCampaigns/Panel/a.SC2Map", b"map" as &[u8]),
    ];
    let archive = build_zip(dir.path(), "companion.zip", &files);
    let inspection = inspect(&archive).expect("预检");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.content_root, "content");
    assert!(inspection.companion_issue.is_some());
    assert!(
        inspection
            .companion
            .as_ref()
            .and_then(|item| item.error.as_deref())
            .is_some()
    );
}

#[test]
fn future_companion_version_falls_back_to_normal_package_layout() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(dir.path(), "future.zip", &[
        ("metadata.json", r#"{"name":"Future","campaign":"custom","miyin":{"format":3,"companion":{"version":2}}}"#.as_bytes()),
        ("Maps/CustomCampaigns/Future/a.SC2Map", b"map" as &[u8]),
    ]);
    let inspection = inspect(&archive).expect("预检");
    assert!(inspection.installable, "问题：{:?}", inspection.issues);
    assert_eq!(inspection.content_root, "");
    assert_eq!(inspection.version_root, "");
    assert!(inspection.companion_issue.is_some());
    assert!(
        inspection
            .companion
            .as_ref()
            .is_some_and(|item| item.error.is_some())
    );
}

#[test]
fn companion_invalid_content_root_blocks_installation() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let archive = build_zip(
        dir.path(),
        "bad-root.zip",
        &[
            (
                "metadata.json",
                r#"{"name":"Bad","campaign":"custom","miyin":{"companion":{"version":1}}}"#
                    .as_bytes(),
            ),
            (
                "package.json",
                companion_manifest("../outside", false).as_bytes(),
            ),
            ("content/Maps/CustomCampaigns/Bad/a.SC2Map", b"map" as &[u8]),
        ],
    );
    let inspection = inspect(&archive).expect("预检");
    assert!(!inspection.installable);
    assert!(
        inspection
            .issues
            .iter()
            .any(|issue| issue.code == "COMPANION_CONTENT_ROOT")
    );
}
