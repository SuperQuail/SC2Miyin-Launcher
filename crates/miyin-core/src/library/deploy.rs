//! 部署前的快速冲突检查，以及清空游戏目录 `Maps` / `Mods`。
//!
//! 冲突检查只比较部署计划的**目标路径**与安装清单、磁盘上是否存在同名路径，
//! 不读取文件内容，也不遍历包内文件，供大包在部署前快速判定。

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::activation::plan_for;
use super::install::{Manifest, Owner, Plan};
use super::{Library, LibraryIndex, require_slot};
use crate::campaign::CampaignType;
use crate::error::{Error, Result};
use crate::sc2::Installation;

/// 一条阻断部署的冲突。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct DeployConflict {
    /// 相对游戏根目录，`/` 分隔。
    pub target: String,
    pub kind: DeployConflictKind,
    /// 占用该位置的已启用 Mod / 战役名称（仅 `other_mod`）。
    pub owner: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeployConflictKind {
    /// 目标已被另一个已启用的 Mod 或战役安装。
    OtherMod,
    /// 目标位置已有不属于启动器安装记录的文件或目录。
    Unmanaged,
}

/// 清空 `Maps` / `Mods` 的方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearMode {
    /// 移入系统回收站。
    Recycle,
    /// 直接删除。
    Delete,
}

impl ClearMode {
    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "recycle" => Ok(Self::Recycle),
            "delete" => Ok(Self::Delete),
            _ => Err(Error::PackageRejected("清空方式无效。".into())),
        }
    }
}

fn normalize(path: &str) -> String {
    if cfg!(windows) {
        path.to_ascii_lowercase()
    } else {
        path.to_string()
    }
}

fn slot_label(slug: &str) -> String {
    CampaignType::from_slug(slug)
        .map(|kind| kind.display_name())
        .unwrap_or_else(|| slug.to_string())
}

fn owner_name(owner: &Owner, index: &LibraryIndex) -> String {
    match owner {
        Owner::Campaign { slot, variant } => {
            let variant_name = index
                .slots
                .get(slot)
                .and_then(|entry| entry.variants.iter().find(|item| item.id == *variant))
                .map(|item| item.name.clone())
                .unwrap_or_else(|| variant.clone());
            format!("{} · {}", slot_label(slot), variant_name)
        }
        Owner::Mod { id } => format!("独立模组 {id}"),
    }
}

/// 同一槽位的不同版本在非自制战役里互斥（激活时会清掉整个槽位），不算冲突；
/// 自制战役可以多部共存，只有同一版本自己重铺才算自己的。
fn same_owner_or_slot_replaced(owner: &Owner, plan: &Plan, kind: &CampaignType) -> bool {
    if *owner == plan.owner {
        return true;
    }
    match owner {
        Owner::Campaign { slot, .. } => match &plan.owner {
            Owner::Campaign {
                slot: planned_slot, ..
            } => slot == planned_slot && !kind.is_custom(),
            _ => false,
        },
        Owner::Mod { .. } => false,
    }
}

/// 快速检查部署该版本会遇到的冲突：目标已被其他已启用 Mod 占用，或目标位置已有
/// 未托管文件。只做路径比较与 `exists` 查询，不读取文件内容。
pub fn deployment_conflicts(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
) -> Result<Vec<DeployConflict>> {
    let kind = require_slot(slot_slug)?;
    let index = library.index();
    let variant = index
        .slots
        .get(slot_slug)
        .and_then(|slot| slot.variants.iter().find(|item| item.id == variant_id))
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_string()))?;
    let plan = plan_for(library, &index, slot_slug, variant, &kind)?;
    deployment_conflicts_for_plan(library, &index, installation, &plan, &kind)
}

pub(crate) fn deployment_conflicts_for_plan(
    library: &Library,
    index: &LibraryIndex,
    installation: &Installation,
    plan: &Plan,
    kind: &CampaignType,
) -> Result<Vec<DeployConflict>> {
    Ok(scan_plan(library, index, installation, plan, kind)?.0)
}

fn scan_plan(
    library: &Library,
    index: &LibraryIndex,
    installation: &Installation,
    plan: &Plan,
    kind: &CampaignType,
) -> Result<(Vec<DeployConflict>, Vec<Owner>)> {
    let manifest = Manifest::load_migrating(library.root(), installation);
    let mut owners: HashMap<String, Vec<&Owner>> = HashMap::new();
    for file in &manifest.files {
        owners
            .entry(normalize(&file.target))
            .or_default()
            .push(&file.owner);
    }

    let mut conflicts: Vec<DeployConflict> = Vec::new();
    let mut conflicting_owners: Vec<Owner> = Vec::new();
    for item in &plan.items {
        let key = normalize(&item.target);
        let records = owners.get(&key);
        let mut other = None;
        if let Some(records) = records {
            for owner in records {
                if same_owner_or_slot_replaced(owner, plan, kind) {
                    continue;
                }
                if other.is_none() {
                    other = Some(owner_name(owner, index));
                }
                if !conflicting_owners.contains(*owner) {
                    conflicting_owners.push((*owner).clone());
                }
            }
        }
        if let Some(owner) = other {
            conflicts.push(DeployConflict {
                target: item.target.clone(),
                kind: DeployConflictKind::OtherMod,
                owner: Some(owner),
            });
            continue;
        }
        if records.is_some() {
            continue;
        }
        let path = installation
            .root
            .join(item.target.replace('/', std::path::MAIN_SEPARATOR_STR));
        if path.try_exists()? {
            conflicts.push(DeployConflict {
                target: item.target.clone(),
                kind: DeployConflictKind::Unmanaged,
                owner: None,
            });
        }
    }
    conflicts.sort();
    conflicts.dedup();
    Ok((conflicts, conflicting_owners))
}

/// 停用与本次部署目标冲突的已启用 Mod：只撤下托管 Mod 的文件并保留其内容，
/// 供用户之后重新启用；存在未托管文件时拒绝处理，交给清空 Maps / Mods 的流程。
pub fn disable_conflicting_mods(
    library: &Library,
    installation: &Installation,
    slot_slug: &str,
    variant_id: &str,
    decision: &mut dyn super::install::BusyDecision,
) -> Result<Vec<String>> {
    let kind = require_slot(slot_slug)?;
    let index = library.index();
    let variant = index
        .slots
        .get(slot_slug)
        .and_then(|slot| slot.variants.iter().find(|item| item.id == variant_id))
        .ok_or_else(|| Error::CampaignNotFound(variant_id.to_string()))?;
    let plan = plan_for(library, &index, slot_slug, variant, &kind)?;
    let (conflicts, owners) = scan_plan(library, &index, installation, &plan, &kind)?;
    if conflicts
        .iter()
        .any(|item| item.kind == DeployConflictKind::Unmanaged)
    {
        return Err(Error::PackageRejected(
            "存在未托管文件，无法仅通过停用 Mod 处理。".into(),
        ));
    }
    let mut warnings = Vec::new();
    for owner in owners {
        if let Owner::Mod { id } = &owner {
            super::mods::set_enabled(library.root(), id, false)?;
        }
        warnings.extend(super::activation::remove_owner_with(
            library,
            installation,
            &owner,
            decision,
        )?);
    }
    Ok(warnings)
}

fn under_maps_or_mods(target: &str) -> bool {
    let first = target
        .replace('\\', "/")
        .split('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    first == "maps" || first == "mods"
}

/// 清空游戏目录 `Maps` 与 `Mods` 的内容（保留两个文件夹本身），并移除安装清单中
/// 落在其下的记录、清掉各槽位的启用标记。`Recycle` 移入系统回收站，`Delete` 直接删除。
pub fn clear_maps_and_mods(
    library: &Library,
    installation: &Installation,
    mode: ClearMode,
) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    for folder in ["Maps", "Mods"] {
        let dir = installation.root.join(folder);
        match std::fs::symlink_metadata(&dir) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                return Err(Error::PackageRejected(format!(
                    "游戏目录中的 {folder} 不是文件夹，无法清空。"
                )));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            match mode {
                ClearMode::Recycle => crate::platform::recycle_path(&path)?,
                ClearMode::Delete => remove_permanently(&path)?,
            }
        }
    }

    let mut manifest = Manifest::load_migrating(library.root(), installation);
    manifest
        .files
        .retain(|item| !under_maps_or_mods(&item.target));
    manifest.dirs.retain(|dir| !under_maps_or_mods(dir));
    manifest.save(library.root())?;

    let mut index = library.index();
    let mut changed = false;
    for slot in index.slots.values_mut() {
        if slot.active.is_some() {
            slot.active = None;
            changed = true;
        }
    }
    if changed {
        library.save_index(&index)?;
    }
    warnings.push("已清空游戏目录的 Maps 与 Mods 文件夹。".to_string());
    Ok(warnings)
}

fn remove_permanently(path: &Path) -> Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if meta.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
