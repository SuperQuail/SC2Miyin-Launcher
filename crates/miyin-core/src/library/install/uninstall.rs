//! 从游戏目录里撤东西：删掉我们放的、还原被挪走的官方文件。
//!
//! 从 `install.rs` 拆出来的 —— `Manifest` 只管记账，真正动磁盘的就这两步。

use std::collections::HashSet;
use std::path::Path;

#[cfg(windows)]
mod tree;

use crate::error::{Error, Result};
use crate::safety;

use super::{
    AbortOnBusy, BusyDecision, Changes, Installed, Manifest, Owner, busy_reason, resolve, skipped,
};
use crate::sc2::Installation;

/// 删掉一份我们放的东西（文件或目录）；**删不掉就把路径报出来**。
///
/// 「目标不在了」不算失败（并发撤销 / 上一轮已经删过）；只要它还在盘上，
/// 就是真的没删掉 —— 这时候静默返回会让清单与磁盘永久分叉（R5）。
pub(super) fn remove_installed(path: &Path) -> Result<()> {
    let removed = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => remove_tree(path),
        Ok(_) => std::fs::remove_file(path),
        // 父路径被换成了同名文件时，各平台的报错不同；目标本身不可能存在。
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(());
        }
        Err(error) => Err(error),
    };

    match removed {
        Ok(()) => Ok(()),
        Err(_) if matches!(path.try_exists(), Ok(false)) => Ok(()),
        Err(error)
            if crate::error::is_busy_io(&error)
                || crate::platform::denied_is_lock(&error, path) =>
        {
            Err(Error::FileBusy {
                path: path.to_path_buf(),
                reason: "文件正被其他程序占用".to_string(),
            })
        }
        Err(error) => Err(Error::Io(std::io::Error::other(format!(
            "无法删除文件「{}」：{error}",
            path.display()
        )))),
    }
}

/// 调用方已解析并验证过清单中的组件路径。只在这一棵组件内并发，返回前收完所有任务。
fn remove_tree(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    tree::remove_files(path)?;
    std::fs::remove_dir_all(path)
}

/// 把被挪走的官方文件还原回原位。
///
/// relative 是从清单里读出来的 —— **清单文件是可以被手改的**，所以这里
/// 和白名单路径一样要过 safety::ensure_within，否则一条
/// "backup": "../../../Windows/x" 就能把任意文件搬进游戏目录。
pub(super) fn restore_backup(
    data: &Path,
    target: &Path,
    relative: Option<&str>,
    changes: &mut Changes<'_>,
) -> Result<()> {
    let Some(relative) = relative else {
        return Ok(());
    };

    let root = Manifest::backup_root(data);
    let backup = safety::ensure_within(&root, &root.join(relative))?;
    if !backup.try_exists()? {
        if changes.recording() {
            return Err(Error::ManifestMismatch(format!(
                "缺少原件备份，请检查 {}",
                backup.display()
            )));
        }
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    changes.transfer(&backup, target)?;
    Ok(())
}

impl Manifest {
    /// 成功撤下的组件，其内部目录已经一起撤走。不要再逐层解析不存在的路径，
    /// 也不要尝试清理刚从备份还原的原件。共享父目录仍逐个校验，只删空目录。
    fn prune_after_removal(
        &mut self,
        installation: &Installation,
        scope: &str,
        removed: &HashSet<&Path>,
    ) -> bool {
        let before = self.dirs.len();
        self.dirs.retain(|dir| {
            !dir.starts_with(scope) || !Path::new(dir).ancestors().any(|p| removed.contains(p))
        });
        self.prune_dirs(installation, scope) || before != self.dirs.len()
    }

    /// 让出**一个**目标路径：删掉我们放的，还原被挪走的官方文件。
    ///
    /// 与 remove 的区别：只动这一条，其余仍然归原 owner —— 目标撞车时
    /// 把别人的整套文件都撤掉，会留下「库里写着启用中、游戏目录已经空了」。
    ///
    /// `Ok(true)` = 已经让出；`Ok(false)` = 文件被占用且 `decision` 选择跳过
    /// （记录保留、文件未动）；`Err` = 停下。
    pub(super) fn release_with(
        &mut self,
        data: &Path,
        installation: &Installation,
        owner: &Owner,
        target: &str,
        decision: &mut dyn BusyDecision,
        changes: &mut Changes<'_>,
    ) -> Result<bool> {
        let Some(entry) = self
            .files
            .iter()
            .find(|item| &item.owner == owner && item.target == target)
            .cloned()
        else {
            return Ok(true);
        };

        // 先销账再动磁盘，理由同 remove
        self.files
            .retain(|item| !(&item.owner == owner && item.target == target));
        self.save(data)?;

        let path = match resolve(installation, target) {
            Ok(path) => path,
            Err(error) => {
                self.files.push(entry);
                self.save(data)?;
                return Err(error);
            }
        };
        let done = changes
            .remove(&path)
            .and_then(|()| restore_backup(data, &path, entry.backup.as_deref(), changes));
        match done {
            Ok(()) => {
                // 让出后父目录可能空了；只收我们建过且确实空了的
                if self.prune_after_removal(installation, "", &HashSet::from([Path::new(target)])) {
                    self.save(data)?;
                }
                Ok(true)
            }
            Err(error @ Error::FileBusy { .. }) => {
                // 文件仍在盘上：记录放回去。选「继续」时本次不写这个位置；
                // 选「取消」时把错误原样交回去（命令层据此说明是用户取消的）。
                self.files.push(entry);
                self.save(data)?;
                if decision.on_busy(&path, &busy_reason(&error)) {
                    Ok(false)
                } else {
                    Err(error)
                }
            }
            Err(error) => {
                // 没让成：这条账放回去，否则盘上那份会变成没人认领的孤儿
                self.files.push(entry);
                self.save(data)?;
                Err(error)
            }
        }
    }

    /// **撤掉某个 owner 装的东西**：删掉我们放的，还原被挪走的官方文件。
    ///
    /// 只动清单里记过的文件 —— 绝不递归删官方目录。
    ///
    /// 删不掉的文件一律停下（[`AbortOnBusy`]）；要询问用户请走
    /// [`remove_with`](Self::remove_with)。
    pub fn remove(
        &mut self,
        data: &Path,
        installation: &Installation,
        owner: &Owner,
    ) -> Result<Vec<String>> {
        self.remove_with(data, installation, owner, &mut AbortOnBusy)
    }

    /// 同 [`remove`](Self::remove)，但把「删不掉的文件怎么办」交给 `decision`。
    ///
    /// 返回的提示包含「因被占用而跳过」的文件。
    pub fn remove_with(
        &mut self,
        data: &Path,
        installation: &Installation,
        owner: &Owner,
        decision: &mut dyn BusyDecision,
    ) -> Result<Vec<String>> {
        self.remove_scoped_with(
            data,
            installation,
            owner,
            "",
            decision,
            &mut Changes::default(),
        )
    }

    /// 撤掉某个 owner 在 `scope` 前缀内的东西；scope 之外原样留着。
    pub(super) fn remove_scoped_with(
        &mut self,
        data: &Path,
        installation: &Installation,
        owner: &Owner,
        scope: &str,
        decision: &mut dyn BusyDecision,
        changes: &mut Changes<'_>,
    ) -> Result<Vec<String>> {
        let leaving: Vec<Installed> = self
            .files
            .iter()
            .filter(|item| &item.owner == owner && item.target.starts_with(scope))
            .cloned()
            .collect();
        if leaving.is_empty() {
            return Ok(Vec::new());
        }

        // **先销账再动磁盘**：失败时把没做完的那几条放回清单（见下），账面在成功前
        // 不会比磁盘空；反过来（先动磁盘后销账）失败一次，重试会把刚还原的官方文件删掉
        self.files
            .retain(|item| !(&item.owner == owner && item.target.starts_with(scope)));
        self.save(data)?;

        let mut warnings = Vec::new();
        let mut removed = HashSet::new();
        for (position, item) in leaving.iter().enumerate() {
            let target = match resolve(installation, &item.target) {
                Ok(target) => target,
                Err(error) => {
                    self.files.extend(leaving[position..].iter().cloned());
                    self.save(data)?;
                    return Err(error);
                }
            };
            let done = changes
                .remove(&target)
                .and_then(|()| restore_backup(data, &target, item.backup.as_deref(), changes));

            match done {
                Ok(()) => {
                    removed.insert(Path::new(&item.target));
                }
                Err(error @ Error::FileBusy { .. }) => {
                    if decision.on_busy(&target, &busy_reason(&error)) {
                        // 文件仍在盘上，记录也留着 —— 下次重试还能认领它
                        warnings.push(skipped("删除", &item.target));
                        self.files.push(item.clone());
                    } else {
                        // 没做完的这几条还在盘上：把账放回去；已收掉的不放回，
                        // 否则下一次重试会删掉刚还原好的官方文件。
                        self.files.extend(leaving[position..].iter().cloned());
                        self.save(data)?;
                        return Err(error);
                    }
                }
                Err(error) => {
                    self.files.extend(leaving[position..].iter().cloned());
                    self.save(data)?;
                    return Err(error);
                }
            }
        }
        // 我们建的目录现在空了就收掉：游戏会把空模组目录当成坏包
        let pruned = self.prune_after_removal(installation, scope, &removed);
        if pruned || !warnings.is_empty() {
            self.save(data)?;
        }

        // 备份区里这个 owner 的目录空了就收掉（scope 外 / 被跳过的记录还在时不能收）
        if !changes.recording() && self.of(owner).is_empty() {
            let dir = Self::backup_root(data).join(owner.key());
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }

        Ok(warnings)
    }
}
