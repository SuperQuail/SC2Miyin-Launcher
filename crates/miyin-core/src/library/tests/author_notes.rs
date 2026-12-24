//! 作者说明随版本导入和读取，包含不可信文件及旧索引的回归测试。
use std::fs;

use super::fixture::{build_zip, fixture};
use crate::library::{ImportMode, import};

#[test]
fn archives_keep_notes_and_overwrite_replaces_the_list() {
    let f = fixture();
    let first = build_zip(
        f.work.path(),
        "v1.zip",
        &[
            (
                "wrap/metadata.txt",
                "title=测试\ndesc=战役简介\ndoc=手册.txt\n",
            ),
            ("wrap/01.SC2Map", "stub"),
            ("wrap/手册.txt", "原文"),
            ("wrap/docs/README.md", "# 用法\n-demo"),
            ("wrap/示例.txt", "开发指令：-test"),
            ("wrap/01.SC2Mod/说明.txt", "内部文件"),
        ],
    );
    let v = import(&f.library, &first, "wol", ImportMode::Rename).unwrap();
    assert_eq!(v.note_files.unwrap().len(), 3);
    let notes = f.library.variant_author_notes("wol", &v.id).unwrap();
    let sources: Vec<_> = notes.iter().map(|n| n.source.as_str()).collect();
    assert_eq!(
        sources,
        ["手册.txt", "docs/README.md", "示例.txt", "版本简介"]
    );
    assert_eq!(notes[1].text, "# 用法\n-demo");
    assert_eq!(notes[3].text, "战役简介");
    let next = build_zip(
        f.work.path(),
        "v2.zip",
        &[
            ("metadata.txt", "title=测试\nversion=2"),
            ("01.SC2Map", "stub"),
            ("README", "第二版"),
        ],
    );
    import(&f.library, &next, "wol", ImportMode::Overwrite).unwrap();
    let notes = f.library.variant_author_notes("wol", &v.id).unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].text, "第二版");
}

#[test]
fn legacy_index_is_read_only_and_skips_resources_secrets_code_and_binary() {
    let f = fixture();
    let source = f.work.path();
    fs::write(source.join("01.SC2Map"), "stub").unwrap();
    let v = import(&f.library, source, "wol", ImportMode::Rename).unwrap();
    let root = f.library.slot_dir("wol").join(&v.id);
    for (name, text) in [
        ("使用说明.ps1", "开发指令"),
        ("README.cmd.txt", "作弊码"),
        ("README.md", "function doThing() { }"),
        ("notes.txt", "api_key = example"),
        ("说明.md", "https://example.invalid/?pwd=example"),
        ("密码说明.txt", "战役"),
        ("游戏指南.txt", "\0二进制"),
        ("data.txt", "ordinary data"),
        ("GameStrings.txt", "战役"),
        ("Mods/说明.txt", "内部文件"),
        (".miyin-data/README", "不应读取"),
        ("Maps/a.SC2Map/秘籍.txt", "内部文件"),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let mut index = f.library.index();
    let item = &mut index.slots.get_mut("wol").unwrap().variants[0];
    item.note_files = None;
    item.doc = Some("../README.txt".into());
    item.description = Some("token: example".into());
    f.library.save_index(&index).unwrap();
    let before = fs::read(f.library.index_path()).unwrap();
    fs::write(root.parent().unwrap().join("README.txt"), "不可见").unwrap();
    assert!(
        f.library
            .variant_author_notes("wol", &v.id)
            .unwrap()
            .is_empty()
    );
    let (gbk, _, _) = encoding_rs::GBK.encode("作弊码示例：-test");
    fs::write(root.join("说明.txt"), gbk).unwrap();
    let notes = f.library.variant_author_notes("wol", &v.id).unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].text, "作弊码示例：-test");
    assert_eq!(before, fs::read(f.library.index_path()).unwrap());
    assert!(f.library.variant_author_notes("wol", "../").is_err());
    assert!(f.library.variant_author_notes("..", &v.id).is_err());
}

#[test]
fn bounds_and_revalidates_indexed_files() {
    let f = fixture();
    let source = f.work.path();
    fs::write(source.join("01.SC2Map"), "stub").unwrap();
    fs::write(source.join("README.txt"), vec![b'a'; 1024 * 1024 + 1]).unwrap();
    for i in 0..15 {
        fs::write(source.join(format!("说明{i}.txt")), vec![b'b'; 1024 * 1024]).unwrap();
    }
    let v = import(&f.library, source, "wol", ImportMode::Rename).unwrap();
    assert_eq!(v.note_files.unwrap().len(), 12);
    let notes = f.library.variant_author_notes("wol", &v.id).unwrap();
    assert_eq!(notes.len(), 4);
    assert!(notes.iter().all(|n| n.source.starts_with("说明")));

    let mut index = f.library.index();
    index.slots.get_mut("wol").unwrap().variants[0].note_files = Some(vec![
        "../README.txt".into(),
        "docs/../说明0.txt".into(),
        "docs\\..\\说明0.txt".into(),
        "C:/README.txt".into(),
        "README.txt:说明.txt".into(),
        "docs/README.txt".into(),
    ]);
    f.library.save_index(&index).unwrap();
    let outside = f.work.path();
    fs::write(outside.join("README.txt"), "不可见").unwrap();
    let link = f.library.slot_dir("wol").join(&v.id).join("docs");
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside, link).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_dir(outside, link) {
        // 非开发者模式的 Windows 创建符号链接需要额外权限。
        assert_eq!(error.raw_os_error(), Some(1314));
    }
    assert!(
        f.library
            .variant_author_notes("wol", &v.id)
            .unwrap()
            .is_empty()
    );
}
