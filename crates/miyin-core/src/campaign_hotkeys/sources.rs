//! 已展开的目录和单文件地图 / 模组共用同一套来源排序与默认键解析。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use walkdir::WalkDir;

use super::mpq::{Archive, MAX_MEMBER};
use crate::error::{Error, Result};
use crate::hotkeys::CampaignEntry;

const LOCALES: &[&str] = &[
    "zhCN", "enUS", "zhTW", "koKR", "frFR", "esES", "deDE", "ruRU", "plPL", "itIT", "esMX", "ptBR",
    "enCN", "enSG", "enTW", "jaJP", "zhCH", "enGB", "Base",
];
const HOTKEYS: &str = "GameHotkeys.txt";
const STRINGS: &[&str] = &["GameStrings.txt", "ObjectStrings.txt"];
const UNIT_DATA: &str = "UnitData.xml";
const BUTTON_DATA: &str = "ButtonData.xml";
const ABIL_DATA: &str = "AbilData.xml";
const MODE_SUFFIXES: [&str; 4] = ["_NRS", "_SC1", "_USD", "_USDL"];
pub(super) const MAX_TOTAL: usize = 128 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Keys,
    Units,
    Abilities,
    Buttons,
    Strings,
}

pub(super) struct Source {
    pub path: PathBuf,
    pub kind: Kind,
    text: String,
}

fn files(root: &Path) -> impl Iterator<Item = PathBuf> {
    WalkDir::new(root)
        .max_depth(13)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
}

fn filename(path: &Path) -> &str {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}

// 只有未封装的键表走「修改战役默认键」这条既有接口。
pub(crate) fn loose_hotkeys(root: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = files(root)
        .filter(|path| filename(path).eq_ignore_ascii_case(HOTKEYS))
        .collect();
    paths.sort();
    paths
}

fn kind(name: &str, keys_only: bool) -> Option<Kind> {
    if name.eq_ignore_ascii_case(HOTKEYS) {
        Some(Kind::Keys)
    } else if !keys_only && name.eq_ignore_ascii_case(UNIT_DATA) {
        Some(Kind::Units)
    } else if !keys_only && name.eq_ignore_ascii_case(BUTTON_DATA) {
        Some(Kind::Buttons)
    } else if !keys_only && name.eq_ignore_ascii_case(ABIL_DATA) {
        Some(Kind::Abilities)
    } else if !keys_only && STRINGS.iter().any(|s| name.eq_ignore_ascii_case(s)) {
        Some(Kind::Strings)
    } else {
        None
    }
}

pub(super) fn priority(path: &Path) -> (u8, u8, String) {
    let text = path.to_string_lossy().to_ascii_lowercase();
    let locale = if text.contains("zhcn") {
        0
    } else if text.contains("enus") {
        1
    } else {
        2
    };
    // 同一个单位可能被某张地图局部改写。先放模组公共定义，避免 CCM 目录结构改变格位。
    for part in path.components().rev() {
        let name = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".sc2mod") || name.ends_with(".sc2map") || name.ends_with(".sc2campaign")
        {
            return (locale, u8::from(name.ends_with(".sc2map")), name);
        }
    }
    (locale, 0, String::new())
}

pub(super) fn relevant(file: &Path) -> bool {
    kind(filename(file), false).is_some() || is_archive(file)
}

pub(super) fn is_archive(file: &Path) -> bool {
    matches!(
        file.extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "sc2map" | "sc2mod" | "sc2campaign"
    )
}

pub(super) fn reserve(remaining: &AtomicUsize, len: usize) -> Result<()> {
    remaining
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(len))
        .map(|_| ())
        .map_err(|_| Error::Parse("战役快捷键相关表过大".to_string()))
}

pub(super) fn read_file(
    root: &Path,
    relative: &Path,
    keys_only: bool,
    remaining: &AtomicUsize,
) -> Result<(Vec<Source>, Option<String>)> {
    let mut result = Vec::new();
    let mut failure = None;
    let mut add = |path: PathBuf, kind, bytes: Vec<u8>| -> Result<()> {
        reserve(remaining, bytes.len())?;
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            // 单位表可独立提供主动命令。缺少可选表时仍可用 ID 和玩家档案。
            Err(_) if !keys_only && kind != Kind::Units => return Ok(()),
            Err(_) => return Err(Error::Parse(format!("{} 不是 UTF-8 编码", path.display()))),
        };
        result.push(Source { path, kind, text });
        Ok(())
    };
    let file = root.join(relative);
    let name = filename(&file);
    if let Some(kind) = kind(name, keys_only) {
        if std::fs::metadata(&file)?.len() > MAX_MEMBER as u64 {
            return Err(Error::Parse(format!("{} 文件过大", relative.display())));
        }
        add(relative.to_path_buf(), kind, std::fs::read(&file)?)?;
        return Ok((result, failure));
    }
    if !is_archive(&file) {
        return Ok((result, failure));
    }
    let mut archive = match Archive::open(&file) {
        Ok(archive) => archive,
        Err(error) => {
            failure.get_or_insert_with(|| format!("{}：{error}", relative.display()));
            return Ok((result, failure));
        }
    };
    let mut read = |member: &str, kind| -> Result<()> {
        let path = relative.join(member.replace('\\', "/"));
        match archive.read(member) {
            Ok(Some(data)) => add(path, kind, data)?,
            Ok(None) => {}
            Err(error) => {
                failure.get_or_insert_with(|| format!("{}：{error}", path.display()));
            }
        }
        Ok(())
    };
    if !keys_only {
        read(r"Base.SC2Data\GameData\UnitData.xml", Kind::Units)?;
        read(r"Base.SC2Data\GameData\ButtonData.xml", Kind::Buttons)?;
        read(r"Base.SC2Data\GameData\AbilData.xml", Kind::Abilities)?;
    }
    for locale in LOCALES {
        let prefix = format!(r"{locale}.SC2Data\LocalizedData");
        read(&format!(r"{prefix}\{HOTKEYS}"), Kind::Keys)?;
        if !keys_only {
            for name in STRINGS {
                read(&format!(r"{prefix}\{name}"), Kind::Strings)?;
            }
        }
    }

    Ok((result, failure))
}

fn scan_keys(root: &Path) -> Result<Vec<Source>> {
    let mut result = Vec::new();
    let mut failure = None;
    let remaining = AtomicUsize::new(MAX_TOTAL);
    for file in files(root) {
        let relative = file.strip_prefix(root).unwrap_or(&file);
        let (tables, issue) = read_file(root, relative, true, &remaining)?;
        result.extend(tables);
        failure = failure.or(issue);
    }
    // 个别损坏的地图不应挡住整个战役。关键表全都读不到时给出出错的文件名。
    let required = Kind::Keys;
    if let Some(message) = failure
        && !result.iter().any(|s| s.kind == required)
    {
        return Err(Error::Parse(message));
    }
    result.sort_by_cached_key(|source| (priority(&source.path), source.path.clone()));
    Ok(result)
}

impl Source {
    pub(super) fn len(&self) -> usize {
        self.text.len()
    }

    pub(super) fn body(&self) -> &str {
        self.text.trim_start_matches('\u{feff}')
    }
}

pub(super) fn entries(sources: &[Source]) -> Vec<CampaignEntry> {
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for source in sources.iter().filter(|s| s.kind == Kind::Keys) {
        let file = source.path.to_string_lossy().replace('\\', "/");
        for line in source.body().lines() {
            let Some((button, key)) = line
                .trim()
                .strip_prefix("Button/Hotkey/")
                .and_then(|s| s.split_once('='))
            else {
                continue;
            };
            let button = button.trim();
            if button.is_empty()
                || MODE_SUFFIXES.iter().any(|suffix| button.ends_with(suffix))
                || !seen.insert(button)
            {
                continue;
            }
            entries.push(CampaignEntry {
                file: file.clone(),
                button: button.to_string(),
                key: key.trim().to_string(),
            });
        }
    }
    entries
}

pub(crate) fn campaign_entries(root: &Path) -> Result<Vec<CampaignEntry>> {
    Ok(entries(&scan_keys(root)?))
}
