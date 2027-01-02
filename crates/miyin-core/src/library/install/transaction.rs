//! 更新已启用的改版时，暂存撤下的实物并记录每一步，避免通过重新合成推测原有安装状态。

use std::fs;
use std::path::{Path, PathBuf};

use super::{BusyDecision, Manifest, Plan, remove_installed};
use crate::error::{Error, Result};
use crate::sc2::Installation;

enum Undo {
    Move { from: PathBuf, to: PathBuf },
    Remove(PathBuf),
}

#[derive(Default)]
pub(super) struct Changes<'a> {
    parked: Option<(&'a Path, &'a Path)>,
    undo: Vec<Undo>,
}

impl Changes<'_> {
    pub(super) fn recording(&self) -> bool {
        self.parked.is_some()
    }

    pub(super) fn remove(&mut self, path: &Path) -> Result<()> {
        let Some((game, root)) = self.parked else {
            return remove_installed(path);
        };
        if path.try_exists()? {
            // 保留相对路径。即使自动恢复受阻，也能按原目录结构找到文件。
            let relative = path
                .strip_prefix(game)
                .map_err(|_| Error::UnresolvablePath(path.into()))?;
            let parked = root.join("files").join(relative);
            if let Some(parent) = parked.parent() {
                fs::create_dir_all(parent)?;
            }
            crate::platform::rename_locked_or_retry(path, &parked)?;
            self.undo.push(Undo::Move {
                from: parked,
                to: path.into(),
            });
        }
        Ok(())
    }

    pub(super) fn transfer(&mut self, from: &Path, to: &Path) -> Result<()> {
        if self.recording() {
            transfer(from, to)?;
            self.undo.push(Undo::Move {
                from: to.into(),
                to: from.into(),
            });
            Ok(())
        } else {
            crate::platform::move_path(from, to)
        }
    }

    pub(super) fn before_copy(&mut self, target: &Path) {
        if self.recording() {
            self.undo.push(Undo::Remove(target.into()));
        }
    }

    fn rollback(self) -> Result<()> {
        for action in self.undo.into_iter().rev() {
            match action {
                Undo::Remove(path) => remove_installed(&path)?,
                Undo::Move { from, to } => {
                    if let Some(parent) = to.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    transfer(&from, &to)?;
                }
            }
        }
        Ok(())
    }
}

// 备份目录可以在另一个盘。只有跨卷才需要退回复制，遇到占用不能覆盖或删除目标。
fn transfer(from: &Path, to: &Path) -> Result<()> {
    if to.try_exists()? {
        return Err(Error::AlreadyExists(to.into()));
    }
    match crate::platform::rename_retry(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            crate::platform::move_path(from, to)
        }
        Err(e) => Err(crate::platform::rename_error(e, from)),
    }
}

impl Manifest {
    pub(crate) fn reinstall(
        mut self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
        previous: Option<(&Plan, &crate::library::Variant)>,
        decision: &mut dyn BusyDecision,
        save_index: impl FnOnce() -> Result<()>,
    ) -> Result<Vec<String>> {
        // 游戏与库可能跨盘，撤下的文件只在游戏所在卷改名。
        let game = crate::safety::resolve(&installation.root)?;
        let mut work = tempfile::Builder::new()
            .prefix(".miyin-update-")
            .tempdir_in(&game)?;
        let path = Self::path(data);
        let snapshot = work.path().join("installed.json");
        fs::copy(&path, &snapshot)?;
        work.disable_cleanup(true);
        let mut changes = Changes {
            parked: Some((&game, work.path())),
            undo: Vec::new(),
        };
        let mut full = false;
        let result = (|| {
            let applied = if let Some(old) = previous {
                self.refresh_overlay(data, installation, old, plan, work.path(), &mut changes)?
            } else {
                false
            };
            let warnings = if applied {
                Vec::new()
            } else {
                full = true;
                self.apply_inner(data, installation, plan, "", decision, &mut changes)?
            };
            save_index()?;
            Ok(warnings)
        })();
        let Err(error) = result else {
            work.disable_cleanup(false);
            return result;
        };
        let rollback = changes.rollback().and_then(|()| {
            if full {
                self.prune_dirs(installation, "");
            }
            let original = fs::read_to_string(&snapshot)?;
            if fs::read_to_string(&path).ok().as_ref() != Some(&original) {
                crate::library::write_atomic(&path, &original)?;
            }
            Ok(())
        });
        if let Err(again) = rollback {
            return Err(Error::ManifestMismatch(format!(
                "更新失败（{error}），游戏文件恢复失败（{again}）。请保留备份及安装清单并检查 {}",
                work.keep().display()
            )));
        }
        work.disable_cleanup(false);
        Err(Error::PackageRejected(format!(
            "已恢复更新前的游戏文件和安装清单。{error}"
        )))
    }
}
