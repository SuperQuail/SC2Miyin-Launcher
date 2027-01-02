//! 首次启用时先把互不重叠的新组件复制到同卷暂存区，整批只写一次清单。
//! 涉及覆盖、接管、更新或跳过占用文件时继续逐项备份、记账和恢复。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Manifest, Owner, Plan, resolve};
use crate::error::{Error, Result};
use crate::sc2::Installation;

pub(super) fn progress(done: usize, total: usize) {
    crate::progress::report(crate::progress::Snapshot {
        percent: None,
        files: done as u64,
        total_files: total as u64,
        bytes: 0,
        stage: crate::progress::Stage::InstallToGame,
    });
}

impl Manifest {
    pub(super) fn install_fresh(
        &mut self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
    ) -> Result<bool> {
        if !matches!(plan.owner, Owner::Campaign { .. }) || plan.items.len() < 2 {
            return Ok(false);
        }

        let mut targets = Vec::with_capacity(plan.items.len());
        let mut unique = HashSet::new();
        for item in &plan.items {
            let target = resolve(installation, &item.target)?;
            if self.owner_of(&item.target).is_some()
                || target.try_exists()?
                || !unique.insert(PathBuf::from(target.to_string_lossy().to_lowercase()))
            {
                return Ok(false);
            }
            targets.push(target);
        }
        if unique
            .iter()
            .any(|path| path.ancestors().skip(1).any(|p| unique.contains(p)))
        {
            return Ok(false);
        }

        // 有些安装允许写 Maps 却不允许在游戏根下建临时目录。
        let Ok(temp) = tempfile::Builder::new()
            .prefix(".miyin-copy-")
            .tempdir_in(&installation.root)
        else {
            return Ok(false);
        };
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        let mut dir_starts = Vec::with_capacity(plan.items.len());
        for (i, item) in plan.items.iter().enumerate() {
            progress(i, plan.items.len());
            dir_starts.push(dirs.len());
            let staged = temp.path().join(i.to_string());
            if item.tree.is_some() || item.source.is_dir() {
                let root = item.target.replace('\\', "/");
                dirs.push(root.clone());
                item.copy_tree(&staged, |relative| {
                    let name = relative.to_string_lossy().replace('\\', "/");
                    dirs.push(format!("{root}/{name}"));
                })?;
            } else {
                files.push((item.source.clone(), staged));
                if files.len() == 512 {
                    crate::platform::copy_batch(&mut files)?;
                    files.clear();
                }
            }
        }
        crate::platform::copy_batch(&mut files)?;

        // 复制耗时可能很长。有人在此期间放入文件，交回原流程备份它。
        for target in &targets {
            if target.try_exists()? {
                return Ok(false);
            }
        }
        for item in &plan.items {
            if let Err(error) = self.record_dirs(installation, &item.target, None) {
                self.prune_dirs(installation, "");
                return Err(error);
            }
        }
        let base = self.files.len();
        let parent_count = self.dirs.len();
        self.dirs.extend(dirs);
        self.files.extend(
            plan.items
                .iter()
                .map(|item| item.installed(data, &plan.owner, None)),
        );
        // 与逐项流程一样先持久化清单。失败时不能让撤装误删还没放进去的目标。
        if let Err(error) = self.save(data) {
            self.files.truncate(base);
            self.dirs.truncate(parent_count);
            self.prune_dirs(installation, "");
            return Err(error);
        }
        for (i, target) in targets.iter().enumerate() {
            let staged = temp.path().join(i.to_string());
            // 创建父目录后再解析一次，避免提交到复制期间被换掉的链接或挂载点。
            let result = resolve(installation, &plan.items[i].target).and_then(|actual| {
                if !crate::library::activation::same_path(
                    &actual.to_string_lossy(),
                    &target.to_string_lossy(),
                ) {
                    return Err(Error::UnresolvablePath(target.clone()));
                }
                place_new(&staged, &actual)
            });
            if let Err(error) = result {
                self.files.truncate(base + i);
                self.dirs.truncate(parent_count + dir_starts[i]);
                self.prune_dirs(installation, "");
                self.save(data)?;
                return Err(error);
            }
        }
        Ok(true)
    }
}

fn place_new(staged: &Path, target: &Path) -> Result<()> {
    if staged.is_dir() {
        if target.try_exists()? {
            return Err(Error::AlreadyExists(target.into()));
        }
        crate::platform::rename_locked_or_retry(staged, target)?;
    } else {
        tempfile::TempPath::try_from_path(staged)?
            .persist_noclobber(target)
            .map_err(|e| crate::platform::rename_error(e.error, staged))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Owner;
    use crate::sc2::DiscoverySource;
    use crate::sc2::test_support::{MARKER_ENTRIES, MARKER_FILE, MARKER_FILE_BODY};
    use std::fs;

    fn fixture() -> (tempfile::TempDir, Installation, Plan) {
        let root = tempfile::tempdir().unwrap();
        let game = root.path().join("game");
        fs::create_dir(&game).unwrap();
        crate::sc2::test_support::write_install_markers(&game);
        let installation = Installation::from_root(&game, DiscoverySource::Manual).unwrap();
        let mut plan = Plan::new(Owner::Campaign {
            slot: "wol".into(),
            variant: "new".into(),
        });
        let dir = root.path().join("mod");
        fs::create_dir_all(dir.join("Base/空目录")).unwrap();
        fs::write(dir.join("Base/xml"), b"unit").unwrap();
        plan.push(&dir, "Mods/测试.SC2Mod");
        for i in 0..16 {
            let map = root.path().join(format!("{i}.map"));
            fs::write(&map, [i]).unwrap();
            plan.push(map, format!("Maps/Campaign/{i}.SC2Map"));
        }
        (root, installation, plan)
    }

    #[test]
    fn fresh_campaign_keeps_its_tree_and_can_be_uninstalled() {
        let (root, game, plan) = fixture();
        let data = root.path().join("data");
        let mut manifest = Manifest::default();
        assert!(manifest.install_fresh(&data, &game, &plan).unwrap());
        let mut read = Manifest::load(&data);
        assert_eq!(read.of(&plan.owner).len(), 17);
        assert!(
            read.dirs
                .contains(&"Mods/测试.SC2Mod/Base/空目录".to_owned())
        );
        assert!(game.root.join("Mods/测试.SC2Mod/Base/空目录").is_dir());
        assert_eq!(
            fs::read(game.root.join("Mods/测试.SC2Mod/Base/xml")).unwrap(),
            b"unit"
        );
        fs::write(game.root.join("Maps/Campaign/0.SC2Map"), b"edit").unwrap();
        assert_eq!(fs::read(&plan.items[1].source).unwrap(), [0]);
        read.remove(&data, &game, &plan.owner).unwrap();
        assert!(!game.root.join("Maps").exists());
        assert!(!game.root.join("Mods").exists());
        assert!(Manifest::load(&data).files.is_empty());
    }

    #[test]
    fn failed_staging_leaves_no_published_files_or_claims() {
        let (root, game, mut plan) = fixture();
        let data = root.path().join("data");
        plan.items[7].source = root.path().join("missing");
        let mut manifest = Manifest::default();
        assert!(manifest.apply(&data, &game, &plan).is_err());
        assert!(manifest.files.is_empty());
        assert!(manifest.dirs.is_empty());
        assert!(!Manifest::path(&data).exists());
        assert_eq!(fs::read_dir(&game.root).unwrap().count(), MARKER_ENTRIES);
    }

    #[test]
    fn blocked_manifest_does_not_publish_or_claim_staged_files() {
        let (root, game, plan) = fixture();
        let data = root.path().join("data");
        fs::create_dir_all(Manifest::path(&data)).unwrap();
        let mut manifest = Manifest::default();
        assert!(manifest.apply(&data, &game, &plan).is_err());
        assert!(manifest.files.is_empty());
        assert!(manifest.dirs.is_empty());
        assert_eq!(fs::read_dir(&game.root).unwrap().count(), MARKER_ENTRIES);
        assert!(Manifest::path(&data).is_dir());
    }

    #[cfg(windows)]
    #[test]
    fn newly_created_parent_can_have_different_case() {
        let (root, game, mut plan) = fixture();
        plan.items[2].target = "maps/campaign/1.SC2Map".into();
        let mut manifest = Manifest::default();
        assert!(
            manifest
                .install_fresh(&root.path().join("data"), &game, &plan)
                .unwrap()
        );
        assert_eq!(
            fs::read(game.root.join("Maps/Campaign/1.SC2Map")).unwrap(),
            [1]
        );
    }

    #[test]
    fn a_file_created_during_copy_is_backed_up_and_restored() {
        let (root, game, plan) = fixture();
        let data = root.path().join("data");
        let mut manifest = Manifest::default();
        let path = game.root.join("Maps/Campaign/0.SC2Map");
        let created = path.clone();
        crate::progress::with_reporter(
            move |_| {
                if !created.exists() {
                    fs::create_dir_all(created.parent().unwrap()).unwrap();
                    fs::write(&created, b"original").unwrap();
                }
            },
            || manifest.apply(&data, &game, &plan),
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), [0]);
        manifest.remove(&data, &game, &plan.owner).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"original");
    }

    #[test]
    fn overlapping_or_existing_targets_do_not_use_a_fresh_batch() {
        let (root, game, mut plan) = fixture();
        let data = root.path().join("data");
        let mut manifest = Manifest::default();
        for target in [
            "mods/测试.SC2Mod",
            "Mods/测试.SC2Mod/Base/extra",
            MARKER_FILE,
        ] {
            plan.items[1].target = target.into();
            assert!(!manifest.install_fresh(&data, &game, &plan).unwrap());
        }
        let file = root.path().join("new");
        fs::write(&file, b"new").unwrap();
        let marker = game.root.join(MARKER_FILE);
        assert!(place_new(&file, &marker).is_err());
        assert_eq!(fs::read(marker).unwrap(), MARKER_FILE_BODY);
        assert!(manifest.files.is_empty());
    }
}
