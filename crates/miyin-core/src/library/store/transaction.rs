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
    commit: impl FnOnce() -> Result<Vec<String>>,
) -> Result<Vec<String>> {
    let old = work.path().join("old");
    let panel = staged.join(PANEL_DATA_DIR);
    if panel.try_exists()? {
        return Err(Error::PackageRejected(format!(
            "包内包含保留路径 {PANEL_DATA_DIR}，请移除后重新打包"
        )));
    }

    // 开始移动原件后，即使回调异常退出也不得自动清除暂存区。
    work.disable_cleanup(true);
    let mut parked = false;
    let mut moved_panel = false;
    let mut published = false;
    let result = (|| {
        if target.try_exists()? {
            fs::rename(target, &old)?;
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
                fs::rename(from, &panel)?;
                moved_panel = true;
            }
        }
        if !moved_panel {
            fs::create_dir(&panel)?;
        }
        fs::rename(staged, target)?;
        published = true;
        commit()
    })();
    let Err(error) = result else {
        work.disable_cleanup(false);
        return result;
    };
    let rollback = (|| -> std::io::Result<()> {
        if published {
            fs::rename(target, staged)?;
        }
        if moved_panel {
            fs::rename(&panel, old.join(PANEL_DATA_DIR))?;
        }
        if parked {
            fs::rename(&old, target)?;
        }
        Ok(())
    })();
    if let Err(again) = rollback {
        return Err(Error::ManifestMismatch(format!(
            "更新失败（{error}），版本目录恢复失败（{again}）。请保留并检查 {} 和 {}",
            work.keep().display(),
            target.display()
        )));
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

    // 原版本仍然启用，只刷新它自己的文件。保持当前选中的自制战役及存档组不变。
    let plan = activation::plan_for(library, index, slot, variant, &require_slot(slot)?)?;
    manifest.reinstall(
        data,
        update.installation,
        &plan,
        update.decision,
        save_index,
    )
}
