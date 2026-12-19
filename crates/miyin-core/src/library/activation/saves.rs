//! 启用、地图启动和战网入口共用的存档检查。
use super::{Error, Installation, Library, Result, require_slot};
use crate::saves;

/// 从战网入口启动时，只有确定战役版本后才能切组。
pub fn prepare_launch_saves(
    library: &Library,
    installation: &Installation,
    slot: Option<&str>,
) -> Result<()> {
    let state = saves::isolation(library.root())?;
    if let Some(warning) = state.warning {
        return Err(Error::PackageRejected(warning));
    }
    if !state.enabled {
        return Ok(());
    }
    let index = library.read_index()?;
    let unknown =
        || Error::PackageRejected("无法确定存档组，请从目标战役页选择版本并启动游戏。".into());
    let Some(slot) = slot else {
        // 首页没有目标。只有尚未切组且没有启用其他战役时才沿用原版现场。
        if !state.assignments.is_empty() || index.slots.values().any(|entry| entry.active.is_some())
        {
            return Err(unknown());
        }
        if state.active.is_none() {
            saves::initialize_isolation(library.root(), installation.documents_root.as_deref())?;
        }
        return Ok(());
    };
    let active = index
        .slots
        .get(slot)
        .and_then(|entry| entry.active.as_deref());
    if slot == "custom" && active.is_none() {
        return Err(unknown());
    }
    switch_saves(library, installation, slot, active)
}

/// 启用及直接启动已安装的战役都先核对存档组；切换失败不得带着上一组继续。
pub fn switch_saves(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: Option<&str>,
) -> Result<()> {
    require_slot(slot_slug)?;
    let state = saves::isolation(library.root())?;
    if let Some(warning) = state.warning {
        return Err(Error::PackageRejected(warning));
    }
    if !state.enabled {
        return Ok(());
    }
    if let Some(id) = variant_id
        && !library
            .read_index()?
            .slots
            .get(slot_slug)
            .is_some_and(|entry| entry.variants.iter().any(|item| item.id == id))
    {
        return Err(Error::CampaignNotFound(id.to_owned()));
    }
    let documents = installation
        .documents_root
        .as_deref()
        .ok_or_else(|| Error::PackageRejected("未找到星际争霸 II 文档目录，无法切换存档".into()))?;
    saves::check_save_paths(library.root(), documents)?;
    let roots = saves::SavesRoots::discover(documents);
    if slot_slug == "custom" && variant_id.is_none() {
        return saves::leave_custom(library.root(), &roots);
    }
    let key = saves::isolation_key(library, slot_slug, variant_id);
    let label = saves::group_label(library, &key);
    saves::ensure_for_slot_paths(library.root(), &roots, &key, &label)?;
    Ok(())
}
