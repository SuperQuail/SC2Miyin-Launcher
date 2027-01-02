//! 按游戏热键档、战役槽位和版本保存专有键。在实际切换时只替换已接管的命令行。
//! 读取任何版本时先从现场还原共用值。浏览战役不会写入游戏档或切换生效版本。

mod lines;
mod selection;
mod storage;
#[cfg(test)]
mod tests;

use super::{Entry, WRITING, checked_patch, parse, recovery, validate};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub use selection::list;
pub(crate) use selection::switch;
pub use storage::exists as has_settings;

type Values = BTreeMap<String, Option<String>>;

fn invalid() -> Error {
    Error::Parse("战役按键配置损坏或与热键档不符，未覆盖文件。请核对数据目录中的 campaign-hotkeys 与热键档备份".into())
}

fn validate_id(id: &str) -> Result<()> {
    if id.trim().is_empty()
        || id.trim() != id
        || id.contains(['=', '\n', '\r', '\0'])
        || id.starts_with(['[', ';', '#'])
        || crate::campaign_hotkeys::is_shared_order(id)
    {
        return Err(Error::Parse("战役专有键不能包含通用指令或非法条目".into()));
    }
    Ok(())
}

fn validate_values(values: &Values) -> Result<()> {
    for (id, value) in values {
        validate_id(id)?;
        if value
            .as_ref()
            .is_some_and(|v| v.trim() != v || v.contains(['\n', '\r', '\0']))
        {
            return Err(invalid());
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Config {
    // None 表示在客户端还原了该命令的默认值。Some("") 是玩家明确清空。
    keys: Values,
    previous: Option<Values>,
    // 只记录这个版本的可操作专有命令。未改动的按键值不进入版本配置。
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    local_ids: BTreeSet<String>,
}

impl Config {
    fn change(&mut self, next: Values) {
        if self.keys != next {
            self.previous = Some(std::mem::replace(&mut self.keys, next));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Applied {
    owner: String,
    original: lines::Original,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct State {
    variants: BTreeMap<String, Config>,
    applied: Option<Applied>,
}

impl State {
    fn validate(&self) -> Result<()> {
        for (scope, config) in &self.variants {
            if !scope.contains('/') {
                return Err(invalid());
            }
            validate_values(&config.keys)?;
            for id in &config.local_ids {
                validate_id(id)?;
            }
            if let Some(values) = &config.previous {
                validate_values(values)?;
            }
        }
        if let Some(active) = &self.applied {
            let config = self.variants.get(&active.owner).ok_or_else(invalid)?;
            if config
                .keys
                .keys()
                .any(|k| !active.original.rows.contains_key(k))
                || active
                    .original
                    .rows
                    .keys()
                    .any(|k| !config.keys.contains_key(k) && !config.local_ids.contains(k))
            {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn owner(&self) -> Option<&str> {
        self.applied.as_ref().map(|a| a.owner.as_str())
    }

    fn peel(&mut self, raw: &str) -> Result<String> {
        let Some(active) = &self.applied else {
            return Ok(raw.to_owned());
        };
        let config = self.variants.get_mut(&active.owner).ok_or_else(invalid)?;
        let (base, current) = lines::peel(raw, &active.original, &config.keys)?;
        // 客户端或手动编辑过的已接管条目归原战役。其他所有行随现场保留。
        config.change(current);
        Ok(base)
    }

    fn project(&mut self, base: &str, target: Option<&str>) -> Result<String> {
        self.applied = None;
        let Some(owner) = target else {
            return Ok(base.to_string());
        };
        let config = self.variants.entry(owner.to_string()).or_default();
        let (result, mut original) = lines::apply(base, &config.keys)?;
        if !config.keys.is_empty() && !config.local_ids.is_empty() {
            lines::observe(base, &mut original, &config.local_ids)?;
        }
        self.applied = Some(Applied {
            owner: owner.to_string(),
            original,
        });
        Ok(result)
    }
}

/// 前端只指定槽位和版本。目录与实际游戏档由后端校验。
#[derive(Clone, Debug, Deserialize)]
pub struct Target {
    pub slot: String,
    pub variant_id: String,
    /// 读取时为空，保存或撤销必须提供读取时的校验值。
    pub revision: Option<String>,
    /// 保存时由当前命令卡提供，用于识别随后在游戏中新增的专有改键。
    #[serde(default)]
    pub local_ids: BTreeSet<String>,
}

impl Target {
    fn key(&self) -> Result<String> {
        if [&self.slot, &self.variant_id]
            .iter()
            .any(|s| s.is_empty() || s.contains(['/', '\\', '\0']))
        {
            return Err(invalid());
        }
        Ok(format!("{}/{}", self.slot, self.variant_id))
    }
}

/// 共用档和当前版本的改键分开返回。不会把其他版本正在生效的按键当成共用值。
#[derive(Debug, Serialize)]
pub struct View {
    pub entries: Vec<Entry>,
    pub bindings: BTreeMap<String, Option<String>>,
    pub revision: String,
    pub applied: bool,
    pub can_restore: bool,
}

/// 用户档和弥音目录由桌面端注入，测试使用隔离临时目录。
pub struct Profiles<'a> {
    data: &'a Path,
    documents: &'a Path,
    path: &'a Path,
    check_client: fn() -> Result<()>,
}

fn ensure_closed() -> Result<()> {
    #[cfg(windows)]
    if crate::platform::sc2_running()? {
        return Err(Error::Parse(
            "星际争霸 II 正在运行，未写入战役按键。请退出游戏后重新保存或从弥音启动战役".into(),
        ));
    }
    Ok(())
}

struct Session {
    store: storage::Storage,
    prior: State,
    state: State,
    raw: String,
    base: String,
}

fn lock() -> Result<std::sync::MutexGuard<'static, ()>> {
    WRITING
        .lock()
        .map_err(|_| Error::Parse("热键档写入中断，请重试".into()))
}

impl Session {
    fn entries(&self) -> Vec<Entry> {
        parse(self.base.trim_start_matches('\u{feff}'))
    }

    fn revision(&self, key: &str) -> Result<String> {
        let data = serde_json::to_vec(&(
            &self.store.profile,
            key,
            self.state.variants.get(key),
            self.state.owner() == Some(key),
        ))?;
        Ok(recovery::digest(&data))
    }
}

impl<'a> Profiles<'a> {
    /// 绑定数据目录、游戏文档目录和已选择的热键档。写入前核对客户端状态。
    pub fn new(data: &'a Path, documents: &'a Path, path: &'a Path) -> Self {
        Self {
            data,
            documents,
            path,
            check_client: ensure_closed,
        }
    }

    fn open(&self, writing: bool) -> Result<Session> {
        validate(self.documents, self.path)?;
        let store = storage::Storage::open(self.data, self.path, writing)?;
        let raw = fs::read_to_string(self.path)?;
        let prior = store.load(&raw)?;
        let mut state = prior.clone();
        let base = state.peel(&raw)?;
        Ok(Session {
            store,
            prior,
            state,
            raw,
            base,
        })
    }

    fn commit(&self, s: &Session, result: &str) -> Result<()> {
        if s.raw != result {
            (self.check_client)()?;
        }
        let backup = self.data.join("backup").join("hotkeys");
        s.store
            .commit(self.path, &backup, &s.prior, &s.state, &s.raw, result)
    }

    /// 读取共用档和指定版本，不修改当前游戏档。
    pub fn read(&self, target: Option<&Target>) -> Result<View> {
        let _guard = lock()?;
        let s = self.open(false)?;
        let key = target.map(Target::key).transpose()?.unwrap_or_default();
        let config = s.state.variants.get(&key);
        Ok(View {
            entries: s.entries(),
            revision: s.revision(&key)?,
            bindings: config.map(|c| c.keys.clone()).unwrap_or_default(),
            applied: s.state.owner() == Some(&key),
            can_restore: config.is_some_and(|c| c.previous.is_some()),
        })
    }

    /// 只编辑共用档，正在生效的专有按键仍然覆盖同名条目。
    pub fn update_shared(&self, expected: &[Entry], changes: &[Entry]) -> Result<Vec<Entry>> {
        let _guard = lock()?;
        let mut s = self.open(true)?;
        let (entries, base) = checked_patch(&s.base, expected, changes)?;
        if s.state.variants.is_empty() && s.prior.applied.is_none() {
            (self.check_client)()?;
            // 仍沿用整档恢复点。只有保存专有键之后才建立战役状态。
            recovery::save(
                self.path,
                &base,
                &self.data.join("backup").join("hotkeys"),
                s.raw.as_bytes(),
            )?;
        } else {
            let owner = s.state.owner().map(str::to_owned);
            let result = s.state.project(&base, owner.as_deref())?;
            self.commit(&s, &result)?;
        }
        Ok(entries)
    }

    /// 保存指定版本。changes 为 None 时仅撤销这个版本的上次修改。
    /// enabled 来自战役库当前启用状态，浏览未启用的版本只更新本地配置。
    pub fn edit(
        &self,
        target: &Target,
        enabled: bool,
        expected: &[Entry],
        changes: Option<&[Entry]>,
    ) -> Result<Vec<Entry>> {
        let _guard = lock()?;
        let mut s = self.open(true)?;
        let key = target.key()?;
        let entries = s.entries();
        if entries != expected || target.revision.as_deref() != Some(&s.revision(&key)?) {
            return Err(Error::Parse(
                "共用热键档或当前战役按键已变化，未写入。请刷新后重新编辑".into(),
            ));
        }
        let owner = s.state.owner().map(str::to_owned);
        let config = s.state.variants.entry(key.clone()).or_default();
        if let Some(changes) = changes {
            let mut next = config.keys.clone();
            let mut seen = std::collections::BTreeSet::new();
            for entry in changes {
                if entry.section != "commands" || !seen.insert(&entry.id) {
                    return Err(invalid());
                }
                next.insert(entry.id.clone(), Some(entry.value.clone()));
            }
            validate_values(&next)?;
            for id in &target.local_ids {
                validate_id(id)?;
            }
            config.local_ids.clone_from(&target.local_ids);
            config.change(next);
        } else {
            let last = config
                .previous
                .take()
                .ok_or_else(|| Error::Parse("本战役没有可恢复的上次保存记录".into()))?;
            config.change(last);
        }
        let choice = selection::explicit(self)?;
        // 可同时铺装多个槽位。若另一战役正生效，编辑已铺装版本也不能抢走它的按键。
        let apply =
            owner.as_deref() == Some(&key) || (enabled && owner.is_none() && choice.selected);
        let result = if apply {
            s.state.project(&s.base, Some(&key))?
        } else {
            s.raw.clone()
        };
        self.commit(&s, &result)?;
        choice.remember(&s.store.profile)?;
        Ok(entries)
    }

    fn switch_to(&self, target: Option<&str>, leave: Option<&str>) -> Result<()> {
        let mut s = self.open(true)?;
        if let Some(owner) = leave
            && s.state.owner() != Some(owner)
        {
            return Ok(());
        }
        if s.state.owner() == target {
            // 保留游戏写入的原始格式，只同步外部改动，不创建重复备份。
            return self.commit(&s, &s.raw);
        }
        let result = s.state.project(&s.base, target)?;
        self.commit(&s, &result)
    }
}
