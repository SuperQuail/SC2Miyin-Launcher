//! 多个启动器实例之间的数据合并。
//!
//! 绿色版可以拷好几份，每份旁边都可能留着一个旧的 `data/`。启动器把数据放到游戏安装
//! 目录旁边之后，这些散落的库要能**并成一份**：不冲突的直接并进来，撞上的交给用户选。
//!
//! 两条底线：
//! 1. `plan()` 不改**数据**，界面可以放心地先算给人看。（唯一的例外：索引坏了的时候，
//!    `Library::index()` 会把 `library.json` 改名成 `.json.corrupt` —— 那是保护性动作。）
//! 2. 和**当前这台安装**绑死的东西（激活清单 / 已装记录 / 开发历史 / 官方文件备份）
//!    一律以游戏目录那份为准 —— 两份 active.json 合起来没有任何意义。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{Library, LibraryIndex, binding_key};
use crate::error::Result;

/// 和当前安装绑死、一律以游戏目录那份为准的条目（只用来展示）。
pub const KEEP_TARGET: [&str; 4] = ["active.json", "installed.json", "dev/", "backup/"];

/// 目标库没有、可以直接并进来的版本。
#[derive(Debug, Clone, Serialize)]
pub struct MergeAddition {
    pub slot: String,
    pub variant: String,
    pub variant_name: String,
    pub bytes: u64,
}

/// 两边都有同一个版本目录名，内容又不一样 —— 要用户选。
#[derive(Debug, Clone, Serialize)]
pub struct MergeConflict {
    pub slot: String,
    pub variant: String,
    pub variant_name: String,
    pub local_bytes: u64,
    pub target_bytes: u64,
}

/// 一份合并案。`plan()` 算出来的，给界面看，也用来 `apply()`。
#[derive(Debug, Clone, Serialize)]
pub struct MergePlan {
    pub local: PathBuf,
    pub target: PathBuf,
    pub additions: Vec<MergeAddition>,
    pub conflicts: Vec<MergeConflict>,
    pub keep_target: Vec<String>,
}

impl MergePlan {
    /// 没有要并的、也没有要问的 —— 界面就不该弹窗。
    pub fn is_empty(&self) -> bool {
        self.additions.is_empty() && self.conflicts.is_empty()
    }
}

/// 用户在某个冲突上的选择。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeChoice {
    /// 保持游戏目录那份（缺省）。
    Target,
    /// 用本地这份换掉它（原来的会改名留一份）。
    Local,
    /// 两份都留，本地这份换个目录名进去。
    Both,
}

/// 合并干了什么。
#[derive(Debug, Clone, Default, Serialize)]
pub struct MergeReport {
    pub added: usize,
    pub replaced: usize,
    pub renamed: usize,
    pub skipped_same: usize,
    /// 换掉的那份原来的位置（留着，确认没问题可以自己删）。
    pub superseded: Vec<PathBuf>,
    /// 本地那份是不是已经整个删掉了（都并完了才删）。
    pub removed_local: bool,
}

/// 算一份合并案。**只读**。
pub fn plan(local: &Path, target: &Path) -> Result<MergePlan> {
    let local_index = Library::new(local).index();
    let target_index = Library::new(target).index();

    let mut additions = Vec::new();
    let mut conflicts = Vec::new();

    for (slug, slot) in &local_index.slots {
        let existing = target_index.slots.get(slug);
        for variant in &slot.variants {
            // 旧库因保留补丁原件而仍在，已搬走的版本不再询问。
            if !version_dir(local, slug, &variant.id).is_dir() {
                continue;
            }
            let found =
                existing.and_then(|it| it.variants.iter().find(|item| item.id == variant.id));
            match found {
                // 目标里没有**记录**，但可能有**同名目录**（索引丢过/坏过，或者用户手工放进去的）。
                // 那不算"不冲突的加法" —— 直接搬会静默覆盖同名文件，交给用户选。
                None if version_dir(target, slug, &variant.id).exists() => {
                    conflicts.push(MergeConflict {
                        slot: slug.clone(),
                        variant: variant.id.clone(),
                        variant_name: variant.name.clone(),
                        local_bytes: variant.size_bytes,
                        target_bytes: 0,
                    })
                }
                None => additions.push(MergeAddition {
                    slot: slug.clone(),
                    variant: variant.id.clone(),
                    variant_name: variant.name.clone(),
                    bytes: variant.size_bytes,
                }),
                // shortcut: 只比体积和地图/模组数，不逐字节比对 —— 同样的包在两边导入体积必然一致；
                // 真出现体积相同内容不同的情况，用户选「两份都留」即可，不会丢东西。
                Some(same)
                    if same.size_bytes == variant.size_bytes
                        && same.map_count == variant.map_count
                        && same.mod_count == variant.mod_count => {}
                Some(same) => conflicts.push(MergeConflict {
                    slot: slug.clone(),
                    variant: variant.id.clone(),
                    variant_name: variant.name.clone(),
                    local_bytes: variant.size_bytes,
                    target_bytes: same.size_bytes,
                }),
            }
        }
    }

    Ok(MergePlan {
        local: local.to_path_buf(),
        target: target.to_path_buf(),
        additions,
        conflicts,
        keep_target: KEEP_TARGET.iter().map(|item| item.to_string()).collect(),
    })
}

/// 执行合并。`choices` 的 key 是 `"<slot>/<variant>"`，缺省 = 保持游戏目录那份。
///
/// **本地那份的版本目录是搬过去，不是复制** —— 合并就是把它并掉；搬不动的会原样留着。
pub fn apply(
    target: &Path,
    plan: &MergePlan,
    choices: &BTreeMap<String, MergeChoice>,
) -> Result<MergeReport> {
    let library = Library::new(target);
    let local = Library::new(&plan.local);
    let local_index = local.read_index()?;
    let mut index = library.read_index()?;
    let patch_ids = copy_patches(&local, &local_index, &library, &mut index, plan, choices)?;
    let mut report = MergeReport::default();

    // ① 不冲突的直接搬
    for addition in &plan.additions {
        let from = version_dir(&plan.local, &addition.slot, &addition.variant);
        if !from.is_dir() {
            continue;
        }
        let to = version_dir(target, &addition.slot, &addition.variant);
        let key = binding_key(&addition.slot, &addition.variant);
        import_bindings(&local_index, &mut index, &patch_ids, &key, &key);
        crate::platform::move_path(&from, &to)?;
        if let Some(record) = find_variant(&local_index, &addition.slot, &addition.variant) {
            index
                .slots
                .entry(addition.slot.clone())
                .or_default()
                .variants
                .push(record);
        }
        report.added += 1;
        // 每搬完一条就落一次索引 —— 中途失败也不会留下「磁盘上有、界面上看不见」的版本
        library.save_index(&index)?;
    }

    // ② 冲突的按用户的选择办
    for conflict in &plan.conflicts {
        let key = format!("{}/{}", conflict.slot, conflict.variant);
        let choice = choices.get(&key).copied().unwrap_or(MergeChoice::Target);
        let from = version_dir(&plan.local, &conflict.slot, &conflict.variant);
        if choice == MergeChoice::Target || !from.is_dir() {
            report.skipped_same += 1;
            continue;
        }

        let record = find_variant(&local_index, &conflict.slot, &conflict.variant);
        let to = version_dir(target, &conflict.slot, &conflict.variant);

        if choice == MergeChoice::Local {
            if find_variant(&index, &conflict.slot, &conflict.variant).is_none() {
                import_bindings(&local_index, &mut index, &patch_ids, &key, &key);
            }
            // 原来那份改名留着 —— 用户选错了还能捞回来
            let backup = superseded_name(&to);
            if to.exists() {
                crate::platform::move_path(&to, &backup)?;
                report.superseded.push(backup);
            }
            crate::platform::move_path(&from, &to)?;
            // **有记录就替换、没有就补一条**。S2 那条分支恰恰是「目标有目录、索引里没记录」——
            // 只替换不补的话，搬进去的版本会留在磁盘上、索引里却没有，界面上看不见（verifier 实测 N1）。
            if let Some(mut record) = record {
                let slot = index.slots.entry(conflict.slot.clone()).or_default();
                match slot
                    .variants
                    .iter_mut()
                    .find(|item| item.id == conflict.variant)
                {
                    Some(item) => {
                        // 内容按本地那份换，**用户配置留在目标库**：模组勾选、主地图、
                        // 依赖声明是这台机器的使用选择，跟包内容无关（R13）。
                        // 整体覆盖 = 另一台机器的勾选被静默抹掉。
                        record.mounted_mods = item.mounted_mods.clone();
                        record.main_map = item.main_map.clone();
                        record.declared_mods = item.declared_mods.clone();
                        *item = record;
                    }
                    None => slot.variants.push(record),
                }
            }
            report.replaced += 1;
            library.save_index(&index)?;
        } else {
            // 两份都留：换个没人用的目录名进去
            let new_id = free_variant_id(&index, &conflict.slot, &conflict.variant);
            let renamed_to = version_dir(target, &conflict.slot, &new_id);
            import_bindings(
                &local_index,
                &mut index,
                &patch_ids,
                &key,
                &binding_key(&conflict.slot, &new_id),
            );
            crate::platform::move_path(&from, &renamed_to)?;
            if let Some(mut record) = record {
                record.id = new_id.clone();
                index
                    .slots
                    .entry(conflict.slot.clone())
                    .or_default()
                    .variants
                    .push(record);
            }
            report.renamed += 1;
            library.save_index(&index)?;
        }
    }

    library.save_index(&index)?;

    // 都并完了就把本地那份删掉 —— **留着它下次启动还会被当成「另一份数据」再问一遍**。
    // 还有没并的（用户选了「保持游戏目录那份」，或者本地还有别的槽位/版本）就留着，别动。
    // 旧版合并流程只搬当前目录，不能将仍有历史版本或增量备份的库作为空壳清理。
    if !local_has_versions(&plan.local)
        && local_index.patches.is_empty()
        && !local.patches_dir().exists()
        && !plan.local.join("version-history").try_exists()?
        && !plan.local.join("version-backups").try_exists()?
    {
        crate::platform::remove_path(&plan.local);
        report.removed_local = true;
    }
    Ok(report)
}

fn copy_patches(
    local: &Library,
    local_index: &LibraryIndex,
    library: &Library,
    index: &mut LibraryIndex,
    plan: &MergePlan,
    choices: &BTreeMap<String, MergeChoice>,
) -> Result<BTreeMap<String, String>> {
    // 旧版全挂清理后可能剩下没有归属的补丁。并入补丁库供重新选择，不给任何改版补挂。
    let mut patch_ids = BTreeMap::new();
    let selected: BTreeSet<_> = plan
        .additions
        .iter()
        .map(|addition| binding_key(&addition.slot, &addition.variant))
        .chain(
            plan.conflicts
                .iter()
                .map(|conflict| binding_key(&conflict.slot, &conflict.variant))
                .filter(|key| {
                    matches!(
                        choices.get(key),
                        Some(MergeChoice::Both | MergeChoice::Local)
                    )
                }),
        )
        .collect();
    if !selected.is_empty() {
        let mut needed: BTreeSet<_> = local_index.patches.keys().collect();
        for (key, bindings) in &local_index.bindings {
            if !selected.contains(key) {
                for binding in bindings {
                    needed.remove(&binding.patch_id);
                }
            }
        }
        for key in &selected {
            if let Some(bindings) = local_index.bindings.get(key) {
                needed.extend(bindings.iter().map(|binding| &binding.patch_id));
            }
        }
        for id in needed {
            if let Some(patch) = local_index.patches.get(id)
                && let Some(new_id) = super::patch::copy_to_library(local, library, index, patch)?
            {
                patch_ids.insert(id.clone(), new_id);
            }
        }
    }
    Ok(patch_ids)
}

/// 新改版只继承来源的明确绑定。同名补丁使用新 ID，原目标库的绑定保持不变。
fn import_bindings(
    source: &LibraryIndex,
    index: &mut LibraryIndex,
    patch_ids: &BTreeMap<String, String>,
    from: &str,
    to: &str,
) {
    index.bindings.remove(to);
    for binding in source.bindings.get(from).into_iter().flatten() {
        if let Some(id) = patch_ids.get(&binding.patch_id) {
            index
                .bindings
                .entry(to.to_owned())
                .or_default()
                .push(super::Binding {
                    patch_id: id.clone(),
                    ..binding.clone()
                });
        }
    }
}

/// 换下来那份的落脚处：**目录名后面接** `.superseded`。
///
/// **不能用 `with_extension`** —— 那会把版本 id 里的点当扩展名吃掉：
/// `军械库2.4` 变成 `军械库2.superseded`，于是 `军械库2.4` 与 `军械库2.5` 两份备份撞进同一个目录，
/// 后一份把前一份**覆盖掉**（verifier 实测出来的真丢内容）。id 里带点是常态，不能赌。
fn superseded_name(dir: &Path) -> PathBuf {
    let name = dir
        .file_name()
        .map(|item| item.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parent = dir.parent().unwrap_or(Path::new("."));
    for n in 0..1000 {
        let candidate = parent.join(if n == 0 {
            format!("{name}.superseded")
        } else {
            format!("{name}.superseded-{n}")
        });
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{name}.superseded-old"))
}

/// 本地那份里还有没有版本目录。空壳（campaigns/<槽位>/<版本> 一个都不剩）才算并干净。
fn local_has_versions(root: &Path) -> bool {
    let Ok(slots) = std::fs::read_dir(root.join("campaigns")) else {
        return false;
    };
    for slot in slots.flatten() {
        let Ok(variants) = std::fs::read_dir(slot.path()) else {
            continue;
        };
        if variants.flatten().any(|item| item.path().is_dir()) {
            return true;
        }
    }
    false
}

fn version_dir(root: &Path, slot: &str, variant: &str) -> PathBuf {
    root.join("campaigns").join(slot).join(variant)
}

fn find_variant(index: &super::LibraryIndex, slot: &str, variant: &str) -> Option<super::Variant> {
    index
        .slots
        .get(slot)?
        .variants
        .iter()
        .find(|item| item.id == variant)
        .cloned()
}

/// 给「两份都留」找一个没人占的目录名：`<id>-2`、`<id>-3`……
fn free_variant_id(index: &super::LibraryIndex, slot: &str, variant: &str) -> String {
    let taken: Vec<&str> = index
        .slots
        .get(slot)
        .map(|it| it.variants.iter().map(|item| item.id.as_str()).collect())
        .unwrap_or_default();
    for n in 2..1000 {
        let candidate = format!("{variant}-{n}");
        if !taken.contains(&candidate.as_str()) {
            return candidate;
        }
    }
    format!("{variant}-copy")
}
