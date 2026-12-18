//! 可加载存档只存一处。当前组在游戏目录，其余组在 data/save-games/<组>。
//! 手动 Banks 备份不复制这些文件，淘汰的存档也不会从副本中复活。
use super::{
    Isolation, SavesRoots,
    scan::SKIP_DIRS,
    transaction::{self, Transaction},
};
use crate::error::{Error, Result};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SaveStamp {
    pub modified: SystemTime,
    pub size: u64,
}

impl SaveStamp {
    pub(super) fn read(meta: &std::fs::Metadata) -> std::io::Result<Self> {
        Ok(Self {
            modified: meta.modified()?,
            size: meta.len(),
        })
    }

    pub(super) fn matches(self, path: &Path) -> Result<bool> {
        let Some(meta) = transaction::metadata(path)? else {
            return Ok(false);
        };
        Ok(meta.is_file() && Self::read(&meta)? == self)
    }
}

type Files = BTreeMap<PathBuf, SaveStamp>;

/// 提交前复核两个来源，避免将暂存期间新增或改写的存档当成旧文件移走。
pub(super) struct PendingGames {
    docs: PathBuf,
    dirs: Vec<PathBuf>,
    live: Files,
    incoming: Option<(PathBuf, Files)>,
}

impl PendingGames {
    pub(super) fn verify(self) -> Result<()> {
        let archive_changed = match self.incoming {
            Some((dir, files)) => files != collect(&dir, &self.dirs, true)?,
            None => false,
        };
        if archive_changed || self.live != collect(&self.docs, &self.dirs, false)? {
            return Err(Error::PackageRejected(
                "存档正在变化，请退出游戏并等待同步完成后重试".into(),
            ));
        }
        Ok(())
    }
}

fn is_mod(state: &Isolation, name: &str) -> bool {
    state
        .assignments
        .get(name)
        .is_some_and(|key| key.contains('/'))
}

fn locations(roots: &SavesRoots, regions: &[PathBuf]) -> Result<(PathBuf, Vec<PathBuf>)> {
    let docs = roots.documents();
    if roots.banks().first().is_some_and(|dir| dir == docs) {
        if docs
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("Banks"))
            && let Some(parent) = docs.parent()
        {
            return Ok((parent.to_owned(), vec!["Saves".into()]));
        }
        return Ok((docs.to_owned(), Vec::new()));
    }
    let mut dirs = Vec::new();
    for region in regions {
        dirs.push(relative(docs, region)?.join("Saves"));
    }
    Ok((docs.to_owned(), dirs))
}

fn relative(base: &Path, path: &Path) -> Result<PathBuf> {
    path.strip_prefix(base)
        .map(Path::to_owned)
        .map_err(|_| Error::PackageRejected("存档路径越界".into()))
}

fn collect(base: &Path, dirs: &[PathBuf], archive: bool) -> Result<Files> {
    let mut files = Files::new();
    let starts = if archive {
        vec![base.to_owned()]
    } else {
        dirs.iter().map(|dir| base.join(dir)).collect()
    };
    for start in starts {
        let Some(meta) = transaction::metadata(&start)? else {
            continue;
        };
        if !meta.is_dir() {
            return Err(Error::PackageRejected(format!(
                "存档目录无效：{}",
                start.display()
            )));
        }
        let mut walk = walkdir::WalkDir::new(&start)
            .follow_root_links(false)
            .into_iter();
        while let Some(item) = walk.next() {
            let entry = item.map_err(std::io::Error::from)?;
            let path = entry.path();
            let meta = transaction::entry_metadata(&entry)?;
            if meta.is_dir() {
                if entry.depth() > 0
                    && (entry.file_name().to_string_lossy().starts_with(".miyin-")
                        || SKIP_DIRS
                            .iter()
                            .any(|name| entry.file_name().eq_ignore_ascii_case(name)))
                {
                    walk.skip_current_dir();
                }
                continue;
            }
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("SC2Save"))
            {
                continue;
            }
            let rel = relative(base, path)?;
            if archive && !dirs.iter().any(|dir| rel.starts_with(dir)) {
                return Err(Error::PackageRejected(format!(
                    "找不到该存档对应的账号：{}",
                    rel.display()
                )));
            }
            files.insert(rel, SaveStamp::read(&meta)?);
        }
    }
    Ok(files)
}

pub(super) fn has_games(roots: &SavesRoots, regions: &[PathBuf]) -> Result<bool> {
    let (docs, dirs) = locations(roots, regions)?;
    Ok(!collect(&docs, &dirs, false)?.is_empty())
}

fn stage_files(
    tx: &mut Transaction,
    source: &Path,
    dest: &Path,
    files: &Files,
    latest_only: bool,
) -> Result<()> {
    if !latest_only {
        for (rel, &stamp) in files {
            tx.install_game(&dest.join(rel), &source.join(rel), stamp)?;
        }
        return Ok(());
    }

    // BTreeMap 按相对路径有序，修改时间相同时取第一项。
    if let Some((rel, &stamp)) = files
        .iter()
        .min_by_key(|(_, stamp)| std::cmp::Reverse(stamp.modified))
    {
        let path = source.join(rel);
        if files.len() > 1 && stamp.size == 0 {
            return Err(Error::PackageRejected(format!(
                "最新存档为空，已停止切换并保留原有存档：{}",
                path.display()
            )));
        }
        tx.install_game(&dest.join(rel), &path, stamp)?;
    }
    Ok(())
}

pub(super) fn exchange(
    tx: &mut Transaction,
    root: &Path,
    roots: &SavesRoots,
    regions: &[PathBuf],
    state: &Isolation,
    target: Option<&str>,
) -> Result<()> {
    if !state.manage_saves || !state.enabled {
        return Ok(());
    }
    let (docs, dirs) = locations(roots, regions)?;
    let live = collect(&docs, &dirs, false)?;
    let store = root.join("save-games");
    transaction::check(&store)?;
    if let Some(current) = &state.active {
        let outgoing = store.join(current);
        if !collect(&outgoing, &dirs, true)?.is_empty() {
            return Err(Error::PackageRejected(
                "当前组已有离线存档，为防覆盖已停止切换".into(),
            ));
        }
        stage_files(tx, &docs, &outgoing, &live, is_mod(state, current))?;
    } else if !live.is_empty() {
        return Err(Error::PackageRejected("当前存档尚未归组".into()));
    }
    let incoming = if let Some(name) = target {
        let from = store.join(name);
        let incoming = collect(&from, &dirs, true)?;
        for (rel, &stamp) in &live {
            tx.remove_game(&docs.join(rel), stamp)?;
        }
        // 兼容旧版存下的多份存档，切入时也只恢复最新一份。
        stage_files(tx, &from, &docs, &incoming, is_mod(state, name))?;
        for (rel, &stamp) in &incoming {
            tx.remove_game(&from.join(rel), stamp)?;
        }
        Some((from, incoming))
    } else {
        // 关闭隔离只归档，不清理游戏目录。
        None
    };
    tx.games = Some(PendingGames {
        docs,
        dirs,
        live,
        incoming,
    });
    Ok(())
}
