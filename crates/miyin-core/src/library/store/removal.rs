//! 仅操作目标 Mod，按安装清单区分同一槽位里同时启用的自制战役。

use super::{
    AbortOnBusy, BusyDecision, Error, Installation, Library, Result, binding_key, require_slot,
    versions,
};
use crate::library::{Manifest, Owner, activation, incremental_patch};

/// 删除整个 Mod 的卡片、历史版本及旧备份，保留玩家存档和其他 Mod。
pub fn remove_variant(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
) -> Result<Vec<String>> {
    remove_variant_with(
        library,
        installation,
        slot_slug,
        variant_id,
        &mut AbortOnBusy,
    )
}

/// 同 [`remove_variant`]，但由 `decision` 决定如何处理无法删除的文件。
pub fn remove_variant_with(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    let _guard = incremental_patch::edit()?;
    remove_locked(library, installation, slot_slug, variant_id, decision)
}

/// 仅撤下选中卡片在游戏目录的文件，保留同一槽位的其他自制战役及全部历史。
pub(super) fn deactivate_locked(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
    decision: &mut dyn BusyDecision,
) -> Result<Option<Vec<String>>> {
    // **「装着没」看安装清单，不看 `slot.active`** —— 后者只记「最后选中的那个」：
    // 多装的版本、上次激活中途失败的、手工改过索引的都不在其中。
    // 按 `active` 判断会直接删库目录，游戏目录里的文件与清单记录一起留下，
    // 从此无人认领（R4）。
    if let Some(reason) = Manifest::health(library.root()) {
        return Err(Error::ManifestMismatch(reason));
    }
    let manifest = Manifest::load_migrating(library.root(), installation);
    let owner = Owner::Campaign {
        slot: slot_slug.to_string(),
        variant: variant_id.to_string(),
    };
    if manifest.of(&owner).is_empty() {
        return Ok(None);
    }
    #[cfg(windows)]
    if crate::platform::sc2_running()? {
        return Err(Error::PackageRejected(
            "请先退出星际争霸 II 游戏及战役自带的独立外置启动器，再停用或删除正在使用的 Mod。"
                .into(),
        ));
    }
    let warnings = activation::remove_owner_with(library, installation, &owner, decision)?;
    if !Manifest::load(library.root()).of(&owner).is_empty() {
        return Err(Error::PackageRejected(
            "仍有文件被占用，已保留改版及历史版本。请先关闭可能占用这些文件的程序（星际争霸 II 游戏、战役自带的独立外置启动器），待其完全退出后重试。".into(),
        ));
    }
    Ok(Some(warnings))
}

pub(super) fn remove_locked(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    require_slot(slot_slug)?;
    let mut index = library.read_index()?;
    let slot = index.slots.get(slot_slug).cloned().unwrap_or_default();

    if !slot.variants.iter().any(|variant| variant.id == variant_id) {
        return Err(Error::CampaignNotFound(variant_id.to_string()));
    }

    let mut warnings = if let Some(messages) =
        deactivate_locked(library, installation, slot_slug, variant_id, decision)?
    {
        // 停用会更新索引，重新读取后再删卡片。
        index = library.read_index()?;
        messages
    } else {
        Vec::new()
    };

    if let Some(slot) = index.slots.get_mut(slot_slug) {
        slot.variants.retain(|variant| variant.id != variant_id);
        if slot.active.as_deref() == Some(variant_id) {
            slot.active = None;
        }
    }
    index.bindings.remove(&binding_key(slot_slug, variant_id));
    warnings.extend(versions::remove_all(
        library,
        slot_slug,
        variant_id,
        || library.save_index(&index),
    )?);

    Ok(warnings)
}
