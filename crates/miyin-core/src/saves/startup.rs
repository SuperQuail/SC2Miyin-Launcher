//! 桌面启动时仅读取已有偏好；首次分组只复制，明确切换战役时才交换现场。
use super::{
    Isolation, ORIGINAL, SavesRoots,
    backup::group_dir,
    games,
    groups::{fresh_group, isolation, state_file, write_isolation},
    transaction::{self, Transaction},
};
use crate::error::{Error, Result};
use std::{fs, path::Path};

pub(super) fn require_idle() -> Result<()> {
    #[cfg(windows)]
    if crate::platform::sc2_running()? {
        return Err(Error::PackageRejected(
            "星际争霸 II 正在运行，存档操作已暂停。请退出游戏后重试。".into(),
        ));
    }
    Ok(())
}

/// 自定义数据目录不可设在正在归档的存档树中。
pub fn check_save_paths(root: &Path, docs: &Path) -> Result<()> {
    let data = crate::safety::resolve(root)?;
    let docs = crate::safety::resolve(docs)?;
    if data == docs
        || ["Accounts", "Banks", "Saves"]
            .iter()
            .any(|name| data.starts_with(docs.join(name)))
        || ["saves", "save-games", "save-original"]
            .iter()
            .any(|name| docs.starts_with(data.join(name)))
    {
        return Err(Error::PackageRejected(
            "数据目录与游戏存档目录重叠，请选择独立的数据目录。".into(),
        ));
    }
    Ok(())
}

/// 桌面端两种模式共用。旧开关（含仅 Banks）按原值保留，不能根据当前战役猜测旧档归属。
pub fn initialize_isolation(root: &Path, documents: Option<&Path>) -> Result<Isolation> {
    initialize_when_idle(root, documents, require_idle)
}

fn initialize_when_idle(
    root: &Path,
    documents: Option<&Path>,
    check: impl FnOnce() -> Result<()>,
) -> Result<Isolation> {
    if let Some(docs) = documents {
        check_save_paths(root, docs)?;
    }
    let _lock = transaction::lock(root)?;
    let mut state = isolation(root)?;
    if !state_file(root).try_exists()? {
        for name in ["saves", "save-games", "save-original"] {
            let dir = root.join(name);
            if transaction::metadata(&dir)?.is_some()
                && fs::read_dir(dir)?.next().transpose()?.is_some()
            {
                return Err(Error::PackageRejected(
                    "已有存档分组但缺少隔离记录。请核对备份后在「设置 → 存档」中手动开启。".into(),
                ));
            }
        }
        // 未明确开启隔离时不接管现场，也不写入偏好。
        return Ok(state);
    }
    if pending(&state) {
        check()?;
        let docs = documents.ok_or_else(|| {
            Error::PackageRejected("未找到星际争霸 II 文档目录，请确认系统文档目录后重试。".into())
        })?;
        prepare_original(root, &SavesRoots::discover(docs), &mut state)?;
    }
    Ok(state)
}

fn pending(state: &Isolation) -> bool {
    state.enabled && state.manage_saves && state.active.is_none() && state.assignments.is_empty()
}

/// 调用方持有存档锁。空目录不创建原版组，首次切组前再次检查后来出现的进度。
pub(super) fn prepare_original(
    root: &Path,
    roots: &SavesRoots,
    state: &mut Isolation,
) -> Result<()> {
    if !pending(state) {
        return Ok(());
    }
    let layout = roots.layout()?;
    let banks = roots.files_in(&layout.banks)?.1;
    let mut tx = Transaction::default();
    tx.track_banks(roots, &banks)?;
    let mut snapshot = games::initial_files(&mut tx, roots, &layout.regions)?;
    if banks.is_empty() && snapshot.is_empty() {
        return Ok(());
    }
    for (name, path, size) in &banks {
        let rel = if roots
            .banks()
            .first()
            .is_some_and(|dir| dir == roots.documents())
        {
            format!("Banks/{name}")
        } else {
            name.clone()
        };
        snapshot.push((rel, path.clone(), *size));
    }
    // 独立保留首次快照。运行中的组会随玩家进度更新，不能作为原始备份。
    let initial = root.join("save-original");
    match transaction::metadata(&initial)? {
        Some(meta) if !meta.is_dir() => {
            return Err(Error::PackageRejected(
                "首次备份目录不可用，请检查数据目录。".into(),
            ));
        }
        Some(_) => {} // 关闭后重新启用也不覆盖最初的备份。
        None => tx.new_directory(&initial, &snapshot)?,
    }
    let name = fresh_group(root, ORIGINAL)?;
    let dir = group_dir(root, &name)?;
    let result = (|| {
        tx.directory(&dir, &banks)?;
        roots.verify_layout(&layout)?;
        state.active = Some(name);
        tx.commit(|| write_isolation(root, state))
    })();
    if result.is_err() {
        // 仅撤销本次预留的空组，回滚未完成时保留非空目录。
        let _ = fs::remove_dir(dir);
    }
    result
}

#[test]
fn running_game_defers_the_snapshot_and_keeps_the_preference() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let docs = temp.path().join("docs");
    super::set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    fs::create_dir_all(docs.join("Banks")).unwrap();
    fs::write(docs.join("Banks/a.SC2Bank"), "原版").unwrap();
    let busy = || Err(Error::PackageRejected("游戏正在运行".into()));
    assert!(initialize_when_idle(&data, Some(&docs), busy).is_err());
    let state = isolation(&data).unwrap();
    assert!(pending(&state));
    assert!(!data.join("save-original").exists());
    assert_eq!(
        fs::read_to_string(docs.join("Banks/a.SC2Bank")).unwrap(),
        "原版"
    );
    assert!(
        initialize_isolation(&data, Some(&docs))
            .unwrap()
            .active
            .is_some()
    );
}
