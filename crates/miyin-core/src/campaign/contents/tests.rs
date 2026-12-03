//! 读取层的测试：目录来源、加密包的密码错误、7-Zip 清单解析。
//!
//! 拆出来是为了守住「单文件 ≤800 行」（AGENTS §6）—— 逻辑本身还在 upper 模块。

use super::*;

#[test]
fn dir_backend_lists_and_reads() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("Maps/Campaign/void")).expect("mkdir");
    std::fs::write(dir.path().join("Maps/Campaign/void/a.SC2Map"), b"hello").expect("write");

    let mut out = Vec::new();
    collect_dir(dir.path(), dir.path(), &mut out).expect("collect");

    let names: Vec<&str> = out.iter().map(|(name, _)| name.as_str()).collect();
    assert!(names.contains(&"Maps"));
    assert!(names.contains(&"Maps/Campaign/void/a.SC2Map"));

    let (_, path) = out
        .iter()
        .find(|(name, _)| name.ends_with("a.SC2Map"))
        .expect("找到地图");
    assert_eq!(path.file_name().unwrap(), "a.SC2Map");
    assert!(
        out.iter()
            .any(|(name, path)| name == "Maps" && path.as_os_str().is_empty()),
        "目录要用空路径占位，保证与条目清单对齐"
    );
}

/// 直接读一个目录：清单与内容都对，而且**不复制**（路径就在原目录里）。
#[test]
fn opens_a_directory_in_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pack = dir.path().join("MyCampaign");
    std::fs::create_dir_all(pack.join("maps")).expect("mkdir");
    std::fs::write(pack.join("maps/a.SC2Map"), b"hello").expect("write");

    let mut contents = Contents::open_source(&pack, None).expect("打开目录");
    let index = contents
        .entries()
        .iter()
        .position(|entry| entry.name == "maps/a.SC2Map")
        .expect("列得到文件");

    assert_eq!(contents.read(index).as_deref(), Some(b"hello".as_slice()));
    assert!(
        contents
            .entries()
            .iter()
            .any(|entry| entry.name == "maps" && entry.is_dir),
        "目录也要列出来（解压时按它建目录）"
    );
}

/// 真正走一遍 7-Zip：列清单、读条目、整包解压、剥内容根。
///
/// 用内置 7z.exe 现场打一个包 —— 这是 Archive 唯一的实现，测试必须真的过一遍它。
#[test]
#[cfg(windows)]
fn seven_zip_round_trips_and_strips_content_root() {
    let Some(sevenz) = crate::archive::bundled_for_tests() else {
        return;
    };
    crate::archive::use_for_tests(&sevenz);

    let dir = tempfile::tempdir().expect("tempdir");
    let source = dir.path().join("Reborn");
    std::fs::create_dir_all(source.join("maps")).expect("mkdir");
    std::fs::write(source.join("读取说明.txt"), "中文内容").expect("write");
    std::fs::write(source.join("maps/01.SC2Map"), b"stub").expect("write");

    let archive = dir.path().join("pack.zip");
    let packed = std::process::Command::new(&sevenz)
        .current_dir(dir.path())
        .arg("a")
        .arg("-tzip")
        .arg("-mcu=on")
        .arg(&archive)
        .arg("Reborn")
        .output()
        .expect("run 7z");
    assert!(packed.status.success(), "7z 打包失败");

    let mut contents = Contents::open(&archive).expect("打开压缩包");
    let names: Vec<&str> = contents.entries().iter().map(|e| e.name.as_str()).collect();
    assert!(
        names.contains(&"Reborn/读取说明.txt"),
        "中文条目名不能变成乱码：{names:?}"
    );

    let index = contents
        .entries()
        .iter()
        .position(|entry| entry.name == "Reborn/maps/01.SC2Map")
        .expect("列得到地图");
    assert_eq!(contents.read(index).as_deref(), Some(b"stub".as_slice()));

    let destination = dir.path().join("out");
    assert!(
        contents.unpack_all(&destination, 1).expect("整包解压"),
        "压缩包应当走整体解压"
    );
    assert_eq!(
        std::fs::read(destination.join("读取说明.txt")).expect("read"),
        "中文内容".as_bytes()
    );
    assert!(destination.join("maps/01.SC2Map").is_file());
    assert!(!destination.join("Reborn").exists(), "内容根那一层要剥掉");
}

/// 加密包：没密码 / 密码错都是**类型化的错误**，不是"文件坏了"。
#[test]
#[cfg(windows)]
fn encrypted_archive_reports_password_errors() {
    let Some(sevenz) = crate::archive::bundled_for_tests() else {
        return;
    };
    crate::archive::use_for_tests(&sevenz);

    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("a.txt"), b"secret").expect("write");
    let archive = dir.path().join("locked.7z");
    let packed = std::process::Command::new(&sevenz)
        .current_dir(dir.path())
        .arg("a")
        .arg("-t7z")
        .arg("-pmiyin")
        .arg(&archive)
        .arg("a.txt")
        .output()
        .expect("run 7z");
    assert!(packed.status.success(), "7z 打包失败");

    assert!(matches!(
        Contents::open(&archive),
        Err(Error::PasswordRequired(_))
    ));
    assert!(matches!(
        Contents::open_with_password(&archive, Some("wrong")),
        Err(Error::WrongPassword)
    ));

    let mut opened = Contents::open_with_password(&archive, Some("miyin")).expect("密码对了就能开");
    assert_eq!(opened.read(0).as_deref(), Some(b"secret".as_slice()));
}
#[test]
fn copy_stripped_moves_the_prefix_directory_whole() {
    let source = tempfile::tempdir().expect("tempdir");
    let destination = tempfile::tempdir().expect("tempdir");
    // 真实包的形态：整包多套一层目录，里面是上千个文件
    let root = source.path().join("SlayTheStarCraft_v1.3.0");
    std::fs::create_dir_all(root.join("Mods/Archipelago.SC2Mod/Base.SC2Data")).expect("mkdir");
    std::fs::write(
        root.join("Mods/Archipelago.SC2Mod/Base.SC2Data/a.galaxy"),
        b"a",
    )
    .expect("write");
    std::fs::write(root.join("readme.txt"), b"r").expect("write");

    copy_stripped(source.path(), destination.path(), 1).expect("copy");

    assert!(destination.path().join("readme.txt").is_file());
    assert!(
        destination
            .path()
            .join("Mods/Archipelago.SC2Mod/Base.SC2Data/a.galaxy")
            .is_file()
    );
    assert!(!destination.path().join("SlayTheStarCraft_v1.3.0").exists());
}

#[test]
fn copy_stripped_without_prefix_still_works() {
    let source = tempfile::tempdir().expect("tempdir");
    let destination = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(source.path().join("Maps")).expect("mkdir");
    std::fs::write(source.path().join("Maps/a.SC2Map"), b"m").expect("write");

    copy_stripped(source.path(), destination.path(), 0).expect("copy");

    assert!(destination.path().join("Maps/a.SC2Map").is_file());
}
