//! 内联测试：战役没启用时，它带来的模组不该铺进游戏目录。

use super::*;
use crate::sc2::{DiscoverySource, Installation};

#[test]
fn expanded_mod_keeps_its_name_when_imported_and_mounted() {
    if !crate::archive::test_sevenzip_available() {
        // 本机没有可用的 7-Zip（如未带 aarch64 资产的 macOS 开发机）：归档类测试跳过
        return;
    }
    use std::io::Write;

    let tmp = tempfile::tempdir().expect("创建临时目录");
    let game = tmp.path().join("game");
    std::fs::create_dir(&game).expect("创建游戏目录");
    crate::sc2::test_support::write_install_markers(&game);
    let installation = Installation::from_root(&game, DiscoverySource::Manual).expect("安装");

    let name = "组件模组.sC2mOd";
    let folder = tmp.path().join(name);
    let component = "Base.SC2Data/data.xml";
    std::fs::create_dir_all(folder.join("Base.SC2Data")).expect("创建组件目录");
    std::fs::write(folder.join(component), b"component").expect("写入组件文件");

    let archive = tmp.path().join("download.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).expect("创建压缩包"));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("wrapper/readme.txt", options)
        .expect("添加说明");
    zip.write_all(b"readme").expect("写入说明");
    zip.start_file(format!("wrapper/{name}/{component}"), options)
        .expect("添加组件");
    zip.write_all(b"component").expect("写入压缩包组件");
    zip.finish().expect("关闭压缩包");

    for (index, source) in [folder, archive].iter().enumerate() {
        let data = tmp.path().join(format!("data-{index}"));
        let record = import(&data, source, None, None, ModImportMode::default())
            .expect("导入模组")
            .record;
        assert_eq!(record.folder, name);
        assert_eq!(record.name, "组件模组");
        assert!(matches!(record.kind, ModKind::Folder));
        assert_eq!(record.parts, 1);
        assert_eq!(record.size_bytes, 9);
        set_enabled(&data, &record.id, true).expect("启用模组");
        assert_eq!(sync(&data, &installation).expect("挂载模组").placed, [name]);
        assert_eq!(
            std::fs::read(installation.mods_root.join(name).join(component)).expect("读取组件"),
            b"component"
        );
        set_enabled(&data, &record.id, false).expect("停用模组");
        sync(&data, &installation).expect("卸载模组");
    }
}

#[test]
fn counts_packed_and_expanded_mod_parts() {
    let root = tempfile::tempdir().expect("创建临时目录");
    let components = root.path().join("展开.sC2mOd");
    std::fs::create_dir(&components).expect("创建模组目录");
    std::fs::write(components.join("DocumentHeader"), b"header").expect("写入文档头");
    std::fs::write(components.join("internal.SC2Mod"), b"data").expect("写入组件");
    std::fs::write(root.path().join("packed.SC2Mod"), b"archive").expect("写入单文件模组");

    assert_eq!(super::index::scan_dir(root.path()), (2, 17));
}

fn mod_record(id: &str, folder: &str, source: ModSource) -> StandaloneMod {
    StandaloneMod {
        id: id.to_string(),
        name: folder.to_string(),
        author: None,
        version: None,
        description: None,
        modid: None,
        fingerprint: String::new(),
        folder: folder.to_string(),
        kind: ModKind::File,
        source,
        enabled: true,
        imported_at: 0,
        size_bytes: 0,
        parts: 1,
    }
}

/// **战役没启用，它带来的模组就不该铺进游戏目录。**
///
/// 战役已停用而模组仍留在 `Mods/` 属于错误状态 —— 这些模组本就随那一版战役而来。
/// 用户自己导入的独立模组不受影响。
#[test]
fn campaign_mods_follow_their_campaign() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let game = tmp.path().join("游戏");
    std::fs::create_dir_all(&game).expect("建目录");
    crate::sc2::test_support::write_install_markers(&game);
    let installation = Installation::from_root(&game, DiscoverySource::Manual).expect("安装");

    let data = tmp.path().join("data");

    // 独立模组：内容在库里
    let lib_dir = data.join("mods").join("lib1");
    std::fs::create_dir_all(&lib_dir).expect("建目录");
    std::fs::write(lib_dir.join("独立.SC2Mod"), b"x").expect("写");

    // 战役带来的模组：内容在战役版本目录里
    let camp_dir = data
        .join("campaigns")
        .join("wol")
        .join("v1")
        .join("附带的模组");
    std::fs::create_dir_all(&camp_dir).expect("建目录");
    std::fs::write(camp_dir.join("附带.SC2Mod"), b"y").expect("写");

    let index = serde_json::json!({
        "mods": [
            mod_record("lib1", "独立.SC2Mod", ModSource::Library),
            mod_record(
                "campaign-wol-v1-abc",
                "附带的模组",
                ModSource::Campaign {
                    slot: "wol".to_string(),
                    variant: "v1".to_string(),
                    path: "附带的模组".to_string(),
                },
            ),
        ]
    });
    std::fs::write(data.join("mods.json"), index.to_string()).expect("写索引");

    // wol 没有任何版本被启用（连 library.json 都没有）
    let report = sync(&data, &installation).expect("同步");

    assert!(
        report.placed.iter().any(|name| name.contains("独立")),
        "独立模组照铺：{:?}",
        report.placed
    );
    assert!(
        !report.placed.iter().any(|name| name.contains("附带")),
        "战役没启用，它带来的模组不该铺：{:?}",
        report.placed
    );
    assert!(
        !game.join("Mods").join("附带的模组").exists(),
        "游戏目录里也不该有"
    );
    assert!(
        report.warnings.iter().any(|line| line.contains("未写入")),
        "要有话说明白为什么没铺：{:?}",
        report.warnings
    );
}

/// 自制战役同时启用两个版本：归属于非最后选中版本的模组同样应写入，不得被误撤。
#[test]
fn campaign_mods_follow_every_enabled_custom_campaign() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let game = tmp.path().join("游戏");
    std::fs::create_dir_all(&game).expect("建目录");
    crate::sc2::test_support::write_install_markers(&game);
    let installation = Installation::from_root(&game, DiscoverySource::Manual).expect("安装");

    let data = tmp.path().join("data");
    let library = crate::library::Library::new(data.clone());
    let payload = tmp.path().join("payload.SC2Map");
    std::fs::write(&payload, b"x").expect("写源文件");

    // 游戏目录中装有两个自制战役，槽位 active 仅记录最后启用的「乙」
    let mut manifest = crate::library::install::Manifest::default();
    for (variant, id, mod_name) in [
        ("甲", "campaign-custom-jia", "甲模组"),
        ("乙", "campaign-custom-yi", "乙模组"),
    ] {
        // 独立模组库中的内容：单文件 .SC2Mod
        let lib_dir = data.join("mods").join(id);
        std::fs::create_dir_all(&lib_dir).expect("建模组库目录");
        std::fs::write(lib_dir.join(format!("{mod_name}.SC2Mod")), b"m").expect("写模组");
        let mut plan = crate::library::install::Plan::new(crate::library::Owner::Campaign {
            slot: "custom".to_string(),
            variant: variant.to_string(),
        });
        plan.push(
            payload.clone(),
            format!("Maps/CustomCampaigns/{variant}/{variant}.SC2Map"),
        );
        manifest
            .apply(library.root(), &installation, &plan)
            .expect("装");
    }
    let mut index = crate::library::LibraryIndex::default();
    index.slots.insert(
        "custom".to_string(),
        crate::library::CampaignSlot {
            active: Some("乙".to_string()),
            ..Default::default()
        },
    );
    library.save_index(&index).expect("写索引");

    let index = serde_json::json!({
        "mods": [
            mod_record(
                "campaign-custom-jia",
                "甲模组",
                ModSource::Campaign {
                    slot: "custom".to_string(),
                    variant: "甲".to_string(),
                    path: "甲模组".to_string(),
                },
            ),
            mod_record(
                "campaign-custom-yi",
                "乙模组",
                ModSource::Campaign {
                    slot: "custom".to_string(),
                    variant: "乙".to_string(),
                    path: "乙模组".to_string(),
                },
            ),
        ]
    });
    std::fs::write(data.join("mods.json"), index.to_string()).expect("写索引");

    let report = sync(&data, &installation).expect("同步");
    assert!(
        report.placed.iter().any(|name| name.contains("甲模组")),
        "已启用的另一自制战役所携带的模组同样应写入：{:?} / {:?}",
        report.placed,
        report.warnings
    );
    assert!(report.placed.iter().any(|name| name.contains("乙模组")));
}
