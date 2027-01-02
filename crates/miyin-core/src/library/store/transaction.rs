//! 完整包替换。最后才保存索引，失败时按相反顺序还原游戏文件和版本目录。

use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::library::{
    Library, LibraryIndex, Manifest, Owner, PANEL_DATA_DIR, Variant, activation, require_slot,
};
use crate::safety;

use super::Update;

pub(super) fn publish(
    mut work: tempfile::TempDir,
    target: &Path,
    staged: &Path,
    archive: Option<super::versions::storage::Archive>,
    commit: impl FnOnce() -> Result<Vec<String>>,
) -> Result<Vec<String>> {
    let old = archive.as_ref().map_or_else(
        || work.path().join("old"),
        |entry| entry.files_dir(work.path()),
    );
    let panel = staged.join(PANEL_DATA_DIR);
    if panel.try_exists()? {
        return Err(Error::PackageRejected(format!(
            "包内包含保留路径 {PANEL_DATA_DIR}，请移除后重新打包"
        )));
    }

    // 开始移动原件后，即使回调异常退出也不得自动清除暂存区。
    let mut archive = archive;
    if let Some(entry) = &mut archive {
        if !target.try_exists()? {
            return Err(Error::CampaignNotFound(target.display().to_string()));
        }
        entry.disable_cleanup();
    }
    work.disable_cleanup(true);
    let mut parked = false;
    let mut moved_panel = false;
    let mut created_panel = false;
    let mut published = false;
    let result = (|| {
        if target.try_exists()? {
            crate::platform::rename_locked_or_retry(target, &old)?;
            parked = true;
            let from = old.join(PANEL_DATA_DIR);
            if from.try_exists()? {
                if !from.is_dir()
                    || safety::ensure_within(&old, &from)?
                        != safety::resolve(&old)?.join(PANEL_DATA_DIR)
                {
                    return Err(Error::PackageRejected(
                        "面板数据目录无效，请检查原版本目录".into(),
                    ));
                }
                crate::platform::rename_locked_or_retry(&from, &panel)?;
                moved_panel = true;
            }
        }
        if !moved_panel {
            fs::create_dir(&panel)?;
            created_panel = true;
        }
        crate::platform::rename_locked_or_retry(staged, target)?;
        published = true;
        commit()
    })();
    let error = match result {
        Ok(mut warnings) => {
            if let Some(entry) = &archive {
                match super::versions::storage::finish(entry, &old, target) {
                    Ok(extra) => warnings.extend(extra),
                    Err(error) => {
                        warnings.push(format!("历史版本内容更新失败（旧版本已保留）：{error}"))
                    }
                }
            }
            let path = work.path().to_path_buf();
            work.disable_cleanup(false);
            if let Err(error) = work.close() {
                warnings.push(format!(
                    "操作已完成，暂存文件清理失败。请检查 {}（{error}）",
                    path.display()
                ));
            }
            return Ok(warnings);
        }
        Err(error) => error,
    };
    let rollback = (|| -> Result<()> {
        if published {
            crate::platform::rename_locked_or_retry(target, staged)?;
        }
        if moved_panel {
            crate::platform::rename_locked_or_retry(&panel, &old.join(PANEL_DATA_DIR))?;
        } else if created_panel {
            fs::remove_dir(&panel)?;
        }
        if parked {
            crate::platform::rename_locked_or_retry(&old, target)?;
        }
        Ok(())
    })();
    if let Err(again) = rollback {
        return Err(Error::ManifestMismatch(format!(
            "更新失败（{error}），版本目录恢复失败（{again}）。请保留并检查 {}、{} 和 {}",
            old.display(),
            work.keep().display(),
            target.display()
        )));
    }
    if let Some(entry) = &mut archive {
        entry.restore_cleanup();
    }
    work.disable_cleanup(false);
    Err(error)
}

pub(super) fn reinstall(
    library: &Library,
    index: &LibraryIndex,
    slot: &str,
    variant: &Variant,
    update: Update<'_>,
) -> Result<Vec<String>> {
    refresh(library, index, slot, variant, None, update)
}

pub(super) fn refresh(
    library: &Library,
    index: &LibraryIndex,
    slot: &str,
    variant: &Variant,
    overlay: Option<&crate::library::Plan>,
    update: Update<'_>,
) -> Result<Vec<String>> {
    let save_index = || library.save_index(index);
    let data = library.root();
    let manifest = match fs::read(Manifest::path(data)) {
        Ok(bytes) => serde_json::from_slice::<Manifest>(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Manifest::load_migrating(data, update.installation)
        }
        Err(e) => return Err(e.into()),
    };
    let owner = Owner::Campaign {
        slot: slot.to_owned(),
        variant: variant.id.clone(),
    };
    if !manifest.files.iter().any(|file| file.owner == owner) {
        save_index()?;
        return Ok(Vec::new());
    }

    #[cfg(windows)]
    if crate::platform::sc2_running()? {
        return Err(Error::PackageRejected(
            "请先退出星际争霸 II 游戏及战役自带的独立外置启动器，再更新已启用的 Mod。无需手动停用。".into(),
        ));
    }
    // 原版本仍然启用，只刷新它自己的文件。保持当前选中的自制战役及存档组不变。
    let kind = require_slot(slot)?;
    let full;
    let plan = if let Some(prepared) = overlay {
        prepared
    } else {
        full = activation::plan_for(library, index, slot, variant, &kind)?;
        &full
    };
    if let Some(item) = plan.items.iter().find(|item| !item.source.exists()) {
        return Err(Error::PackageRejected(format!(
            "更新前检查未找到 {} 所需的文件 {}，已保留现有安装。",
            item.target,
            item.source.display()
        )));
    }
    // 自动更新不接管其他已启用作品的文件。先检测冲突，再移动文件。
    let occupied: std::collections::BTreeMap<_, _> = manifest
        .files
        .iter()
        .filter(|file| file.owner != owner)
        .map(|file| (file.target.replace('\\', "/").to_lowercase(), &file.owner))
        .collect();
    if !occupied.is_empty() {
        for item in &plan.items {
            let target = item.target.replace('\\', "/").to_lowercase();
            let descendant = format!("{target}/");
            let collision = occupied
                .get(&target)
                .or_else(|| {
                    target
                        .match_indices('/')
                        .find_map(|(end, _)| occupied.get(&target[..end]))
                })
                .or_else(|| {
                    occupied
                        .range(descendant.clone()..)
                        .next()
                        .filter(|(key, _)| key.starts_with(&descendant))
                        .map(|(_, owner)| owner)
                });
            if let Some(other) = collision {
                return Err(Error::PackageRejected(format!(
                    "「{}」正在使用 {}，本次操作已取消，其他 Mod 不受影响。",
                    other.label(),
                    item.target
                )));
            }
        }
    }
    // 持有编辑锁，磁盘索引仍是本次改动前的选择。旧来源损坏时仍允许完整重铺。
    let previous = if overlay.is_some() {
        activation::plan_for(library, &library.read_index()?, slot, variant, &kind).ok()
    } else {
        None
    };
    manifest.reinstall(
        data,
        update.installation,
        plan,
        previous.as_ref().map(|plan| (plan, variant)),
        update.decision,
        save_index,
    )
}
