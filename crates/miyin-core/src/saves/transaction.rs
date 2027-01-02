//! 同卷暂存，全部文件准备好后才替换。状态写入失败时也按逆序撤销。
use super::games::{PendingGames, SaveStamp};
use super::roots::{FileRef, SavesRoots};
use crate::error::{Error, Result};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fs,
    path::{Path, PathBuf},
};

// Windows 提权助手和桌面进程都可能切组。独占句柄随进程退出自动释放。
#[cfg(windows)]
pub(super) fn lock(root: &Path) -> Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::create_dir_all(root)?;
    let path = root.join("saves.lock");
    check(&path)?;
    let mut options = fs::File::options();
    options
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0);
    for _ in 0..100 {
        match options.open(&path) {
            Ok(file) => return Ok(file),
            Err(e) if e.raw_os_error() == Some(32) => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::PackageRejected("存档正在处理中，请稍后重试".into()))
}

#[cfg(not(windows))]
pub(super) fn lock(_root: &Path) -> Result<std::sync::MutexGuard<'static, ()>> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .map_err(|_| Error::PackageRejected("存档处理异常，请重启弥音".into()))
}

pub(super) fn check(path: &Path) -> Result<()> {
    metadata(path).map(|_| ())
}

pub(super) fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    validate(path, &meta)?;
    Ok(Some(meta))
}

/// Windows 的目录枚举已包含文件属性，用同一份信息检查链接并读取大小和时间。
pub(super) fn entry_metadata(entry: &walkdir::DirEntry) -> Result<fs::Metadata> {
    let meta = entry.metadata().map_err(std::io::Error::from)?;
    validate(entry.path(), &meta)?;
    Ok(meta)
}

fn validate(path: &Path, meta: &fs::Metadata) -> Result<()> {
    #[cfg(windows)]
    let linked = std::os::windows::fs::MetadataExt::file_attributes(meta) & 0x400 != 0;
    #[cfg(not(windows))]
    let linked = meta.is_symlink();
    // macOS 根目录下的系统链接（见 is_system_symlink）：既不算链接，也不算特殊文件
    #[cfg(not(windows))]
    if is_system_symlink(path) {
        return Ok(());
    }
    if linked || !(meta.is_dir() || meta.is_file()) {
        return Err(Error::PackageRejected(format!(
            "存档路径包含链接或特殊文件：{}",
            path.display()
        )));
    }
    Ok(())
}

/// macOS 根目录下的 `/var`、`/tmp`、`/etc` 本身就是指向 `/private/…` 的符号链接。
/// 根目录只读，这类链接只能由系统放置、用户权限下改不了，不是包能造出来的东西，
/// 所以不算威胁；其余位置的链接照旧拒绝。
#[cfg(not(windows))]
fn is_system_symlink(path: &Path) -> bool {
    path.parent() == Some(Path::new("/"))
}

enum Action {
    Directory,
    NewDirectory,
    File,
    InstallGame(SaveStamp),
    RemoveGame(SaveStamp),
}

struct Change {
    target: PathBuf,
    old: PathBuf,
    action: Action,
    parked: bool,
    installed: bool,
}

impl Change {
    fn replace(&mut self) -> Result<()> {
        if matches!(self.action, Action::RemoveGame(_)) || self.target.try_exists()? {
            // 同名的旧存档应已由前面的移出操作暂存，不能覆盖后来出现的文件。
            if matches!(self.action, Action::InstallGame(_) | Action::NewDirectory) {
                return Err(Error::AlreadyExists(self.target.clone()));
            }
            crate::platform::rename_locked_or_retry(&self.target, &self.old)?;
            self.parked = true;
        }
        if let Action::RemoveGame(expected) = self.action {
            // 复核清单后仍可能发生写入。检查实际移出的文件，发现变化就整笔撤销。
            if !expected.matches(&self.old)? {
                return Err(Error::PackageRejected(format!(
                    "存档在切换期间发生变化，请退出游戏并等待同步完成后重试：{}",
                    self.target.display()
                )));
            }
        } else {
            // 待写入的文件丢失必须回滚，不能把它当作删除操作。
            crate::platform::rename_locked_or_retry(&self.old.with_extension("new"), &self.target)?;
            self.installed = true;
        }
        Ok(())
    }

    fn undo(&self) -> Result<()> {
        if self.installed {
            if let Action::InstallGame(expected) = self.action
                && !expected.matches(&self.target)?
            {
                return Err(Error::PackageRejected(
                    "恢复后的存档已被改写，已保留现场".into(),
                ));
            }
            crate::platform::rename_locked_or_retry(&self.target, &self.old.with_extension("new"))?;
        }
        if self.parked {
            if self.target.try_exists()? {
                return Err(Error::AlreadyExists(self.target.clone()));
            }
            crate::platform::rename_locked_or_retry(&self.old, &self.target)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Transaction {
    staging: BTreeMap<PathBuf, tempfile::TempDir>,
    changes: Vec<Change>,
    pub(super) games: Option<PendingGames>,
    banks: Option<(SavesRoots, Vec<(PathBuf, SaveStamp)>)>,
}

impl Transaction {
    /// 复制大量游戏存档时，云同步仍可能增删或更新 Banks。
    pub(super) fn track_banks(&mut self, roots: &SavesRoots, files: &[FileRef]) -> Result<()> {
        let mut expected = Vec::with_capacity(files.len());
        for (_, path, _) in files {
            expected.push((path.clone(), SaveStamp::read(&path.symlink_metadata()?)?));
        }
        self.banks = Some((roots.clone(), expected));
        Ok(())
    }

    fn stage(&mut self, target: &Path, action: Action, beside: &Path) -> Result<PathBuf> {
        for part in target
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
        {
            check(part)?;
        }
        if metadata(target)?.is_some_and(|meta| {
            meta.is_dir() != matches!(action, Action::Directory | Action::NewDirectory)
        }) {
            return Err(Error::PackageRejected(format!(
                "存档路径类型不符：{}",
                target.display()
            )));
        }
        let parent = beside
            .parent()
            .ok_or_else(|| Error::PackageRejected("无效存档位置".into()))?;
        // 同一父目录只建一个暂存区。按操作编号区分同名存档的移出与恢复。
        let temp = match self.staging.entry(parent.to_owned()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                fs::create_dir_all(parent)?;
                entry.insert(
                    tempfile::Builder::new()
                        .prefix(".miyin-")
                        .tempdir_in(parent)?,
                )
            }
        };
        let old = temp.path().join(format!("{}.old", self.changes.len()));
        let new = old.with_extension("new");
        self.changes.push(Change {
            target: target.to_owned(),
            old,
            action,
            parked: false,
            installed: false,
        });
        Ok(new)
    }

    /// 同一组的两份清单都按相对路径排序。只有一项变化时只替换该文件，
    /// 多项变化仍整组替换，避免分多步提交同一组。
    pub(super) fn update_banks(
        &mut self,
        dir: &Path,
        files: &[FileRef],
        previous: &[FileRef],
    ) -> Result<()> {
        if files.len() != previous.len() || files.iter().zip(previous).any(|(a, b)| a.0 != b.0) {
            return self.directory(dir, files);
        }
        let mut changed = None;
        for ((_, source, size), (_, target, old_size)) in files.iter().zip(previous) {
            if size == old_size && crate::platform::same_file_contents(source, target)? {
                continue;
            }
            if changed.is_some() {
                return self.directory(dir, files);
            }
            changed = Some((source, target, *size));
        }
        if let Some((source, target, size)) = changed {
            // 暂存目录留在组外，避免备份枚举把恢复文件当成进度。
            let new = self.stage(target, Action::File, dir)?;
            copy(source, &new, size)?;
        }
        Ok(())
    }

    pub(super) fn directory(&mut self, target: &Path, files: &[FileRef]) -> Result<()> {
        self.stage_directory(target, files, Action::Directory)
    }

    pub(super) fn new_directory(&mut self, target: &Path, files: &[FileRef]) -> Result<()> {
        self.stage_directory(target, files, Action::NewDirectory)
    }

    fn stage_directory(&mut self, target: &Path, files: &[FileRef], action: Action) -> Result<()> {
        let new = self.stage(target, action, target)?;
        fs::create_dir(&new)?;
        let mut parent = new.clone();
        for (rel, source, size) in files {
            if rel
                .split('/')
                .any(|part| part.is_empty() || matches!(part, "." | "..") || part.contains(':'))
            {
                return Err(Error::PackageRejected(format!("存档相对路径无效：{rel}")));
            }
            let dest = new.join(rel);
            if let Some(dir) = dest.parent()
                && dir != parent
            {
                fs::create_dir_all(dir)?;
                parent = dir.to_owned();
            }
            if dest.try_exists()? {
                return Err(Error::AlreadyExists(dest));
            }
            copy(source, &dest, *size)?;
        }
        Ok(())
    }

    pub(super) fn install_game(
        &mut self,
        target: &Path,
        source: &Path,
        stamp: SaveStamp,
    ) -> Result<()> {
        let new = self.stage(target, Action::InstallGame(stamp), target)?;
        copy(source, &new, stamp.size)?;
        fs::File::options()
            .write(true)
            .open(new)?
            .set_modified(stamp.modified)?;
        Ok(())
    }

    pub(super) fn remove_game(&mut self, target: &Path, stamp: SaveStamp) -> Result<()> {
        self.stage(target, Action::RemoveGame(stamp), target)?;
        Ok(())
    }

    pub(super) fn commit(mut self, finish: impl FnOnce() -> Result<()>) -> Result<()> {
        if let Some(games) = self.games {
            games.verify()?;
        }
        if let Some((roots, expected)) = self.banks {
            let (_, live) = roots.files()?;
            if live.len() != expected.len()
                || live
                    .iter()
                    .zip(&expected)
                    .any(|((_, path, _), (old, stamp))| {
                        path != old || !matches!(stamp.matches(path), Ok(true))
                    })
            {
                return Err(Error::PackageRejected(
                    "Banks 进度发生变化，请等待同步完成后重试。".into(),
                ));
            }
        }
        if !self.changes.is_empty() {
            super::startup::require_idle()?;
        }
        let result = self
            .changes
            .iter_mut()
            .try_for_each(Change::replace)
            .and_then(|()| finish());
        if let Err(error) = result {
            let mut failures = Vec::new();
            for change in self.changes.iter().rev() {
                if let Err(e) = change.undo() {
                    // 多个文件可能共用恢复目录。只有实际移出的原件才有 .old 文件。
                    let source = if change.parked {
                        if let Some(dir) = self
                            .staging
                            .values_mut()
                            .find(|dir| change.old.starts_with(dir.path()))
                        {
                            dir.disable_cleanup(true);
                        }
                        format!("{} → ", change.old.display())
                    } else {
                        String::new()
                    };
                    failures.push(format!("{source}{}（{e}）", change.target.display()));
                }
            }
            if !failures.is_empty() {
                return Err(Error::PackageRejected(format!(
                    "{error}。回滚未完成，请保留恢复目录：{}",
                    failures.join("、")
                )));
            }
            return Err(error);
        }
        Ok(())
    }
}

fn copy(source: &Path, dest: &Path, size: u64) -> Result<()> {
    if fs::copy(source, dest)? != size {
        return Err(Error::PackageRejected(format!(
            "复制时存档大小发生变化：{}",
            source.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(path: &Path) -> SaveStamp {
        SaveStamp::read(&path.metadata().unwrap()).unwrap()
    }

    #[test]
    #[cfg(not(windows))]
    fn only_root_level_symlinks_count_as_system_links() {
        assert!(is_system_symlink(Path::new("/var")), "/var → /private/var");
        assert!(is_system_symlink(Path::new("/tmp")), "/tmp → /private/tmp");
        assert!(
            !is_system_symlink(Path::new("/var/folders")),
            "根目录之外的链接仍要拒绝"
        );
        assert!(
            !is_system_symlink(Path::new("/Users/me/Documents/StarCraft II/Banks")),
            "存档目录里的链接仍要拒绝"
        );
    }

    #[test]
    fn changed_or_added_bank_cancels_the_prepared_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let banks = tmp.path().join("Banks");
        fs::create_dir(&banks).unwrap();
        let roots = SavesRoots::single(&banks);
        let target = tmp.path().join("save-original");
        for text in ["初次", "追加进度"] {
            let mut tx = Transaction::default();
            let files = roots.files().unwrap().1;
            tx.track_banks(&roots, &files).unwrap();
            tx.new_directory(&target, &files).unwrap();
            fs::write(banks.join("a.SC2Bank"), text).unwrap();
            assert!(tx.commit(|| Ok(())).is_err());
            assert!(!target.exists());
        }
    }

    #[test]
    fn moving_a_changed_save_rolls_it_back_instead_of_discarding_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("game.SC2Save");
        fs::write(&path, "old").unwrap();
        let mut tx = Transaction::default();
        tx.remove_game(&path, stamp(&path)).unwrap();
        fs::write(&path, "edited").unwrap();
        assert!(tx.commit(|| Ok(())).is_err());
        assert_eq!(fs::read(path).unwrap(), b"edited");
    }

    #[test]
    fn late_save_blocks_an_incoming_file_with_the_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("game.SC2Save");
        let source = dir.path().join("archive.SC2Save");
        fs::write(&source, "old").unwrap();
        let mut tx = Transaction::default();
        tx.install_game(&target, &source, stamp(&source)).unwrap();
        fs::write(&target, "new").unwrap();
        assert!(tx.commit(|| Ok(())).is_err());
        assert_eq!(fs::read(target).unwrap(), b"new");
        assert_eq!(fs::read(source).unwrap(), b"old");
    }

    #[test]
    fn missing_staged_replacement_preserves_all_files_in_shared_directory() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("one.SC2Save");
        let second = dir.path().join("two.SC2Save");
        fs::write(&first, "one").unwrap();
        fs::write(&second, "two").unwrap();
        let mut tx = Transaction::default();
        tx.remove_game(&first, stamp(&first)).unwrap();
        tx.remove_game(&second, stamp(&second)).unwrap();
        // 同名还原的暂存文件在提交前丢失。
        tx.stage(&first, Action::InstallGame(stamp(&first)), &first)
            .unwrap();
        assert_eq!(tx.staging.len(), 1);
        assert!(tx.commit(|| Ok(())).is_err());
        assert_eq!(fs::read(first).unwrap(), b"one");
        assert_eq!(fs::read(second).unwrap(), b"two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn rollback_does_not_discard_edits_to_a_just_restored_save() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("archive.SC2Save");
        let path = dir.path().join("game.SC2Save");
        fs::write(&source, "old").unwrap();
        let mut tx = Transaction::default();
        tx.install_game(&path, &source, stamp(&source)).unwrap();
        tx.remove_game(&source, stamp(&source)).unwrap();
        let result = tx.commit(|| {
            fs::write(&path, "edited")?;
            Err(Error::PackageRejected("状态写入失败".into()))
        });
        assert!(result.unwrap_err().to_string().contains("回滚未完成"));
        assert_eq!(fs::read(path).unwrap(), b"edited");
        assert_eq!(fs::read(source).unwrap(), b"old");
    }

    #[test]
    fn rollback_never_overwrites_a_late_save_and_preserves_the_recovery_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.SC2Save");
        fs::write(&path, "old").unwrap();
        let mut tx = Transaction::default();
        tx.remove_game(&path, stamp(&path)).unwrap();
        let old = tx.changes[0].old.clone();
        let result = tx.commit(|| {
            fs::write(&path, "new")?;
            Err(Error::PackageRejected("状态写入失败".into()))
        });
        assert!(result.unwrap_err().to_string().contains("回滚未完成"));
        assert_eq!(fs::read(old).unwrap(), b"old");
        assert_eq!(fs::read(path).unwrap(), b"new");
    }
}
