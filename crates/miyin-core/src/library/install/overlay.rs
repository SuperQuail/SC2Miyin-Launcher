//! 只改动逐文件补丁绑定。组件、目录结构和原件备份都不变时，复用现有部署。
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use super::{Changes, Item, Manifest, Plan, resolve, source_key};
use crate::dev::patch_workspace::{IndexedFile, file_sha256};
use crate::error::{Error, Result};
use crate::library::activation::same_path;
use crate::library::incremental_patch::paths;
use crate::library::{Variant, cache::Cache};
use crate::sc2::Installation;

struct Edit {
    target: String,
    old: Option<PathBuf>,
    new: Option<PathBuf>,
    indexed: Option<IndexedFile>,
}

/// 已有 Maps / Mods 目录可能大小写不同。允许同一位置的不同拼写，拒绝重定向。
fn checked_target(installation: &Installation, game: &Path, name: &str) -> Result<PathBuf> {
    let expected = game.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
    let actual = resolve(installation, name)?;
    if !same_path(&expected.to_string_lossy(), &actual.to_string_lossy()) {
        return Err(Error::UnresolvablePath(expected));
    }
    Ok(actual)
}

/// 只在同一组件内替换、增删普通文件。目录变更仍走完整重铺流程并更新清单。
fn collect(old: &Item, new: &Item, edits: &mut Vec<Edit>) -> bool {
    if old.target != new.target || old.source != new.source {
        return false;
    }
    let Some(tree) = old.tree.as_ref().or(new.tree.as_ref()) else {
        return true;
    };
    if [old, new].iter().any(|item| {
        item.tree.as_ref().is_some_and(|tree| {
            tree.entries
                .values()
                .any(|m| m.dir && !m.source.starts_with(&item.source))
        })
    }) {
        return false;
    }
    let before = old
        .tree
        .as_ref()
        .map_or_else(|| tree.sources(Some(&old.source)), |t| t.sources(None));
    let after = new
        .tree
        .as_ref()
        .map_or_else(|| tree.sources(Some(&new.source)), |t| t.sources(None));
    for name in before
        .keys()
        .chain(after.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let left = before.get(name).copied();
        let right = after.get(name).copied();
        if left != right {
            edits.push(Edit {
                target: format!("{}/{name}", new.target),
                old: left.map(Path::to_path_buf),
                new: right.map(Path::to_path_buf),
                indexed: None,
            });
        }
    }
    true
}

impl Edit {
    fn check(
        &mut self,
        data: &Path,
        installation: &Installation,
        game: &Path,
        index: &BTreeMap<String, IndexedFile>,
    ) -> Result<()> {
        // 所有访问路径都取自本次合成。缓存中的路径只参与匹配，不能指定读写位置。
        paths::patch_target(&self.target)?;
        let target = checked_target(installation, game, &self.target)?;
        let parent = target
            .parent()
            .ok_or_else(|| Error::UnresolvablePath(target.clone()))?;
        let name = self.target.rsplit('/').next().unwrap_or_default();
        let (source, deployed) = match (&self.old, paths::lookup(parent, name, false)?) {
            (None, None) => return Ok(()),
            (Some(source), Some(deployed)) => (source, deployed),
            _ => {
                return Err(Error::PackageRejected(format!(
                    "游戏目录中的文件与预期不符：{}。请先检查并备份手动改动。",
                    self.target
                )));
            }
        };
        let modified = || {
            Error::PackageRejected(format!(
                "游戏文件已被修改：{}。请先检查并备份手动改动，再重新启用 Mod。",
                self.target
            ))
        };
        let meta =
            paths::metadata(source)?.ok_or_else(|| Error::UnresolvablePath(source.clone()))?;
        if !meta.is_file() || meta.len() != deployed.len() {
            return Err(modified());
        }
        // 只缓存库原件。游戏文件即使大小、修改时间相同也要重新计算 SHA-256。
        let actual = file_sha256(&target)?;
        let key = source_key(data, source);
        if index
            .get(&key)
            .is_some_and(|file| file.matches(&key, &meta) && file.sha256 == actual)
        {
            return Ok(());
        }
        // 指纹不符时从实物复核，可识别保留了旧时间戳的同名新版本。
        let fresh = IndexedFile::read(source, key)?;
        if fresh.sha256 != actual {
            return Err(modified());
        }
        self.indexed = Some(fresh);
        Ok(())
    }
}

impl Manifest {
    pub(super) fn refresh_overlay(
        &self,
        data: &Path,
        installation: &Installation,
        (old, variant): (&Plan, &Variant),
        new: &Plan,
        work: &Path,
        changes: &mut Changes<'_>,
    ) -> Result<bool> {
        let installed: HashMap<_, _> = self
            .files
            .iter()
            .filter(|f| f.owner == new.owner)
            .map(|f| (f.target.as_str(), f.source.as_deref()))
            .collect();
        if old.owner != new.owner
            || old.items.len() != new.items.len()
            || installed.len() != old.items.len()
        {
            return Ok(false);
        }
        let mut edits = Vec::new();
        for (before, after) in old.items.iter().zip(&new.items) {
            if installed.get(before.target.as_str()).copied().flatten()
                != Some(source_key(data, &before.source).as_str())
                || !collect(before, after, &mut edits)
            {
                return Ok(false);
            }
        }
        if edits.is_empty() {
            return Ok(true);
        }
        let game = work
            .parent()
            .ok_or_else(|| Error::UnresolvablePath(work.into()))?;
        // 每个版本只记录局部更新实际用到的库文件，不给整套地图计算指纹。
        let key = serde_json::to_vec(&(&old.owner, variant.imported_at, &variant.version))?;
        let cache = Cache::new(data, "overlay-files-v1", &key);
        let mut index = cache
            .read::<BTreeMap<String, IndexedFile>>()
            .unwrap_or_default();
        crate::platform::process_batch(&mut edits, |edit| {
            edit.check(data, installation, game, &index)
        })?;
        let mut copies = Vec::new();
        for (i, edit) in edits.iter().enumerate() {
            if let Some(source) = &edit.new {
                copies.push((source.clone(), work.join(i.to_string())));
            }
        }
        // 复制完成后再动在用文件。复用更新事务，后续写入或保存索引失败时按逆序还原。
        for batch in copies.chunks_mut(512) {
            crate::platform::copy_batch(batch)?;
        }
        for (i, edit) in edits.iter().enumerate() {
            let target = checked_target(installation, game, &edit.target)?;
            if edit.old.is_some() {
                changes.remove(&target)?;
            }
            if edit.new.is_some() {
                changes.transfer(&work.join(i.to_string()), &target)?;
            }
        }
        if edits.iter().any(|e| e.indexed.is_some()) {
            for entry in edits.into_iter().filter_map(|e| e.indexed) {
                index.insert(entry.source_path.clone(), entry);
            }
            // 缓存不是部署记录，写入失败时下次重新计算。
            let _ = cache.write(&index);
        }
        Ok(true)
    }
}
