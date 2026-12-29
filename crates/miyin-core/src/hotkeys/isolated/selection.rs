//! 只自动切换客户端选用的热键档。账号同名时只认玩家上次明确保存的目录。
use super::{Profiles, lock, storage};
use crate::error::{Error, Result};
use crate::hotkeys::{
    Profile,
    recovery::{digest, profile_id},
    scan,
};
use std::fs;
use std::path::{Path, PathBuf};

fn matching(documents: &Path) -> Result<Vec<Profile>> {
    let mut profiles = scan(documents)?;
    if profiles.len() == 1 && profiles[0].current.is_none() {
        return Ok(profiles);
    }
    profiles.retain(|p| p.current == Some(true));
    Ok(profiles)
}

// 账号集合变化后旧选择即失效。路径由本轮白名单扫描提供，不从持久化文件取路径。
fn choice(data: &Path, profiles: &[Profile]) -> Result<PathBuf> {
    let mut ids = profiles
        .iter()
        .map(|p| profile_id(Path::new(&p.path)))
        .collect::<Result<Vec<_>>>()?;
    ids.sort();
    let id = digest(ids.join(",").as_bytes());
    Ok(storage::folder(data).join(format!("selected-{id}.json")))
}

pub(super) struct Choice {
    pub selected: bool,
    save_to: Option<PathBuf>,
}

impl Choice {
    pub fn remember(self, profile: &str) -> Result<()> {
        if let Some(file) = self.save_to {
            storage::atomic(&file, &profile).map_err(|e| {
                Error::Parse(format!(
                    "已保存战役按键，但无法记录同名档的目录，请核对后刷新（{e}）"
                ))
            })?;
        }
        Ok(())
    }
}

pub(super) fn explicit(profile: &Profiles<'_>) -> Result<Choice> {
    let matches = matching(profile.documents)?;
    let selected = matches.iter().any(|p| Path::new(&p.path) == profile.path);
    let save_to = if selected && matches.len() > 1 {
        Some(choice(profile.data, &matches)?)
    } else {
        None
    };
    Ok(Choice { selected, save_to })
}

fn preferred(data: &Path, matches: &[Profile]) -> Result<Option<PathBuf>> {
    let file = choice(data, matches)?;
    if file.is_file() && !crate::safety::is_link(&file.symlink_metadata()?) {
        let selected: Option<String> = serde_json::from_slice(&fs::read(file)?).ok();
        for profile in matches {
            let path = PathBuf::from(&profile.path);
            if Some(profile_id(&path)?) == selected {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

/// 供热键页和启动入口使用。目录集合发生变化后不再沿用旧选择。
pub fn list(data: &Path, documents: &Path) -> Result<Vec<Profile>> {
    let mut list = scan(documents)?;
    for profile in &mut list {
        profile.isolated = storage::exists(data, Path::new(&profile.path))?;
    }
    let matches: Vec<_> = list
        .iter()
        .filter(|p| p.current == Some(true))
        .cloned()
        .collect();
    if matches.len() > 1
        && matches.iter().any(|p| p.isolated)
        && let Some(chosen) = preferred(data, &matches)?
    {
        for p in &mut list {
            p.preferred = p.isolated && Path::new(&p.path) == chosen;
        }
    }
    Ok(list)
}

fn current(data: &Path, documents: &Path) -> Result<Option<PathBuf>> {
    let matches = matching(documents)?;
    if matches.len() <= 1 {
        return Ok(matches.first().map(|p| PathBuf::from(&p.path)));
    }
    let mut any = false;
    for item in &matches {
        any |= storage::exists(data, Path::new(&item.path))?;
    }
    if !any {
        return Ok(None);
    }
    if let Some(path) = preferred(data, &matches)?
        && storage::exists(data, &path)?
    {
        return Ok(Some(path));
    }
    Err(Error::Parse("多个账号或离线目录有同名热键档。请在快捷键设置中选择对应目录并保存战役按键，或在游戏中另存为唯一名称".into()))
}

pub(crate) fn switch(
    data: &Path,
    documents: Option<&Path>,
    target: Option<&str>,
    leave: Option<&str>,
) -> Result<()> {
    with_current(data, documents, |p| p.switch_to(target, leave))
}

pub(super) fn with_current(
    data: &Path,
    documents: Option<&Path>,
    action: impl FnOnce(Profiles<'_>) -> Result<()>,
) -> Result<()> {
    if !storage::folder(data).try_exists()? {
        return Ok(());
    }
    let Some(documents) = documents else {
        return Ok(());
    };
    let _guard = lock()?;
    let Some(path) = current(data, documents)? else {
        return Ok(());
    };
    if !storage::exists(data, &path)? {
        return Ok(());
    }
    action(Profiles::new(data, documents, &path))
}
