//! 版本配置和实际热键档分两次落盘。中断后依据游戏档摘要辨认哪一次已完成。
use super::{State, invalid};
use crate::error::{Error, Result};
use crate::hotkeys::recovery::{digest, profile_id};
use crate::safety::is_link;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize)]
struct Document {
    format: u8,
    profile: String,
    state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Pending>,
}

#[derive(Deserialize, Serialize)]
struct Pending {
    before: String,
    after: String,
    next: State,
}

pub(super) fn folder(root: &Path) -> PathBuf {
    root.join("campaign-hotkeys")
}

/// 只检查选中档案的配置文件是否存在，不打开战役或命令卡。
pub fn exists(root: &Path, path: &Path) -> Result<bool> {
    let dir = folder(root);
    if !dir.try_exists()? {
        return Ok(false);
    }
    check(&dir, true)?;
    dir.join(format!("{}.json", profile_id(path)?))
        .try_exists()
        .map_err(Into::into)
}

fn check(path: &Path, directory: bool) -> Result<()> {
    match path.symlink_metadata() {
        Ok(m) if is_link(&m) || (if directory { !m.is_dir() } else { !m.is_file() }) => {
            Err(Error::UnresolvablePath(path.to_path_buf()))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    let dir = path.parent().ok_or_else(invalid)?;
    check(dir, true)?;
    fs::create_dir_all(dir)?;
    check(path, false)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(&serde_json::to_vec(value)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

/// 同一进程使用 WRITING，Windows 的提权助手与桌面进程另用本档专用文件互斥。
pub(super) struct Storage {
    path: PathBuf,
    pub(super) profile: String,
    _lock: Option<File>,
}

impl Storage {
    pub fn open(data: &Path, profile: &Path, writing: bool) -> Result<Self> {
        let dir = folder(data);
        check(&dir, true)?;
        let profile = profile_id(profile)?;
        let path = dir.join(format!("{profile}.json"));
        check(&path, false)?;
        let lock =
            if writing {
                fs::create_dir_all(&dir)?;
                let lock_path = path.with_extension("lock");
                check(&lock_path, false)?;
                let mut options = File::options();
                options.create(true).truncate(false).write(true);
                #[cfg(windows)]
                {
                    use std::os::windows::fs::OpenOptionsExt;
                    options.share_mode(0);
                }
                Some(options.open(&lock_path).map_err(|e| {
                    Error::Parse(format!("无法锁定战役按键配置，请稍后重试（{e}）"))
                })?)
            } else {
                None
            };
        Ok(Self {
            path,
            profile,
            _lock: lock,
        })
    }

    pub fn load(&self, text: &str) -> Result<State> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
            Err(e) => return Err(e.into()),
        };
        let doc: Document = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
        if doc.format != 1 || doc.profile != self.profile {
            return Err(invalid());
        }
        let mut state = doc.state;
        if let Some(pending) = doc.pending {
            let actual = digest(text.as_bytes());
            if actual == pending.after {
                state = pending.next;
            } else if actual != pending.before {
                return Err(Error::Parse(
                    "上次按键切换中断后，游戏档又发生变化。已保留两份配置，请核对热键档备份".into(),
                ));
            }
        }
        state.validate()?;
        Ok(state)
    }

    fn write(&self, state: &State, pending: Option<Pending>) -> Result<()> {
        atomic(
            &self.path,
            &Document {
                format: 1,
                profile: self.profile.clone(),
                state: state.clone(),
                pending,
            },
        )
    }

    pub fn commit(
        &self,
        profile: &Path,
        backup: &Path,
        old: &State,
        next: &State,
        before: &str,
        after: &str,
    ) -> Result<()> {
        if old == next && before == after {
            return Ok(());
        }
        if fs::read(profile)? != before.as_bytes() {
            return Err(Error::Parse(
                "热键档已变化。未切换按键，请刷新后重试".into(),
            ));
        }
        next.validate()?;
        if before == after {
            return self.write(next, None);
        }
        self.write(
            old,
            Some(Pending {
                before: digest(before.as_bytes()),
                after: digest(after.as_bytes()),
                next: next.clone(),
            }),
        )?;
        crate::hotkeys::replace(profile, after, backup, before.as_bytes())?;
        // 游戏档已替换，待提交记录包含完整的新配置。压缩记录失败时仍能按摘要恢复。
        let _ = self.write(next, None);
        Ok(())
    }
}
