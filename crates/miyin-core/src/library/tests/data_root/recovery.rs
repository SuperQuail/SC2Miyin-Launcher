//! 数据根迁移和中断恢复共用默认目录夹具。
use super::{exe, expected_root, installation, legacy_dir, resolve_default, sibling, user_dirs};
use crate::library::{DataPaths, DataRootPlan, data_root::resolve_data_root_with};
use std::fs;
use std::path::Path;

fn startup(base: &Path, executable: &Path) -> Result<DataRootPlan, String> {
    let (documents, fallback) = user_dirs(base);
    resolve_data_root_with(
        documents.as_deref(),
        fallback.as_deref(),
        &installation(base),
        executable,
        None,
    )
    .for_startup()
}

#[test]
fn migration_preserves_the_existing_root_across_restarts() {
    for (recover, with_lock, incoming) in [
        (false, true, "tools/keep.bin"),
        (false, true, "tools/keep.bin/child"),
        (true, true, "tools/keep.bin"),
        (false, false, "tools/other.bin"),
    ] {
        let base = tempfile::tempdir().unwrap();
        let root = expected_root(base.path());
        fs::create_dir_all(root.join("tools")).unwrap();
        if with_lock {
            fs::write(root.join("saves.lock"), b"").unwrap();
        }
        fs::write(root.join("tools/keep.bin"), b"current").unwrap();
        let legacy = if recover {
            sibling(&root, ".partial")
        } else {
            legacy_dir(base.path())
        };
        fs::create_dir_all(legacy.join(incoming).parent().unwrap()).unwrap();
        fs::write(legacy.join(incoming), b"legacy").unwrap();
        fs::write(legacy.join("library.json"), b"{}").unwrap();

        let plan = resolve_default(base.path());
        assert_eq!(plan.migrated, !recover, "{}", plan.note);
        assert!(!legacy.exists());
        resolve_default(base.path());
        assert_eq!(fs::read(root.join("library.json")).unwrap(), b"{}");
        assert_eq!(fs::read(root.join(incoming)).unwrap(), b"legacy");
        let parked = sibling(&root, ".incomplete");
        assert_eq!(fs::read(parked.join("tools/keep.bin")).unwrap(), b"current");
    }
}

#[test]
fn tools_in_a_partial_without_a_source_survive_restarts() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    let partial = sibling(&root, ".partial");
    fs::create_dir_all(partial.join("tools")).unwrap();
    fs::write(partial.join("tools/keep"), b"tool").unwrap();
    resolve_default(base.path());
    resolve_default(base.path());
    assert_eq!(fs::read(root.join("tools/keep")).unwrap(), b"tool");
}

#[test]
fn interrupted_copy_and_interrupted_source_removal_keep_the_full_library() {
    for (source_index, copied_more) in [(false, true), (true, true), (true, false)] {
        let base = tempfile::tempdir().unwrap();
        let root = expected_root(base.path());
        let source = legacy_dir(base.path());
        let partial = sibling(&root, ".partial");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&partial).unwrap();
        fs::write(partial.join("library.json"), b"{}").unwrap();
        if source_index {
            fs::write(source.join("library.json"), b"{}").unwrap();
        }
        for (dir, text) in [(&source, b"new"), (&partial, b"old")] {
            fs::create_dir_all(dir.join("logs")).unwrap();
            fs::write(dir.join("logs/run.log"), text).unwrap();
        }
        let full = if copied_more { &partial } else { &source };
        fs::create_dir_all(full.join("campaigns")).unwrap();
        fs::write(full.join("campaigns/keep"), b"full").unwrap();
        resolve_default(base.path());
        resolve_default(base.path());
        assert_eq!(fs::read(root.join("campaigns/keep")).unwrap(), b"full");
    }
}

#[test]
fn conflicting_payloads_are_preserved_and_reported() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    let source = legacy_dir(base.path());
    let partial = sibling(&root, ".partial");
    for (dir, bytes) in [(&source, b"one"), (&partial, b"two")] {
        fs::create_dir_all(dir.join("campaigns")).unwrap();
        fs::write(dir.join("library.json"), b"{}").unwrap();
        fs::write(dir.join("campaigns/map"), bytes).unwrap();
    }

    let error = startup(base.path(), &exe(base.path())).unwrap_err();
    assert!(error.contains("冲突"), "{error}");
    assert_eq!(fs::read(source.join("campaigns/map")).unwrap(), b"one");
    assert_eq!(fs::read(partial.join("campaigns/map")).unwrap(), b"two");
}

#[test]
fn legacy_directory_link_must_keep_its_target_after_a_move() {
    for (relative, nested) in [(false, false), (true, false), (false, true)] {
        let base = tempfile::tempdir().unwrap();
        let root = expected_root(base.path());
        let source = legacy_dir(base.path());
        let parent = source.parent().unwrap();
        let real = if nested {
            root.join("old")
        } else {
            parent.join("old")
        };
        fs::create_dir_all(parent).unwrap();
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("library.json"), b"{}").unwrap();
        let target = if relative {
            std::path::Path::new("old")
        } else {
            &real
        };
        if !link_dir(target, &source) {
            return;
        }
        let plan = resolve_default(base.path());
        assert_eq!(plan.migrated, !relative && !nested, "{}", plan.note);
        let link = if plan.migrated { plan.root } else { source };
        assert!(link.is_symlink());
        assert_eq!(fs::read(link.join("library.json")).unwrap(), b"{}");
        assert_eq!(fs::read(real.join("library.json")).unwrap(), b"{}");
    }
}

fn link_dir(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_dir(target, link) {
        assert_eq!(error.raw_os_error(), Some(1314));
        eprintln!("缺少创建目录链接的权限，跳过链接检查");
        return false;
    }
    true
}

#[test]
fn a_staged_legacy_link_can_finish_after_restart() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    let partial = sibling(&root, ".partial");
    let real = base.path().join("real");
    fs::create_dir_all(partial.parent().unwrap()).unwrap();
    fs::create_dir(&real).unwrap();
    fs::write(real.join("library.json"), b"{}").unwrap();
    if !link_dir(&real, &partial) {
        return;
    }
    let plan = startup(base.path(), &exe(base.path())).unwrap();
    assert_eq!(fs::read(plan.root.join("library.json")).unwrap(), b"{}");
    assert!(!partial.is_symlink());
}

#[test]
fn a_migration_must_not_move_an_intermediate_link_out_of_the_target_path() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    let real = base.path().join("real");
    let source = legacy_dir(base.path());
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::create_dir_all(&root).unwrap();
    fs::create_dir(&real).unwrap();
    fs::write(real.join("library.json"), b"{}").unwrap();
    let middle = root.join("tools");
    if !link_dir(&real, &middle) || !link_dir(&middle, &source) {
        return;
    }
    assert!(startup(base.path(), &exe(base.path())).is_err());
    assert!(middle.is_symlink());
    assert_eq!(fs::read(source.join("library.json")).unwrap(), b"{}");
}

#[test]
fn nested_alias_cannot_hide_a_dependency_on_the_current_root() {
    let base = tempfile::tempdir().unwrap();
    let root = expected_root(base.path());
    let real = base.path().join("real");
    let source = legacy_dir(base.path());
    let bridge = root.join("tools/bridge");
    let alias = base.path().join("alias");
    fs::create_dir_all(bridge.parent().unwrap()).unwrap();
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    fs::create_dir_all(real.join("inner")).unwrap();
    fs::write(real.join("inner/library.json"), b"{}").unwrap();
    if !link_dir(&real, &bridge)
        || !link_dir(&bridge, &alias)
        || !link_dir(&alias.join("inner"), &source)
    {
        return;
    }
    assert!(startup(base.path(), &exe(base.path())).is_err());
    assert_eq!(fs::read(source.join("library.json")).unwrap(), b"{}");
}

#[test]
fn startup_stops_before_cleanup_can_reach_a_nested_library() {
    for name in ["temp/old", "updates/old", "webview2/old"] {
        let base = tempfile::tempdir().unwrap();
        let root = expected_root(base.path());
        let real = root.join(name);
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("library.json"), b"{}").unwrap();
        fs::write(root.join("saves.lock"), b"").unwrap();
        let source = legacy_dir(base.path());
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        if !link_dir(&real, &source) {
            return;
        }
        let result = startup(base.path(), &exe(base.path()));
        if let Ok(plan) = &result {
            let paths = DataPaths::new(&plan.root);
            paths.ensure().unwrap();
            paths.sweep_temp().unwrap();
            paths.remove_legacy_dirs();
        }
        assert_eq!(fs::read(real.join("library.json")).unwrap(), b"{}");
        assert!(result.is_err());
    }
}

#[cfg(windows)]
#[test]
#[ignore = "需要 MIYIN_CROSS_VOLUME 指定第二个卷"]
fn a_failed_cross_volume_link_move_does_not_keep_parking_the_root() {
    let volume = std::env::var_os("MIYIN_CROSS_VOLUME").expect("第二个卷");
    let base = tempfile::tempdir().unwrap();
    let launcher = tempfile::tempdir_in(volume).unwrap();
    let real = base.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("library.json"), b"{}").unwrap();
    let link = launcher.path().join("data");
    if !link_dir(&real, &link) {
        return;
    }
    let root = expected_root(base.path());
    DataPaths::new(&root).ensure().unwrap();
    fs::write(root.join("saves.lock"), b"").unwrap();
    for _ in 0..2 {
        assert!(startup(base.path(), &launcher.path().join("launcher.exe")).is_err());
        assert!(root.join("saves.lock").is_file());
        assert!(!sibling(&root, ".incomplete").exists());
        assert!(link.is_symlink());
    }
}
