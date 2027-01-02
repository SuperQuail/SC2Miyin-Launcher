//! 数据根解析、应用路径与旧目录迁移。

use std::path::{Path, PathBuf};

use crate::library::DataRootPlan;

mod recovery;

/// 建一个像样的游戏安装目录，返回它。
fn installation(base: &Path) -> PathBuf {
    let path = base.join("BLZ").join("StarCraft II");
    std::fs::create_dir_all(&path).expect("安装目录");
    path
}

/// Windows 的默认根 / mac 的历史默认根：安装目录的同级。
fn new_root(base: &Path) -> PathBuf {
    base.join("BLZ").join(crate::library::DATA_DIR_NAME)
}

/// 这台平台上默认根在测试目录里该落的地方：
/// Windows 是安装目录同级，mac 是「文稿」下的总文件夹。
fn expected_root(base: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        base.join("Documents")
            .join(crate::library::MAC_DATA_DIR_NAME)
    }
    #[cfg(not(target_os = "macos"))]
    {
        new_root(base)
    }
}

/// 测试里的「文稿」与退路目录 —— 只有 mac 用得上，Windows 都是 None。
fn user_dirs(base: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    #[cfg(target_os = "macos")]
    {
        (
            Some(base.join("Documents")),
            Some(
                base.join("App Support")
                    .join(crate::library::MAC_DATA_DIR_NAME),
            ),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = base;
        (None, None)
    }
}

/// 不碰真实「文稿」目录的 resolve：mac 上把 documents / fallback 指到临时目录里。
fn resolve(
    base: &Path,
    documents: Option<&Path>,
    fallback: Option<&Path>,
    installation: &Path,
    executable: &Path,
    configured: Option<&Path>,
) -> DataRootPlan {
    let (default_documents, default_fallback) = user_dirs(base);
    crate::library::data_root::resolve_data_root_with(
        documents.or(default_documents.as_deref()),
        fallback.or(default_fallback.as_deref()),
        installation,
        executable,
        configured,
    )
    .into_plan()
}

/// 绿色版的数据目录：exe 同级的 `data/`。
fn legacy_dir(base: &Path) -> PathBuf {
    base.join("launcher").join("data")
}

/// 绿色版的启动器本体（只算路径，不建文件）。
fn exe(base: &Path) -> PathBuf {
    base.join("launcher").join("miyin-launcher.exe")
}

/// 数据根始终在**安装目录的同级**（Windows 的默认位置、mac 的历史位置）；没有安装目录就没有数据根，不回退到 exe 同级。
#[test]
fn data_root_is_the_installation_sibling() {
    assert_eq!(
        crate::library::data_root(Path::new("D:/Game/BLZ/StarCraft II")),
        PathBuf::from("D:/Game/BLZ").join(crate::library::DATA_DIR_NAME)
    );
    // 相对路径也照算，不会滑到 exe 同级的 data/
    assert_eq!(
        crate::library::data_root(Path::new("StarCraft II")),
        PathBuf::from(crate::library::DATA_DIR_NAME)
    );
}

/// Windows 的默认根就是同级那份；mac 的默认根是「文稿」下的一个总文件夹（只算路径）。
#[test]
fn default_data_root_follows_the_platform_rule() {
    let installation = Path::new("D:/Game/BLZ/StarCraft II");
    #[cfg(not(target_os = "macos"))]
    assert_eq!(
        crate::library::default_data_root(installation),
        new_root(Path::new("D:/Game"))
    );
    #[cfg(target_os = "macos")]
    assert_eq!(
        crate::library::default_data_root(installation),
        dirs::document_dir()
            .expect("文稿目录")
            .join(crate::library::MAC_DATA_DIR_NAME),
        "mac 不挂游戏旁边，挂当前用户的「文稿」"
    );
}

/// 用户指定了数据目录：直接使用，且不改动游戏目录旁的已有库（不迁移）。
#[test]
fn configured_root_wins_over_the_default_and_skips_migration() {
    let base = tempfile::tempdir().expect("临时目录");
    let installation = installation(base.path());
    let game_side = new_root(base.path());
    std::fs::create_dir_all(&game_side).expect("游戏旁边的库");
    std::fs::write(game_side.join("library.json"), "{}").expect("library.json");

    let custom = base.path().join("MyData");
    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        Some(&custom),
    );

    assert_eq!(plan.root, custom, "自定义目录优先");
    assert!(!plan.migrated, "不触碰其他目录");
    assert!(plan.legacy.is_none(), "没有迁移源");
    assert!(
        game_side.join("library.json").is_file(),
        "游戏旁边的旧库原样留着"
    );
}

/// 配置里是空路径时按没配置处理。
#[test]
fn empty_configured_root_falls_back_to_the_default() {
    let base = tempfile::tempdir().expect("临时目录");
    let installation = installation(base.path());
    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        Some(Path::new("")),
    );
    assert_eq!(plan.root, expected_root(base.path()));
}

/// 数据根下的布局：临时只进 temp，工具与日志在根下。
#[test]
fn data_paths_only_computes_paths() {
    let base = tempfile::tempdir().expect("临时目录");
    let installation = installation(base.path());

    let root = crate::library::default_data_root(&installation);
    let existed = root.exists();
    let paths = crate::library::data_paths(&installation);
    #[cfg(not(target_os = "macos"))]
    assert_eq!(root, new_root(base.path()));

    assert_eq!(paths.root, root);
    assert_eq!(paths.temp, root.join("temp"));
    assert_eq!(paths.updates, root.join("temp").join("updates"));
    assert_eq!(paths.tool_downloads, root.join("temp").join("tools"));
    assert_eq!(paths.webview2_download, root.join("temp").join("webview2"));
    assert_eq!(paths.tools, root.join("tools"));
    assert_eq!(paths.logs, root.join("logs"));
    assert_eq!(root.exists(), existed, "只算路径，不该碰磁盘");
}

/// ensure 建好整套目录；sweep_temp 只清 temp，不碰库与工具。
#[test]
fn ensure_builds_the_layout_and_sweep_clears_only_temp() {
    let base = tempfile::tempdir().expect("临时目录");
    let paths = crate::library::DataPaths::new(new_root(base.path()));
    paths.ensure().expect("建目录");

    for dir in [
        &paths.temp,
        &paths.updates,
        &paths.tool_downloads,
        &paths.webview2_download,
        &paths.tools,
        &paths.logs,
    ] {
        assert!(dir.is_dir(), "{} 要建好", dir.display());
    }

    std::fs::create_dir_all(paths.updates.join("staging")).expect("暂存");
    std::fs::write(paths.updates.join("staging").join("package.zip"), b"zip").expect("写");
    std::fs::write(paths.root.join("library.json"), b"{}").expect("库");
    std::fs::write(paths.tools.join("keep.bin"), b"tool").expect("工具");

    let removed = paths.sweep_temp().expect("清临时目录");
    assert_eq!(removed, 1, "只该删暂存里的一个条目");
    assert!(
        !paths.updates.join("staging").exists(),
        "更新暂存内容要删除"
    );
    assert!(paths.updates.is_dir(), "temp 下的固定子目录保留");
    assert!(paths.root.join("library.json").is_file(), "库不能碰");
    assert!(paths.tools.join("keep.bin").is_file(), "工具不能碰");
}

/// 旧的 hosting 目录（updates/、webview2/）要能被一次清掉。
#[test]
fn remove_legacy_dirs_clears_old_hosting_folders() {
    let base = tempfile::tempdir().expect("临时目录");
    let paths = crate::library::DataPaths::new(new_root(base.path()));
    std::fs::create_dir_all(paths.root.join("updates").join("0.1.0a20")).expect("旧更新");
    std::fs::create_dir_all(paths.root.join("webview2")).expect("旧 profile 占位");
    std::fs::create_dir_all(&paths.tools).expect("工具");

    assert_eq!(paths.remove_legacy_dirs(), 2);
    assert!(!paths.root.join("updates").exists());
    assert!(!paths.root.join("webview2").exists());
    assert!(paths.tools.is_dir(), "工具目录不是旧的 hosting 目录");
}

fn resolve_default(base: &Path) -> DataRootPlan {
    resolve(base, None, None, &installation(base), &exe(base), None)
}

/// 全新机器：没有既有数据，直接使用默认根。
#[test]
fn fresh_install_uses_the_new_root_without_migrating() {
    let base = tempfile::tempdir().expect("临时目录");
    let installation = installation(base.path());

    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        None,
    );
    assert_eq!(plan.root, expected_root(base.path()));
    assert!(!plan.migrated);
    assert!(plan.legacy.is_none(), "没有旧数据时不该报 legacy");
}

#[test]
fn restart_before_import_preserves_isolation_and_original_progress() {
    let base = tempfile::tempdir().unwrap();
    let game = installation(base.path());
    let root = new_root(base.path());
    let docs = base.path().join("docs");
    std::fs::create_dir_all(docs.join("Saves")).unwrap();
    std::fs::write(docs.join("Saves/a.SC2Save"), "原版").unwrap();
    crate::saves::set_isolation(&root, &docs.join("Banks"), true).unwrap();
    crate::saves::set_isolation(&root, &docs.join("Banks"), false).unwrap();
    assert!(!root.join("library.json").exists());
    let plan = resolve(base.path(), None, None, &game, &exe(base.path()), None);
    assert_eq!(plan.root, expected_root(base.path()), "{}", plan.note);
    assert!(
        !crate::saves::initialize_isolation(&plan.root, Some(&docs))
            .unwrap()
            .enabled
    );
    assert_eq!(
        std::fs::read_to_string(plan.root.join("save-original/Saves/a.SC2Save")).unwrap(),
        "原版"
    );
}

/// 既有数据要**迁移过去**，且内容完整（迁移后原位置不再存在）。
#[test]
fn migration_moves_legacy_data_and_keeps_the_content() {
    let base = tempfile::tempdir().expect("临时目录");
    let legacy = legacy_dir(base.path());
    std::fs::create_dir_all(legacy.join("campaigns").join("wol")).expect("旧数据");
    std::fs::write(legacy.join("library.json"), b"{}").expect("索引");
    std::fs::write(legacy.join("campaigns").join("wol").join("a.txt"), b"hello").expect("版本内容");

    let installation = installation(base.path());

    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        None,
    );
    assert!(plan.migrated, "应当完成迁移：{}", plan.note);
    assert_eq!(plan.root, expected_root(base.path()));
    assert!(!legacy.exists(), "迁移后原位置不应存在");
    assert_eq!(
        std::fs::read_to_string(plan.root.join("library.json")).expect("索引"),
        "{}"
    );
    assert_eq!(
        std::fs::read_to_string(plan.root.join("campaigns").join("wol").join("a.txt"))
            .expect("版本内容"),
        "hello"
    );
}

/// 新根已有内容时**一律不改动**：不覆盖、不合并、不删除既有数据（数据属于用户）。
#[test]
fn migration_never_touches_an_existing_new_root() {
    let base = tempfile::tempdir().expect("临时目录");
    let legacy = legacy_dir(base.path());
    std::fs::create_dir_all(&legacy).expect("旧数据");
    std::fs::write(legacy.join("library.json"), b"OLD").expect("旧索引");

    let installation = installation(base.path());
    let new_root = expected_root(base.path());
    std::fs::create_dir_all(&new_root).expect("新数据目录");
    std::fs::write(new_root.join("library.json"), b"NEW").expect("新索引");

    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        None,
    );
    assert!(!plan.migrated, "新根已有内容，不应改动");
    assert_eq!(
        std::fs::read_to_string(plan.root.join("library.json")).expect("新索引"),
        "NEW"
    );
    assert_eq!(
        std::fs::read_to_string(legacy.join("library.json")).expect("旧索引还在"),
        "OLD",
        "既有数据不应被覆盖或删除"
    );
}

/// 跨盘迁移中途中断时，新根会留下**不完整**目录（没有 library.json）。
/// 若只按 `root.exists()` 判定 → 索引读成空 → 界面上整个库消失。
#[test]
fn half_copied_root_is_not_trusted() {
    let base = tempfile::tempdir().expect("临时目录");
    let legacy = legacy_dir(base.path());
    std::fs::create_dir_all(legacy.join("campaigns").join("wol")).expect("旧数据");
    std::fs::write(legacy.join("library.json"), b"{\"slots\":{}}").expect("旧索引");

    let installation = installation(base.path());
    let root = expected_root(base.path());
    std::fs::create_dir_all(root.join("campaigns")).expect("不完整新根");
    std::fs::write(root.join("campaigns").join("half.txt"), b"half").expect("不完整内容");

    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        None,
    );
    assert!(plan.migrated, "不完整目录不该被认成完整库：{}", plan.note);
    assert!(
        plan.root.join("library.json").is_file(),
        "完整的那份要迁移进来"
    );
    assert!(!legacy.exists(), "旧数据已迁移");
    assert!(
        plan.note.contains("未完成"),
        "要说明上一次迁移未完成：{}",
        plan.note
    );
}

/// 留存的 `<root>.partial`（迁移中途断电）要在下次启动时继续完成。
#[test]
fn partial_leftover_is_recovered_on_next_start() {
    let base = tempfile::tempdir().expect("临时目录");
    let legacy = legacy_dir(base.path());
    std::fs::create_dir_all(&legacy).expect("旧数据");
    std::fs::write(legacy.join("library.json"), b"{}").expect("旧索引");

    let installation = installation(base.path());
    let partial = crate::library::data_root::partial_root(&expected_root(base.path()));
    std::fs::create_dir_all(&partial).expect("遗留的中转目录");
    std::fs::write(partial.join("junk.txt"), b"junk").expect("不完整内容");

    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        None,
    );
    assert!(plan.migrated, "{}", plan.note);
    assert!(plan.root.join("library.json").is_file());
    assert!(
        !crate::library::data_root::partial_root(&plan.root).exists(),
        "中转目录要清干净"
    );
}

/// 新根路径上是个**文件** —— 挪到一边留证，然后把既有数据迁移进来（不回退到原根）。
/// mac 上总文件夹建不出来（路径被文件占用）时使用退路目录，既有数据同样迁入。
#[test]
fn a_file_blocking_the_new_root_is_parked() {
    let base = tempfile::tempdir().expect("临时目录");
    let legacy = legacy_dir(base.path());
    std::fs::create_dir_all(&legacy).expect("旧数据");
    std::fs::write(legacy.join("library.json"), b"{}").expect("旧索引");

    let installation = installation(base.path());
    std::fs::create_dir_all(expected_root(base.path()).parent().expect("父目录"))
        .expect("新根的父目录");
    std::fs::write(expected_root(base.path()), b"not a dir").expect("占位文件");

    let plan = resolve(
        base.path(),
        None,
        None,
        &installation,
        &exe(base.path()),
        None,
    );
    assert!(plan.migrated, "应该绕过挡路的文件并完成迁移：{}", plan.note);
    #[cfg(not(target_os = "macos"))]
    {
        assert_eq!(plan.root, expected_root(base.path()), "数据根不换地方");
        assert!(plan.root.is_dir(), "现已是目录");
        assert!(
            plan.note.contains("未完成"),
            "要说清发生了什么事：{}",
            plan.note
        );
    }
    #[cfg(target_os = "macos")]
    {
        let (_, fallback) = user_dirs(base.path());
        assert_eq!(
            plan.root,
            fallback.expect("退路目录"),
            "建不出总文件夹就退到 Application Support"
        );
        assert!(
            plan.note.contains("不可写"),
            "要说清为什么换了地方：{}",
            plan.note
        );
    }
    assert!(plan.root.join("library.json").is_file(), "旧数据已迁移过来");
}

/// 空目录不算「不完整」：尚未导入过内容的新机器不应每次启动都生成一个 `.incomplete`。
#[test]
fn an_empty_root_is_not_half_baked() {
    let base = tempfile::tempdir().expect("临时目录");
    let root = expected_root(base.path());
    std::fs::create_dir_all(&root).expect("空的新根");

    for _ in 0..3 {
        let plan = resolve_default(base.path());
        assert_eq!(plan.root, root, "空目录就该直接用");
    }
    assert!(!sibling(&root, ".incomplete").exists());
    assert!(!sibling(&root, ".incomplete-1").exists());
}

/// 首次导入之前，每次启动都不应生成 `miyin_launcher_data.incomplete-N`。
/// 原因：`ensure()` 建立的 temp/tools/logs 会让新根「有内容」却没有 library.json，被当成不完整目录移开。
/// 只有骨架的根表示尚未导入过内容，不算不完整。
#[test]
fn a_skeleton_root_is_not_half_baked() {
    let base = tempfile::tempdir().expect("临时目录");
    let root = expected_root(base.path());

    for _ in 0..3 {
        crate::library::DataPaths::new(&root)
            .ensure()
            .expect("启动器自己建的骨架");
        let plan = resolve_default(base.path());
        assert_eq!(plan.root, root, "只有骨架的根就该直接用：{}", plan.note);
    }
    assert!(
        !sibling(&root, ".incomplete").exists(),
        "不应再生成 .incomplete"
    );
    assert!(!sibling(&root, ".incomplete-1").exists());
}

/// 首次导入前，存档初始化留下的空锁文件不应导致下一次启动移走整个数据根。
#[test]
fn empty_save_lock_keeps_the_current_root_across_restarts() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    let docs = base.path().join("docs");
    let paths = crate::library::DataPaths::new(&root);
    let tool = paths.tools.join("keep.bin");

    for run in 0..3 {
        let plan = resolve_default(base.path());
        assert!(!sibling(&root, ".incomplete").exists(), "{}", plan.note);
        paths.ensure().unwrap();
        if run == 0 {
            std::fs::write(&tool, b"tool").unwrap();
        }
        crate::saves::initialize_isolation(&plan.root, Some(&docs)).unwrap();
        // 非 Windows 平台使用进程内锁，在此模拟 Windows 留下的文件。
        #[cfg(not(windows))]
        std::fs::write(root.join("saves.lock"), b"").unwrap();
        assert_eq!(std::fs::metadata(root.join("saves.lock")).unwrap().len(), 0);
        assert_eq!(std::fs::read(&tool).unwrap(), b"tool");
    }
}

#[test]
fn unexpected_save_lock_or_other_content_is_parked_intact() {
    for (file, bytes) in [
        ("saves.lock", "keep"),
        ("saves.lock/keep.txt", "keep"),
        ("Saves.lock", ""),
        ("unknown.txt", "keep"),
        ("tools", "keep"),
    ] {
        let base = tempfile::tempdir().unwrap();
        let root = expected_root(base.path());
        let data = root.join(file);
        std::fs::create_dir_all(data.parent().unwrap()).unwrap();
        if matches!(file, "unknown.txt" | "tools") {
            std::fs::write(root.join("saves.lock"), b"").unwrap();
        }
        std::fs::write(&data, bytes).unwrap();

        resolve_default(base.path());
        let parked = sibling(&root, ".incomplete");
        assert_eq!(
            std::fs::read_to_string(parked.join(file)).unwrap(),
            bytes,
            "{file}"
        );
    }
}

#[test]
fn save_lock_link_to_an_empty_file_is_parked() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    std::fs::create_dir_all(&root).unwrap();
    let target = base.path().join("empty");
    std::fs::write(&target, b"").unwrap();
    let lock = root.join("saves.lock");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &lock).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&target, &lock) {
        // 未启用开发者模式的 Windows 可能没有创建符号链接的权限。
        assert_eq!(error.raw_os_error(), Some(1314));
        eprintln!("缺少创建符号链接的权限，跳过链接检查");
        return;
    }
    resolve_default(base.path());
    let parked = sibling(&root, ".incomplete");
    assert!(parked.join("saves.lock").is_symlink());
    assert!(target.is_file());
}

#[test]
fn empty_save_lock_does_not_expose_link_targets_to_temp_cleanup() {
    for name in ["temp", "temp/updates", "temp/tools", "temp/webview2"] {
        let base = tempfile::tempdir().unwrap();
        let root = expected_root(base.path());
        let link = root.join(name);
        let outside = base.path().join("outside");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::fs::write(root.join("saves.lock"), b"").unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("keep"), b"keep").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        #[cfg(windows)]
        if let Err(error) = std::os::windows::fs::symlink_dir(&outside, &link) {
            assert_eq!(error.raw_os_error(), Some(1314));
            eprintln!("缺少创建目录链接的权限，跳过链接检查");
            return;
        }

        let unsafe_paths = crate::library::DataPaths::new(&root);
        assert!(unsafe_paths.ensure().is_err());
        assert!(unsafe_paths.sweep_temp().is_err());
        let plan = resolve_default(base.path());
        let paths = crate::library::DataPaths::new(plan.root);
        paths.ensure().unwrap();
        paths.sweep_temp().unwrap();
        assert!(outside.join("keep").is_file(), "{name} 的链接目标被清空");
        assert!(sibling(&root, ".incomplete").join(name).is_symlink());
    }
}

/// 历史版本遗留的 `.incomplete`：只剩骨架的清除，含用户数据的保留（作为留证）。
#[test]
fn skeleton_only_incomplete_dirs_are_swept_but_user_data_is_kept() {
    let base = tempfile::tempdir().expect("临时目录");
    let root = expected_root(base.path());
    crate::library::DataPaths::new(sibling(&root, ".incomplete"))
        .ensure()
        .expect("只剩骨架的留证");
    let keep = sibling(&root, ".incomplete-1");
    std::fs::create_dir_all(keep.join("campaigns").join("wol")).expect("装着用户数据的留证");
    std::fs::write(keep.join("campaigns").join("wol").join("a.txt"), b"a").expect("版本内容");
    let with_lock = sibling(&root, ".incomplete-2");
    crate::library::DataPaths::new(&with_lock).ensure().unwrap();
    std::fs::write(with_lock.join("saves.lock"), b"").unwrap();

    let plan = resolve_default(base.path());

    assert!(!sibling(&root, ".incomplete").exists(), "只剩骨架的该清掉");
    assert!(with_lock.join("saves.lock").is_file(), "历史目录仍须保留");
    assert!(
        keep.join("campaigns").join("wol").join("a.txt").is_file(),
        "用户数据不能碰"
    );
    assert!(plan.note.contains("清掉了 1 个"), "要说一声：{}", plan.note);
}

/// 迁移完成后**必须**删除原位置的数据，否则每次启动都会被当成「另一份数据」再次合并。
#[test]
fn migration_removes_the_legacy_dir_so_it_is_not_merged_twice() {
    let base = tempfile::tempdir().expect("临时目录");
    let legacy = legacy_dir(base.path());
    std::fs::create_dir_all(&legacy).expect("旧数据");
    std::fs::write(legacy.join("library.json"), b"{}").expect("旧索引");
    let installation = installation(base.path());
    let exe = exe(base.path());

    let first = resolve(base.path(), None, None, &installation, &exe, None);
    assert!(first.migrated, "{}", first.note);
    assert!(!legacy.exists(), "迁移后原位置不应存在：{}", first.note);

    let second = resolve(base.path(), None, None, &installation, &exe, None);
    assert!(
        second.legacy.is_none(),
        "第二次启动不应再识别到既有数据，否则会反复合并"
    );
    assert!(!second.migrated);
}

/// `<root>` 旁边那个带后缀的路径（`.incomplete`、`.partial`…）。
fn sibling(root: &Path, suffix: &str) -> PathBuf {
    let mut name = root.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;

    /// mac 的默认根是「文稿」下的总文件夹；游戏目录旁的历史数据（含用户数据）整体迁移过去，
    /// /Applications 中只剩骨架的 `.incomplete` 一并清理。
    #[test]
    fn documents_umbrella_is_the_default_and_the_old_game_side_root_migrates() {
        let base = tempfile::tempdir().expect("临时目录");
        let installation = installation(base.path());
        let old = new_root(base.path());
        std::fs::create_dir_all(old.join("campaigns").join("wol")).expect("旧版默认根");
        std::fs::write(old.join("library.json"), b"{}").expect("索引");
        std::fs::write(old.join("campaigns").join("wol").join("a.txt"), b"hello")
            .expect("版本内容");
        let parked = sibling(&old, ".incomplete");
        crate::library::DataPaths::new(&parked)
            .ensure()
            .expect("历史版本遗留的空壳");

        let plan = resolve(
            base.path(),
            None,
            None,
            &installation,
            &exe(base.path()),
            None,
        );

        let root = base
            .path()
            .join("Documents")
            .join(crate::library::MAC_DATA_DIR_NAME);
        assert_eq!(plan.root, root, "总文件夹在「文稿」下");
        assert!(plan.migrated, "{}", plan.note);
        assert_eq!(plan.legacy.as_deref(), Some(old.as_path()));
        assert_eq!(
            std::fs::read_to_string(root.join("campaigns").join("wol").join("a.txt"))
                .expect("版本内容"),
            "hello"
        );
        assert!(!old.exists(), "游戏目录旁的那份迁移后不应残留");
        assert!(!parked.exists(), "只剩骨架的 .incomplete 该清掉");
        // 配置目录不动：仍在 Application Support（这里只验证 resolve 没碰退路目录）
        let (_, fallback) = user_dirs(base.path());
        assert!(!fallback.expect("退路目录").exists(), "文稿可写就不用退路");
    }

    /// 「文稿」不可写（系统弹窗点了「不允许」）：退到 Application Support，旧数据照样迁进去，并说明原因。
    #[test]
    fn falls_back_to_application_support_when_documents_is_not_writable() {
        let base = tempfile::tempdir().expect("临时目录");
        let installation = installation(base.path());
        let old = new_root(base.path());
        std::fs::create_dir_all(&old).expect("旧版默认根");
        std::fs::write(old.join("library.json"), b"{}").expect("索引");
        // 「文稿」的上级是个文件：建不出总文件夹
        let blocker = base.path().join("blocker");
        std::fs::write(&blocker, b"file").expect("挡路文件");
        let documents = blocker.join("Documents");
        let fallback = base
            .path()
            .join("App Support")
            .join(crate::library::MAC_DATA_DIR_NAME);

        let plan = resolve(
            base.path(),
            Some(&documents),
            Some(&fallback),
            &installation,
            &exe(base.path()),
            None,
        );

        assert_eq!(plan.root, fallback, "退路目录");
        assert!(plan.note.contains("不可写"), "要说清原因：{}", plan.note);
        assert!(plan.migrated, "{}", plan.note);
        assert!(
            fallback.join("library.json").is_file(),
            "旧数据迁进退路目录"
        );
        assert!(!old.exists(), "旧的那份已迁移");
    }

    /// 游戏旁边只剩骨架的旧根（我们自己建的空壳）直接清掉，不当迁移源。
    #[test]
    fn a_skeleton_only_old_root_is_removed_instead_of_migrated() {
        let base = tempfile::tempdir().expect("临时目录");
        let old = new_root(base.path());
        crate::library::DataPaths::new(&old)
            .ensure()
            .expect("只剩骨架的旧根");

        let plan = resolve_default(base.path());

        assert!(!old.exists(), "空壳该清掉");
        assert!(!plan.migrated);
        assert!(plan.legacy.is_none(), "空壳不是迁移源");
    }

    #[test]
    fn linked_old_root_is_left_in_place() {
        let base = tempfile::tempdir().unwrap();
        let old = new_root(base.path());
        std::fs::create_dir_all(old.with_file_name("outside").join("tools")).unwrap();
        std::os::unix::fs::symlink("outside", &old).unwrap();
        let plan = resolve_default(base.path());
        assert!(old.is_symlink());
        assert!(plan.legacy.is_none() && !plan.migrated);
        assert!(plan.root.is_dir() && !plan.root.is_symlink());
    }
}
