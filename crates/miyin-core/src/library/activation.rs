//! 战役切换。铺盘、清单和回滚共用 install，存档由 saves 管理。

use serde::Serialize;

use crate::error::{Error, Result};
use crate::sc2::Installation;

use super::compose;
use super::install::{AbortOnBusy, BusyDecision, Manifest, Owner, Plan};
use super::{Library, LibraryIndex, require_slot};

/// 撤下**所有战役**装的东西（独立模组不动），索引里的「启用」与存档组一并回原版。
///
/// **按安装清单撤，不看 `index.slots[..].active`**：后者只记「最后选中的那个」，
/// 崩溃、手工改动、多装的版本都不在其中，只按它撤会留下无人认领的残留文件。
pub fn deactivate(library: &Library, installation: &Installation) -> Result<Vec<String>> {
    deactivate_with(library, installation, &mut AbortOnBusy)
}

/// 同 [`deactivate`]，但由 `decision` 决定如何处理无法删除的文件。
pub fn deactivate_with(
    library: &Library,
    installation: &Installation,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    // 读取时并入旧格式清单（active.json），否则其中记录的文件会失去归属
    let mut manifest = Manifest::load_migrating(library.root(), installation);
    let mut warnings = Vec::new();

    let slots = campaign_slots(&manifest);
    for slot in &slots {
        warnings.extend(clear_slot(
            &mut manifest,
            library,
            installation,
            slot,
            decision,
        )?);
    }

    // 索引中的「启用」一并清除，否则界面仍显示「已启用」而游戏目录已为空。
    let mut index = library.index();
    for entry in index.slots.values_mut() {
        entry.active = None;
    }
    library.save_index(&index)?;

    // 存档组回各自的「原版组」
    for slot in &slots {
        switch_saves(library, installation, slot, None)?;
    }

    hotkeys::all_off(library, installation, &mut warnings);
    Ok(warnings)
}

/// 清单里出现过的战役槽位（去重，保持清单里的先后顺序）。
fn campaign_slots(manifest: &Manifest) -> Vec<String> {
    let mut slots: Vec<String> = Vec::new();
    for item in &manifest.files {
        if let Owner::Campaign { slot, .. } = &item.owner
            && !slots.contains(slot)
        {
            slots.push(slot.clone());
        }
    }
    slots
}

/// 撤掉某个槽位里**所有**装着的东西（按清单）。
///
/// `activate` 换版本时先调用它：只撤 `index.slots[..].active` 会遗留多装的版本，
/// 以及上次中途失败留下的文件。
fn clear_slot(
    manifest: &mut Manifest,
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    let mut owners: Vec<Owner> = Vec::new();
    for item in &manifest.files {
        if let Owner::Campaign { slot, .. } = &item.owner
            && slot == slot_slug
            && !owners.contains(&item.owner)
        {
            owners.push(item.owner.clone());
        }
    }
    let mut warnings = Vec::new();
    for owner in owners {
        warnings.extend(manifest.remove_with(library.root(), installation, &owner, decision)?);
    }
    Ok(warnings)
}

mod hotkeys;
pub use hotkeys::{prepare_launch_hotkeys, prepare_variant_hotkeys};
mod saves;
pub use saves::{prepare_launch_saves, switch_saves};

/// 启用某个版本；`variant_id` 传 `None` 表示**切回原版**。
///
/// 只影响这一个槽位 —— 别的槽位、以及独立模组装的东西都不动。
///
/// 三件事一次性完成：
/// 1. 按**安装清单**撤掉这个槽位**所有**装着的东西（不是只看 `slot.active`）；
/// 2. 铺新版本；**失败即回滚**为原版，不留半装状态；
/// 3. 开启隔离时先切组，切换失败停止启用。
///
pub fn activate(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: Option<&str>,
) -> Result<Vec<String>> {
    activate_with(
        library,
        installation,
        slot_slug,
        variant_id,
        &mut AbortOnBusy,
    )
}

/// 从启动器打开地图。与手动重新启用不同，可复用当前战役的完整安装。
pub fn prepare_map_launch(
    library: &Library,
    installation: &Installation,
    slot: &str,
    variant: &str,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    activate_inner(library, installation, slot, Some(variant), decision, true)
}

/// 同 [`activate`]，但由 `decision` 决定如何处理无法删除的文件。
pub fn activate_with(
    library: &Library,
    installation: &Installation,
    slot: &str,
    variant: Option<&str>,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    activate_inner(library, installation, slot, variant, decision, false)
}

fn activate_inner(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: Option<&str>,
    decision: &mut dyn BusyDecision,
    reuse_custom: bool,
) -> Result<Vec<String>> {
    let kind = require_slot(slot_slug)?;
    let mut index = library.index();
    // 读取时并入旧格式清单（active.json），否则其中记录的文件会失去归属
    let mut manifest = Manifest::load_migrating(library.root(), installation);
    let mut warnings = Vec::new();

    // 先检查包和铺盘计划；切回原版没有要铺的文件。
    let next = if let Some(id) = variant_id {
        let missing = || Error::CampaignNotFound(id.to_owned());
        let slot = index.slots.get(slot_slug).ok_or_else(missing)?;
        let variant = slot
            .variants
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(missing)?;
        let plan = plan_for(library, &index, slot_slug, variant, &kind)?;
        if reuse_custom
            && kind.is_custom()
            && slot.active.as_deref() == variant_id
            && manifest.matches_installation(library.root(), installation, &plan)?
        {
            // 即使战役没变，玩家也可能在存档页手动切过组。
            switch_saves(library, installation, slot_slug, variant_id)?;
            prepare_variant_hotkeys(library, installation, slot_slug, variant_id)?;
            return Ok(warnings);
        }
        Some((variant.name.clone(), plan))
    } else {
        None
    };
    let previous = crate::saves::isolation(library.root())?;
    switch_saves(library, installation, slot_slug, variant_id)?;
    // 自制战役可以共存。切回原版与更换官方改版都撤掉整个槽位。
    let removal = if kind.is_custom()
        && let Some((_, plan)) = &next
    {
        manifest.remove_with(library.root(), installation, &plan.owner, decision)
    } else {
        clear_slot(&mut manifest, library, installation, slot_slug, decision)
    };
    match removal {
        Ok(found) => warnings.extend(found),
        Err(error) => {
            if previous.enabled
                && let Some(name) = previous.active
                && let Some(docs) = &installation.documents_root
            {
                crate::saves::switch_paths(
                    library.root(),
                    &crate::saves::SavesRoots::discover(docs),
                    &name,
                )?;
            }
            return Err(error);
        }
    }

    if let Some((name, plan)) = next {
        match manifest.apply(library.root(), installation, &plan) {
            Ok(found) => warnings.extend(found),
            Err(error) => {
                let rollback = manifest.remove(library.root(), installation, &plan.owner);
                if let Some(slot) = index.slots.get_mut(slot_slug)
                    && let Some(id) = slot.active.take()
                {
                    hotkeys::removed(library, installation, slot_slug, &id, &mut warnings);
                }
                // 保存索引失败不得覆盖真正的失败原因，忽略此处的写入错误
                let _ = library.save_index(&index);
                // 游戏目录回了原版，**存档组也要跟着回去**：只回文件不回组的话，游戏里是原版、
                // 启动器却还停在上次那部战役的组上，下一次切换会把两份进度搅在一起。
                switch_saves(library, installation, slot_slug, None)?;
                let suffix = match rollback {
                    Ok(_) => String::new(),
                    Err(again) => {
                        format!("（回滚时再次出错：{again}；游戏目录中可能仍有个别文件未清理）")
                    }
                };
                return Err(activation_failure(&name, &error, &suffix));
            }
        }
    }
    if let Some(slot) = index.slots.get_mut(slot_slug) {
        slot.active = variant_id.map(str::to_owned);
    }
    library.save_index(&index)?;
    let keys = prepare_variant_hotkeys(library, installation, slot_slug, variant_id);
    if reuse_custom {
        keys?;
    } else {
        hotkeys::notify(&mut warnings, keys);
    }
    Ok(warnings)
}

/// 撤掉**一个** owner 已铺在游戏目录里的东西（独立模组同样适用）。
///
/// 与 `activate` 的区别：只撤指定的那一份，不动同槽位其它版本。删除单个版本时
/// 使用：先撤下该版本自身，不影响同槽位的其他版本。
///
/// 撤完若索引中的「启用」仍指向它、或该槽位已无其它版本，则一并清除，
/// 存档组回到原版，避免删除后存档仍留在该版本的存档组中造成串档。
pub fn remove_owner(
    library: &Library,
    installation: &Installation,
    owner: &Owner,
) -> Result<Vec<String>> {
    remove_owner_with(library, installation, owner, &mut AbortOnBusy)
}

/// 同 [`remove_owner`]，但由 `decision` 决定如何处理无法删除的文件。
pub fn remove_owner_with(
    library: &Library,
    installation: &Installation,
    owner: &Owner,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    let mut manifest = Manifest::load_migrating(library.root(), installation);
    let mut warnings = manifest.remove_with(library.root(), installation, owner, decision)?;

    // 独立模组：存档组与槽位的「启用」都不归它管
    let Owner::Campaign { slot, variant } = owner else {
        return Ok(warnings);
    };

    hotkeys::removed(library, installation, slot, variant, &mut warnings);
    let slot_still_installed = manifest
        .files
        .iter()
        .any(|item| matches!(&item.owner, Owner::Campaign { slot: other, .. } if other == slot));
    let points_at_removed = index_active(library, slot).as_deref() == Some(variant.as_str());
    if !points_at_removed && slot_still_installed {
        // 槽位里还装着别的版本，且「启用」并非刚删的这个 —— 保持不动
        return Ok(warnings);
    }

    let mut index = library.index();
    if let Some(entry) = index.slots.get_mut(slot) {
        entry.active = None;
    }
    library.save_index(&index)?;

    switch_saves(library, installation, slot, None)?;
    Ok(warnings)
}

/// 索引里某个槽位当前选中的版本（只读，给内部判断用）。
fn index_active(library: &Library, slot_slug: &str) -> Option<String> {
    library
        .index()
        .slots
        .get(slot_slug)
        .and_then(|entry| entry.active.clone())
}

/// 已安装的战役版本（槽位、版本 id），按安装清单计算。
///
/// **别拿 `index.slots[..].active` 当「装了没」**：它只记得最后选中的那一个。
/// 自制战役可以同时安装多部 —— 清单中有几条记录，就有几部位于游戏目录中。
pub fn enabled_variants(library: &Library, installation: &Installation) -> Vec<(String, String)> {
    installed_variants(&Manifest::load_migrating(library.root(), installation))
}

/// 判断指定版本当前是否已启用（按安装清单判定）。
///
/// 不以 `slot.active` 作为依据：该字段仅记录最后选中的版本，自制战役可同时启用多个
/// 版本，其余已启用版本会被误判为未启用。未找到游戏安装目录（无清单可读）时回退为
/// 索引中的选中项。
pub fn variant_enabled(
    library: &Library,
    installation: Option<&Installation>,
    slot_slug: &str,
    variant_id: &str,
) -> bool {
    match installation {
        Some(installation) => enabled_variants(library, installation)
            .into_iter()
            .any(|(slot, variant)| slot == slot_slug && variant == variant_id),
        None => index_active(library, slot_slug).as_deref() == Some(variant_id),
    }
}

fn installed_variants(manifest: &Manifest) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for file in &manifest.files {
        let Owner::Campaign { slot, variant } = &file.owner else {
            continue;
        };
        if seen.insert((slot, variant)) {
            out.push((slot.clone(), variant.clone()));
        }
    }
    out
}

/// **完整性检查**：上一次安装 / 启用的版本，其文件是否仍在游戏目录里。
///
/// 启动游戏前问一句。返回空 = 没问题；否则每条是**给人看的一句话**（哪一版缺几个文件，
/// 该去哪修）。只读，一个字节都不写。
///
/// 用于发现索引与界面仍标为「已启用」但文件已缺失的情况（游戏目录被清空、游戏重装、
/// 上次铺盘中途失败）。自动挂载只修 `Mods/`（见 [`sync_mods`]），地图落点不在其范围内，
/// 因此在此补一次**检测**。
pub fn incomplete_installation(library: &Library, installation: &Installation) -> Vec<String> {
    let index = library.index();

    // 要查的版本：**清单里装着的每一部**（真值），再加**槽位当前选中的那版**兜底
    // （安装清单已被清除、但索引仍记录上次启用的版本 —— 即「游戏重装过」的情形）。
    let mut wanted = enabled_variants(library, installation);
    for (slot, entry) in &index.slots {
        let Some(variant) = &entry.active else {
            continue;
        };
        if wanted
            .iter()
            .any(|(wanted_slot, wanted_variant)| wanted_slot == slot && wanted_variant == variant)
        {
            continue;
        }
        wanted.push((slot.clone(), variant.clone()));
    }

    let mut out = Vec::new();
    for (slot, variant_id) in wanted {
        let Ok(kind) = require_slot(&slot) else {
            continue;
        };
        let Some(variant) = index
            .slots
            .get(&slot)
            .and_then(|entry| entry.variants.iter().find(|item| item.id == variant_id))
        else {
            continue;
        };
        // 库里的内容都没了：不是「不完整」，是这一版整个没了 —— 交给启用那条路的报错
        if !library.slot_dir(&slot).join(&variant.id).is_dir() {
            continue;
        }
        let Ok(plan) = plan_for(library, &index, &slot, variant, &kind) else {
            continue;
        };
        let missing = plan
            .items
            .iter()
            .filter(|item| {
                !installation
                    .root
                    .join(item.target.replace('/', std::path::MAIN_SEPARATOR_STR))
                    .exists()
            })
            .count();
        if missing == 0 {
            continue;
        }
        out.push(format!(
            "「{}」在游戏目录中的文件不完整（缺少 {missing} 个），请在战役页重新启用",
            variant.name
        ));
    }

    out
}
/// **启动时自动挂载**：把已启用版本的模组铺回 `<游戏>/Mods/`。
///
/// 模组挂载由启动器负责，无需因游戏重装、`Mods` 被删除或上次未铺完而手动重新启用。
/// 返回值是提示（冲突、失败），不阻断启动。
///
/// 幂等：清单一致且文件齐全时跳过，不重复拷贝。只动 `Mods/`，
/// 地图落点与补丁由 `activate` 及补丁流程负责，这里不涉及。
pub fn sync_mods(library: &Library, installation: &Installation) -> Result<Vec<String>> {
    sync_mods_with(library, installation, &mut AbortOnBusy)
}

/// 同 [`sync_mods`]，但由 `decision` 决定如何处理无法删除的文件。
pub fn sync_mods_with(
    library: &Library,
    installation: &Installation,
    decision: &mut dyn BusyDecision,
) -> Result<Vec<String>> {
    let index = library.index();
    let mut manifest = Manifest::load_migrating(library.root(), installation);

    // 要保证挂载的版本：**以激活清单为准**（真的装着的那些）。
    // 清单里没有这个槽位时（游戏目录被整个清过），才退回「槽位当前选中的那版」；
    // 两个口径打架时以清单为准，否则会同时铺两版模组。
    let installed = installed_variants(&manifest);
    let installed_slots: Vec<&str> = installed.iter().map(|(slot, _)| slot.as_str()).collect();
    let mut wanted: Vec<(String, String)> = Vec::new();
    for (slot, entry) in &index.slots {
        if installed_slots.contains(&slot.as_str()) {
            continue;
        }
        if let Some(variant) = &entry.active {
            wanted.push((slot.clone(), variant.clone()));
        }
    }
    wanted.extend(installed);

    let mut warnings = Vec::new();
    for (slot, variant_id) in wanted {
        let Ok(kind) = require_slot(&slot) else {
            continue;
        };
        let Some(variant) = index
            .slots
            .get(&slot)
            .and_then(|entry| entry.variants.iter().find(|item| item.id == variant_id))
        else {
            continue;
        };
        // 库里的内容没了就没什么可铺的（activate 会给出更准确的报错）
        if !library.slot_dir(&slot).join(&variant.id).is_dir() {
            continue;
        }

        let plan = match composed_plan(library, &index, &slot, variant, &kind, "Mods/") {
            Ok(plan) => plan,
            Err(error) => {
                warnings.push(format!("「{}」的模组自动启用失败：{error}", variant.name));
                continue;
            }
        };

        // 自动挂载是**无人在场**的操作，不能悄悄抢别人的位置：
        // - 目标归另一个战役 / 一个独立模组：两边每次启动会互相 takeover + 重拷；
        // - 目标归谁都不知道、但盘上已经有一份：那是用户自己放的，动它要问人。
        // 两种情况都跳过并留一句提示；真要处理，走「模组」页或重新启用（那条路有预演）。
        let owners = manifest.owners_by_target();
        let blocked = plan.items.iter().find_map(|item| {
            match owners.get(item.target.as_str()).copied() {
                Some(owner) if *owner != plan.owner => Some(format!(
                    "「{}」的模组 {} 现归属{}，已跳过自动挂载",
                    variant.name,
                    item.target,
                    owner.label()
                )),
                Some(_) => None,
                None => {
                    let target = installation
                        .root
                        .join(item.target.replace('/', std::path::MAIN_SEPARATOR_STR));
                    // 盘上有一份不是我们放的就别抢：文件本身，或它所属模组的根目录
                    // （目录树形态的模组，包内是一堆文件，用户手动放的是整个目录）
                    let mod_root = crate::library::mod_key_of(&item.target)
                        .map(|found| installation.root.join("Mods").join(found.key));
                    let exists = target.exists() || mod_root.is_some_and(|path| path.exists());
                    exists.then(|| {
                        format!(
                            "「{}」的模组 {} 在游戏目录中已有非启动器安装的副本，已跳过自动挂载",
                            variant.name, item.target
                        )
                    })
                }
            }
        });
        if let Some(line) = blocked {
            warnings.push(line);
            continue;
        }

        if manifest.settled(installation, &plan, "Mods/") {
            continue;
        }
        match manifest.apply_scoped_with(library.root(), installation, &plan, "Mods/", decision) {
            Ok(found) => warnings.extend(found),
            Err(error) => warnings.push(format!("「{}」的模组自动启用失败：{error}", variant.name)),
        }
    }

    Ok(warnings)
}

/// 自动挂载只取 Mods/，手动启用和地图启动使用完整计划。
fn composed_plan(
    library: &Library,
    index: &LibraryIndex,
    slot_slug: &str,
    variant: &super::Variant,
    kind: &crate::campaign::CampaignType,
    scope: &str,
) -> Result<Plan> {
    let sub = variant
        .target_sub
        .as_deref()
        .or_else(|| kind.sub_directory());
    let composition = compose::compose_with_index(library, index, slot_slug, variant, sub)?;

    let mut plan = Plan::new(Owner::Campaign {
        slot: slot_slug.to_string(),
        variant: variant.id.clone(),
    });
    for item in composition.files {
        if item.target.starts_with(scope) {
            plan.items.push(super::Item {
                source: item.source,
                target: item.target,
                tree: item.tree,
            });
        }
    }
    Ok(plan)
}

/// 生成「启用这个版本」所需的铺盘计划。`activate` 与 `preview` 共用同一份，
/// 避免两处各写一遍导致「预演报覆盖 A、实际动了 B」。
pub(super) fn plan_for(
    library: &Library,
    index: &LibraryIndex,
    slot_slug: &str,
    variant: &super::Variant,
    kind: &crate::campaign::CampaignType,
) -> Result<Plan> {
    let plan = composed_plan(library, index, slot_slug, variant, kind, "")?;
    if plan.is_empty() {
        return Err(Error::PackageRejected(
            "该版本中没有可用的地图或模组".to_string(),
        ));
    }

    Ok(plan)
}

/// **预演**：不写盘，只说明「启用这个版本会把游戏目录改成什么样」。
///
/// 用户先看到将要改动的文件（新增 / 覆盖 / 接管 / 删除及其大小），再决定是否执行。
pub fn preview(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
) -> Result<super::Preview> {
    let kind = require_slot(slot_slug)?;
    let index = library.index();
    let variant = index
        .slots
        .get(slot_slug)
        .and_then(|slot| slot.variants.iter().find(|item| item.id == variant_id))
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_string()))?;

    let plan = plan_for(library, &index, slot_slug, variant, &kind)?;
    // 读取时并入旧格式清单，否则预演会漏报「接管」
    let manifest = Manifest::load_migrating(library.root(), installation);
    manifest.preview(installation, &plan)
}
/// 一条「本战役要写、但已经被另一个**已启用**的战役占着」的目标。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct ActiveConflict {
    /// 相对游戏根目录，`/` 分隔。
    pub target: String,
    /// 占着它的那个战役槽位。
    pub slot: String,
    /// 槽位显示名（界面直接念，不用自己再映射一遍）。
    pub slot_name: String,
    /// 那个战役当前启用的版本 id。
    pub variant: String,
    /// 版本显示名。
    pub variant_name: String,
}

/// 两个目标路径是不是同一个位置。
///
/// **按平台规则**：Windows 的文件系统不区分大小写（`Mods/Foo.SC2Mod` 与
/// `mods/foo.sc2mod` 是同一个位置），别的平台区分。只折 ASCII 大小写 ——
/// 地图 / 模组名都是 ASCII，非 ASCII 大小写在 Windows 上依赖区域设置，不值得为此加复杂度。
pub(crate) fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// 槽位的显示名；认不出来就退回 slug。
fn slot_label(slug: &str) -> String {
    crate::campaign::metadata::CampaignType::from_slug(slug)
        .map(|kind| kind.display_name())
        .unwrap_or_else(|| slug.to_string())
}

/// 某个槽位里某个版本的显示名；找不到就退回 id。
fn variant_label(index: &super::LibraryIndex, slot: &str, variant: &str) -> String {
    index
        .slots
        .get(slot)
        .and_then(|entry| entry.variants.iter().find(|item| item.id == variant))
        .map(|item| item.name.clone())
        .unwrap_or_else(|| variant.to_string())
}

/// **只读**：启用这个版本会覆盖哪些**别的已启用战役**的东西。
///
/// 判三件事（任一条出错都会造成假警告或真冲突被静默覆盖）：
/// 1. **只与已启用的比较** —— 数据源是安装清单（`installed.json`；`active.json` 格式
///    在读取时并入），即"确实已铺在游戏目录里的"。未启用的版本不占任何位置。
/// 2. **同一个战役自己上次留下的不算冲突** —— 换版本 / 重新启用同一版只是重铺自己的东西。
/// 3. 路径按**平台大小写规则**比较（见 [`same_path`]）。
///
/// 与 `preview` 共用 `plan_for` 与同一份清单，因此不会出现「预演报冲突、实际未冲突」。
/// 调用方（界面）必须在**写盘之前**调用 —— 本函数不写任何字节。
pub fn conflicts(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
) -> Result<Vec<ActiveConflict>> {
    let kind = require_slot(slot_slug)?;
    let index = library.index();
    let variant = index
        .slots
        .get(slot_slug)
        .and_then(|slot| slot.variants.iter().find(|item| item.id == variant_id))
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_string()))?;

    let plan = plan_for(library, &index, slot_slug, variant, &kind)?;
    let manifest = Manifest::load_migrating(library.root(), installation);

    let mut found: Vec<ActiveConflict> = Vec::new();
    for item in &plan.items {
        for installed in &manifest.files {
            // 独立模组不算"另一个战役"：它在模组页自己管启停
            let Owner::Campaign {
                slot,
                variant: owner_variant,
            } = &installed.owner
            else {
                continue;
            };
            // 自己这个版本上次留下的东西：重铺一遍而已。非自制战役换版本会清掉整个槽位，
            // 同槽位的记录也不算冲突；自制战役可多部共存，只有同一版本自己的记录才跳过。
            if slot == slot_slug && (!kind.is_custom() || owner_variant == variant_id) {
                continue;
            }
            if !same_path(&installed.target, &item.target) {
                continue;
            }
            found.push(ActiveConflict {
                target: item.target.clone(),
                slot: slot.clone(),
                slot_name: slot_label(slot),
                variant: owner_variant.clone(),
                variant_name: variant_label(&index, slot, owner_variant),
            });
        }
    }

    // 同一目标可能被多个 owner 记录，去重后按路径排序，保证界面显示顺序稳定
    found.sort();
    found.dedup();
    Ok(found)
}

/// 启用失败时的错误：权限错误必须保留 `[PERMISSION]` 前缀。
///
/// 界面依据该前缀决定是否提权重放；若统一包成 InstallRolledBack，前缀会被
/// 「x 安装失败…」覆盖，导致启用战役时无法弹出提权提示。
fn activation_failure(variant_name: &str, error: &Error, suffix: &str) -> Error {
    // 「文件被占用」要保留成可识别的类型：命令层据此询问用户继续还是取消
    if let Error::FileBusy { path, reason } = error {
        return Error::FileBusy {
            path: path.clone(),
            reason: format!("{reason}。本次安装已回滚到原版状态{suffix}"),
        };
    }

    let reason = error.to_string();
    let reason = reason.strip_prefix("[PERMISSION] ").unwrap_or(&reason);
    let message = format!("「{variant_name}」安装失败，已回滚到原版状态：{reason}{suffix}");
    if error.is_permission_denied() {
        Error::PermissionDenied(message)
    } else {
        Error::InstallRolledBack(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::library::install::{Manifest, Owner, Plan};
    use crate::sc2::{DiscoverySource, Installation};

    /// 造一个能通过校验的假游戏目录。
    fn fake_game(tmp: &std::path::Path) -> Installation {
        let game = tmp.join("game");
        std::fs::create_dir_all(&game).expect("建目录");
        crate::sc2::test_support::write_install_markers(&game);
        Installation::from_root(&game, DiscoverySource::Manual).expect("假安装")
    }

    #[test]
    fn enabled_variants_comes_from_the_manifest_not_the_selection() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let library = Library::new(tmp.path().join("data"));
        let installation = fake_game(tmp.path());
        let source = tmp.path().join("pkg.SC2Map");
        std::fs::write(&source, b"x").expect("写源文件");

        // 游戏目录里实际装了两部自制战役（清单两条）—— 槽位 `active` 只有一个，
        // 所以「装了没」只能看清单
        let mut manifest = Manifest::default();
        for variant in ["甲", "乙"] {
            let mut plan = Plan::new(Owner::Campaign {
                slot: "custom".to_string(),
                variant: variant.to_string(),
            });
            plan.push(
                source.clone(),
                format!("Maps/CustomCampaigns/{variant}/{variant}.SC2Map"),
            );
            manifest
                .apply(library.root(), &installation, &plan)
                .expect("装");
        }

        let mut enabled = enabled_variants(&library, &installation);
        enabled.sort();
        let mut expected = vec![
            ("custom".to_string(), "甲".to_string()),
            ("custom".to_string(), "乙".to_string()),
        ];
        expected.sort();
        assert_eq!(enabled, expected, "两部自制战役均已安装，应返回两条");

        // 撤掉一部 -> 只剩一条
        manifest
            .remove(
                library.root(),
                &installation,
                &Owner::Campaign {
                    slot: "custom".to_string(),
                    variant: "甲".to_string(),
                },
            )
            .expect("撤");
        assert_eq!(
            enabled_variants(&library, &installation),
            vec![("custom".to_string(), "乙".to_string())]
        );
    }

    /// 自制战役同时启用两个版本：槽位 `active` 仅记录最后选中的「乙」，「甲」同样应视为已启用。
    #[test]
    fn variant_enabled_accepts_every_enabled_custom_campaign() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let library = Library::new(tmp.path().join("data"));
        let installation = fake_game(tmp.path());
        let source = tmp.path().join("pkg.SC2Map");
        std::fs::write(&source, b"x").expect("写源文件");

        let mut manifest = Manifest::default();
        for variant in ["甲", "乙"] {
            let mut plan = Plan::new(Owner::Campaign {
                slot: "custom".to_string(),
                variant: variant.to_string(),
            });
            plan.push(
                source.clone(),
                format!("Maps/CustomCampaigns/{variant}/{variant}.SC2Map"),
            );
            manifest
                .apply(library.root(), &installation, &plan)
                .expect("装");
        }
        let mut index = LibraryIndex::default();
        index.slots.insert(
            "custom".to_string(),
            crate::library::CampaignSlot {
                active: Some("乙".to_string()),
                ..Default::default()
            },
        );
        library.save_index(&index).expect("写索引");

        assert!(variant_enabled(
            &library,
            Some(&installation),
            "custom",
            "甲"
        ));
        assert!(variant_enabled(
            &library,
            Some(&installation),
            "custom",
            "乙"
        ));
        assert!(!variant_enabled(
            &library,
            Some(&installation),
            "custom",
            "丙"
        ));
        assert!(!variant_enabled(&library, Some(&installation), "wol", "甲"));
        // 未找到安装目录（无清单可读）时回退为索引选中项
        assert!(variant_enabled(&library, None, "custom", "乙"));
        assert!(!variant_enabled(&library, None, "custom", "甲"));

        // 停用「乙」后「甲」仍为已启用，无需重新启用
        manifest
            .remove(
                library.root(),
                &installation,
                &Owner::Campaign {
                    slot: "custom".to_string(),
                    variant: "乙".to_string(),
                },
            )
            .expect("撤");
        assert!(variant_enabled(
            &library,
            Some(&installation),
            "custom",
            "甲"
        ));
        assert!(!variant_enabled(
            &library,
            Some(&installation),
            "custom",
            "乙"
        ));
    }

    #[test]
    fn activation_failure_keeps_permission_prefix() {
        let error = Error::PermissionDenied("数据根写不进去".to_string());
        let mapped = activation_failure("虫群之心", &error, "");
        assert!(mapped.is_permission_denied());
        let text = mapped.to_string();
        assert!(text.starts_with("[PERMISSION] "), "{text}");
        assert!(text.contains("已回滚到原版状态"), "{text}");

        let plain = Error::PackageRejected("包坏了".to_string());
        let mapped = activation_failure("虫群之心", &plain, "");
        assert!(!mapped.is_permission_denied());
        assert!(!mapped.to_string().starts_with("[PERMISSION]"));
    }
}
