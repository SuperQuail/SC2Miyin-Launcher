//! 版本历史的差异存储：只保存改动与删除的旧文件，未变化的文件不复制。

use super::fixture::*;
use super::versions::{history_id, manage};
use crate::library::versions::{self, Action};
use crate::library::{ImportMode, import};
use std::fs;
use std::path::Path;

#[test]
fn history_stores_only_different_content() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let package = |version: &str| {
        build_zip(
            f.work.path(),
            &format!("shared-{version}.zip"),
            &[
                (
                    "metadata.txt",
                    &format!(
                        "title=共享改版
id=shared
campaign=wol
version={version}
"
                    ),
                ),
                ("maps/mission.SC2Map", version),
                ("docs/shared.txt", "common"),
            ],
        )
    };
    let id = import(&f.library, &package("1.0"), "wol", ImportMode::Rename)
        .unwrap()
        .id;
    let path = package("2.0");
    let preview = versions::preview(&f.library, "wol", &id, &path).unwrap();
    manage(&f, &id, Action::Import { preview }, Some(&path)).unwrap();

    let history_root = f.library.root().join("version-history/wol").join(&id);
    let entry = history_root.join(history_id(&f, &id, "1.0"));
    assert!(entry.join("files.json").is_file(), "历史版本应保存差异清单");
    assert!(!entry.join("files").exists(), "历史版本不再保留全量目录");
    let read_manifest = |entry: &Path| -> serde_json::Value {
        serde_json::from_slice(&fs::read(entry.join("files.json")).unwrap()).unwrap()
    };
    let manifest = read_manifest(&entry);
    let restore = manifest["restore"].as_array().unwrap();
    assert!(
        restore
            .iter()
            .any(|file| file["path"] == "maps/mission.SC2Map"),
        "改动过的旧文件应保存原内容"
    );
    assert!(
        !restore.iter().any(|file| file["path"] == "docs/shared.txt"),
        "未变化的文件不应进入历史存储"
    );
    assert!(
        !manifest["remove"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path == "docs/shared.txt"),
        "未变化的文件不应进入删除清单"
    );
    let mut blob_files = Vec::new();
    for bucket in fs::read_dir(history_root.join("blobs")).unwrap() {
        for file in fs::read_dir(bucket.unwrap().path()).unwrap() {
            blob_files.push(file.unwrap().path());
        }
    }
    assert!(
        !blob_files
            .iter()
            .any(|file| fs::read(file).unwrap() == b"common"),
        "相同的共享文件不应复制进历史存储"
    );

    // 再更新一版：旧条目重算为相对新当前版本的差异，仍只保存变动内容
    let path = package("3.0");
    let preview = versions::preview(&f.library, "wol", &id, &path).unwrap();
    manage(&f, &id, Action::Import { preview }, Some(&path)).unwrap();
    let new_manifest = read_manifest(&history_root.join(history_id(&f, &id, "2.0")));
    assert!(
        new_manifest["restore"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == "maps/mission.SC2Map")
    );
    let rebased = read_manifest(&entry);
    assert!(
        rebased["restore"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == "maps/mission.SC2Map"),
        "旧条目仍应保存最早版本被改动的文件"
    );
    assert!(
        !rebased["restore"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| file["path"] == "docs/shared.txt")
    );

    // 切换回最早的版本，按差异还原（含未变化的共享文件）
    manage(
        &f,
        &id,
        Action::Switch {
            id: history_id(&f, &id, "1.0"),
        },
        None,
    )
    .unwrap();
    let root = f.library.slot_dir("wol").join(&id);
    assert_eq!(
        fs::read_to_string(root.join("maps/mission.SC2Map")).unwrap(),
        "1.0"
    );
    assert_eq!(
        fs::read_to_string(root.join("docs/shared.txt")).unwrap(),
        "common"
    );
}

#[test]
fn incremental_patch_history_keeps_only_changed_and_deleted_files() {
    use sha2::{Digest, Sha256};
    let mut f = fixture();
    f.installation.documents_root = None;
    let base = build_zip(
        f.work.path(),
        "inc-1.0.zip",
        &[
            (
                "metadata.txt",
                "title=增量改版
id=inc
campaign=wol
version=1.0
",
            ),
            ("maps/mission.SC2Map", "v1"),
            ("docs/shared.txt", "common"),
            ("docs/old.txt", "old"),
        ],
    );
    let id = import(&f.library, &base, "wol", ImportMode::Rename)
        .unwrap()
        .id;
    let hash = |text: &str| format!("{:x}", Sha256::digest(text.as_bytes()));
    let manifest = format!(
        r#"{{"format":1,"mod_name":"增量改版","from_version":"1.0","to_version":"2.0","writes":[{{"path":"maps/mission.SC2Map","size":2,"sha256":"{}"}},{{"path":"docs/new.txt","size":3,"sha256":"{}"}}],"deletes":["docs/old.txt"]}}"#,
        hash("v2"),
        hash("new")
    );
    let patch = build_zip(
        f.work.path(),
        "patch-1.0-2.0.zip",
        &[
            ("miyin-patch.json", &manifest),
            ("payload/maps/mission.SC2Map", "v2"),
            ("payload/docs/new.txt", "new"),
        ],
    );
    let preview = versions::preview(&f.library, "wol", &id, &patch).unwrap();
    assert!(preview.incremental);
    manage(&f, &id, Action::Import { preview }, Some(&patch)).unwrap();

    let history_root = f.library.root().join("version-history/wol").join(&id);
    let entry = history_root.join(history_id(&f, &id, "1.0"));
    let saved: serde_json::Value =
        serde_json::from_slice(&fs::read(entry.join("files.json")).unwrap()).unwrap();
    let mut restored: Vec<&str> = saved["restore"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    restored.sort();
    assert_eq!(
        restored,
        vec!["docs/old.txt", "maps/mission.SC2Map"],
        "只保存被改动与被删除的旧文件"
    );
    let mut removed: Vec<&str> = saved["remove"]
        .as_array()
        .unwrap()
        .iter()
        .map(|path| path.as_str().unwrap())
        .collect();
    removed.sort();
    assert_eq!(removed, vec!["docs/new.txt"], "新增文件记为待移除路径");
    let mut blob_files = Vec::new();
    for bucket in fs::read_dir(history_root.join("blobs")).unwrap() {
        for file in fs::read_dir(bucket.unwrap().path()).unwrap() {
            blob_files.push(file.unwrap().path());
        }
    }
    assert_eq!(blob_files.len(), 2, "共享内容只含两条被保存的旧文件");

    manage(
        &f,
        &id,
        Action::Switch {
            id: history_id(&f, &id, "1.0"),
        },
        None,
    )
    .unwrap();
    let root = f.library.slot_dir("wol").join(&id);
    assert_eq!(
        fs::read_to_string(root.join("maps/mission.SC2Map")).unwrap(),
        "v1"
    );
    assert_eq!(
        fs::read_to_string(root.join("docs/old.txt")).unwrap(),
        "old"
    );
    assert!(!root.join("docs/new.txt").exists());
    assert_eq!(
        fs::read_to_string(root.join("docs/shared.txt")).unwrap(),
        "common"
    );
}
