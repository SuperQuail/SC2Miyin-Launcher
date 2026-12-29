//! 星际争霸 II 热键档（`.SC2Hotkeys`）的扫描、解析与写回。
//!
//! 真实文件是三段：
//!
//! ```text
//! [Settings]
//!
//! [Hotkeys]
//! TargetChoose=LeftMouseButton,E
//!
//! [Commands]
//! GaryStetmannOrb/GaryStetmann=Q
//! ```
//!
//! - `[Hotkeys]`：全局 / 界面命令，值可带多个备用键（逗号分隔）。
//! - `[Commands]`：`按钮ID/单位ID=键`，自制战役的新单位也在这里。
//! - `[Settings]`：游戏写入的开关，原样保留。
//!
//! 写回是**按行打补丁**：只改点名的那几行，注释、空行、顺序与其他条目一个字节不动。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const EXTENSION: &str = "SC2Hotkeys";
static WRITING: Mutex<()> = Mutex::new(());

pub mod isolated;
mod recovery;
pub use recovery::restore_last;

/// 一个热键档文件。`path` 以字符串给前端（Tauri 的 IPC 契约）。
#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    /// `Accounts/<账号>/Hotkeys` 下的档有账号；离线 `Hotkeys` 下没有。
    pub account: Option<String>,
    pub name: String,
    pub path: String,
    pub modified: u64,
    pub size: u64,
    /// Variables.txt 中的名称是否匹配。多个账号可以有同名档，不能据此猜登录账号。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<bool>,
    /// 是否已在当前数据目录保存战役专用按键。扫描游戏文件时不访问弥音目录。
    #[serde(default)]
    pub isolated: bool,
    /// 同名档中，玩家上次明确保存战役按键的那个目录。
    #[serde(default)]
    pub preferred: bool,
}

/// 热键档里的一行。`section` 为小写的段名（`hotkeys` / `commands` / `settings`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub section: String,
    pub id: String,
    pub value: String,
}

/// 所有热键目录：每个账号的 `Hotkeys` 与离线的 `<用户根>/Hotkeys`
/// （Windows 是 `Documents/StarCraft II`，macOS 是
/// `~/Library/Application Support/Blizzard/StarCraft II`，见 docs/macos-port.md §1）。
pub fn roots(documents: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let accounts = documents.join("Accounts");
    if let Ok(entries) = std::fs::read_dir(&accounts) {
        for account in entries.flatten() {
            let dir = account.path().join("Hotkeys");
            if dir.is_dir() {
                roots.push(dir);
            }
        }
    }
    let offline = documents.join("Hotkeys");
    if offline.is_dir() {
        roots.push(offline);
    }
    roots.sort();
    roots
}

mod settings;
pub use settings::{Settings, settings};

/// 扫出所有 `.SC2Hotkeys`，按账号、文件名排序。
pub fn scan(documents: &Path) -> Result<Vec<Profile>> {
    let selected = settings(documents).profile;
    let mut profiles = Vec::new();
    for root in roots(documents) {
        let account = account_of(&root);
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for file in entries.flatten() {
            let path = file.path();
            let is_hotkey = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION));
            if !is_hotkey || !path.is_file() {
                continue;
            }
            let metadata = file.metadata().ok();
            profiles.push(Profile {
                isolated: false,
                preferred: false,
                current: selected.as_ref().map(|name| {
                    [path.file_stem(), path.file_name()]
                        .into_iter()
                        .flatten()
                        .any(|s| s.to_string_lossy().to_lowercase() == name.to_lowercase())
                }),
                account: account.clone(),
                name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: path.to_string_lossy().into_owned(),
                modified: metadata
                    .as_ref()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs())
                    .unwrap_or(0),
                size: metadata.map(|meta| meta.len()).unwrap_or(0),
            });
        }
    }
    profiles.sort_by(|left, right| {
        left.account
            .cmp(&right.account)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    Ok(profiles)
}

fn account_of(root: &Path) -> Option<String> {
    let hotkeys = root.file_name()?.to_string_lossy();
    if !hotkeys.eq_ignore_ascii_case("Hotkeys") {
        return None;
    }
    let parent = root.parent()?;
    if parent
        .parent()
        .and_then(|upper| upper.file_name())
        .is_some_and(|name| name.eq_ignore_ascii_case("Accounts"))
    {
        Some(parent.file_name()?.to_string_lossy().into_owned())
    } else {
        None
    }
}

/// 按文件顺序解析出所有 `键=值` 行；段名转小写，其余原样。
pub fn parse(text: &str) -> Vec<Entry> {
    let mut section = String::new();
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = section_name(line) {
            section = name;
            continue;
        }
        if line.starts_with('[') {
            section = String::new();
            continue;
        }
        if let Some((id, value)) = line.split_once('=') {
            let id = id.trim();
            if id.is_empty() {
                continue;
            }
            entries.push(Entry {
                section: section.clone(),
                id: id.to_string(),
                value: value.trim().to_string(),
            });
        }
    }
    entries
}

fn section_name(line: &str) -> Option<String> {
    let inner = line.strip_prefix('[')?.strip_suffix(']')?;
    Some(inner.trim().to_ascii_lowercase())
}

/// 把改动写进文本：命中同名段里的同 ID 行就替换，否则追加到该段末尾。
///
/// 注释、空行、顺序、未点名的条目与行尾风格（CRLF/LF）都保持原样。
pub fn apply(text: &str, changes: &[Entry]) -> String {
    if changes.is_empty() {
        return text.to_string();
    }
    let crlf = text.contains("\r\n");
    let trailing = text.ends_with('\n');
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect();
    if trailing {
        lines.pop();
    }

    for change in changes {
        let replaced = replace_line(&mut lines, change);
        if !replaced {
            insert_line(&mut lines, change);
        }
    }

    let eol = if crlf { "\r\n" } else { "\n" };
    let mut out = lines.join(eol);
    if trailing {
        out.push_str(eol);
    }
    out
}

fn replace_line(lines: &mut [String], change: &Entry) -> bool {
    let mut section = String::new();
    for line in lines.iter_mut() {
        let trimmed = line.trim();
        if let Some(name) = section_name(trimmed) {
            section = name;
            continue;
        }
        if section != change.section {
            continue;
        }
        if let Some((id, _)) = trimmed.split_once('=') {
            if id.trim() == change.id {
                *line = format!("{}={}", change.id, change.value);
                return true;
            }
        }
    }
    false
}

fn insert_line(lines: &mut Vec<String>, change: &Entry) {
    let header = format!("[{}]", canonical_section(&change.section));
    let mut section = String::new();
    let mut start = None;
    let mut end = lines.len();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if let Some(name) = section_name(trimmed) {
            if section == change.section {
                end = index;
                break;
            }
            section = name;
            if section == change.section {
                start = Some(index);
            }
        }
    }
    let line = format!("{}={}", change.id, change.value);
    if let Some(header_index) = start {
        let mut at = end;
        while at > header_index + 1 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        lines.insert(at, line);
        return;
    }
    if !lines.is_empty() && !lines.last().is_some_and(|last| last.trim().is_empty()) {
        lines.push(String::new());
    }
    lines.push(header);
    lines.push(line);
}

fn canonical_section(section: &str) -> &'static str {
    match section {
        "commands" => "Commands",
        "settings" => "Settings",
        _ => "Hotkeys",
    }
}

/// 读文本：去掉 UTF-8 BOM，非 UTF-8 直接报解析错误（不做编码推测）。
pub fn read(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    String::from_utf8(bytes.to_vec())
        .map_err(|_| Error::Parse(format!("{} 不是 UTF-8 编码", path.display())))
}

/// 写回前先备份到 `<backup_root>/<毫秒>/<文件名>`。
pub fn backup(path: &Path, backup_root: &Path) -> Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    std::fs::create_dir_all(backup_root)?;
    let mut dir = backup_root.join(stamp.to_string());
    let mut suffix = 0;
    loop {
        match std::fs::create_dir(&dir) {
            Ok(()) => break,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
                dir = backup_root.join(format!("{stamp}-{suffix}"));
            }
            Err(error) => return Err(error.into()),
        }
    }
    let target = dir.join(
        path.file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_default(),
    );
    std::fs::copy(path, &target)?;
    Ok(target)
}

/// 只允许写回扫描得到的那几类目录里的 `.SC2Hotkeys`。
pub fn validate(documents: &Path, path: &Path) -> Result<()> {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    if !extension.eq_ignore_ascii_case(EXTENSION) {
        return Err(Error::Parse(format!(
            "不是 {} 文件：{}",
            EXTENSION,
            path.display()
        )));
    }
    let parent = path
        .parent()
        .ok_or_else(|| Error::UnresolvablePath(path.to_path_buf()))?;
    let parent = parent
        .canonicalize()
        .map_err(|_| Error::UnresolvablePath(path.to_path_buf()))?;
    let allowed = roots(documents)
        .into_iter()
        .filter_map(|root| root.canonicalize().ok())
        .any(|root| root == parent);
    if !allowed || path.is_symlink() || !parent.starts_with(documents.canonicalize()?) {
        return Err(Error::PathEscapesRoot {
            root: documents.to_path_buf(),
            target: path.to_path_buf(),
        });
    }
    if !path.is_file() {
        return Err(Error::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("热键档不存在：{}", path.display()),
        )));
    }
    Ok(())
}

/// 备份后整体写回。由调用方决定保留还是移除 BOM。
pub fn write(path: &Path, text: &str, backup_root: &Path) -> Result<PathBuf> {
    replace(path, text, backup_root, &std::fs::read(path)?)
}

fn replace(path: &Path, text: &str, backup_root: &Path, before: &[u8]) -> Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::UnresolvablePath(path.to_owned()))?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(text.as_bytes())?;
    temporary.as_file().sync_all()?;
    let backup = backup(path, backup_root)?;
    // 编辑期间的冲突由条目快照检测。临时文件落盘和备份期间也可能有游戏外写入。
    if std::fs::read(&backup)? != before || std::fs::read(path)? != before {
        return Err(Error::Parse(
            "备份期间热键档已变化，未写入。请刷新后重试".into(),
        ));
    }
    temporary
        .persist(path)
        .map_err(|err| Error::Io(err.error))?;
    if std::fs::read(path)? != text.as_bytes() {
        return Err(Error::Parse(
            "写入后热键档已变化，请重新读取。原档已备份".into(),
        ));
    }
    Ok(backup)
}

/// 以读取该档时的条目为基准。串行检查、备份和替换，拒绝过期列表或错档草稿。
pub fn update(
    documents: &Path,
    path: &Path,
    expected: &[Entry],
    changes: &[Entry],
    backup_root: &Path,
) -> Result<(Vec<Entry>, PathBuf)> {
    let _guard = WRITING
        .lock()
        .map_err(|_| Error::Parse("热键档写入中断，请重试".into()))?;
    validate(documents, path)?;
    let original = std::fs::read_to_string(path)?;
    let (entries, updated) = checked_patch(&original, expected, changes)?;
    Ok((
        entries,
        recovery::save(path, &updated, backup_root, original.as_bytes())?,
    ))
}

fn checked_patch(
    original: &str,
    expected: &[Entry],
    changes: &[Entry],
) -> Result<(Vec<Entry>, String)> {
    let text = original.strip_prefix('\u{feff}').unwrap_or(original);
    if parse(text) != expected {
        return Err(Error::Parse(
            "热键档内容已变化，未写入。请刷新后重新编辑".into(),
        ));
    }
    for entry in changes {
        if !matches!(entry.section.as_str(), "commands" | "hotkeys")
            || entry.id.trim().is_empty()
            || entry.id.starts_with(['[', ';', '#'])
            || entry.id.contains(['=', '\r', '\n', '\0'])
            || entry.value.contains(['\r', '\n', '\0'])
        {
            return Err(Error::Parse("非法的热键条目".into()));
        }
    }
    let mut updated = apply(text, changes);
    let entries = parse(&updated);
    if changes.iter().any(|entry| {
        let mut matching = entries
            .iter()
            .filter(|item| item.section == entry.section && item.id == entry.id);
        matching.next() != Some(entry) || matching.next().is_some()
    }) {
        return Err(Error::Parse("热键档有重复或无法匹配的条目，未写入".into()));
    }
    if original.starts_with('\u{feff}') {
        updated.insert(0, '\u{feff}');
    }
    Ok((entries, updated))
}

/// 战役自带的默认热键（`GameHotkeys.txt` 里的 `Button/Hotkey/<按钮ID>`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignEntry {
    /// 相对战役目录的路径，`/` 分隔。
    pub file: String,
    pub button: String,
    pub key: String,
}

/// 读取战役默认键。MPQ 内部路径只作来源展示，修改只作用于已展开的键表。
pub fn campaign_entries(root: &Path) -> Result<Vec<CampaignEntry>> {
    crate::campaign_hotkeys::sources::campaign_entries(root)
}

/// 修改战役默认热键：只改 `Button/Hotkey/<按钮>=…` 这一行，其余行与 BOM 原样保留。
pub fn campaign_apply(
    root: &Path,
    changes: &[CampaignEntry],
    backup_root: &Path,
) -> Result<Vec<String>> {
    if changes.is_empty() {
        return Ok(Vec::new());
    }
    for change in changes {
        if change.button.is_empty()
            || change.button.contains(['/', '\\', '=', '\n', '\r'])
            || change.key.contains(['\n', '\r'])
        {
            return Err(Error::Parse(format!("非法的热键条目：{}", change.button)));
        }
    }
    let mut wanted: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for change in changes {
        wanted.insert(change.button.as_str(), change.key.as_str());
    }
    let mut changed_files = Vec::new();
    for file in crate::campaign_hotkeys::sources::loose_hotkeys(root) {
        let (text, bom) = read_with_bom(&file)?;
        let Some(updated) = patch_campaign_text(&text, &wanted) else {
            continue;
        };
        let relative = file.strip_prefix(root).unwrap_or(&file);
        let backup = backup_root.join(relative);
        if let Some(parent) = backup.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&file, &backup)?;
        write_with_bom(&file, &updated, bom)?;
        changed_files.push(relative.to_string_lossy().replace('\\', "/"));
    }
    Ok(changed_files)
}

fn patch_campaign_text(
    text: &str,
    wanted: &std::collections::HashMap<&str, &str>,
) -> Option<String> {
    let crlf = text.contains("\r\n");
    let trailing = text.ends_with('\n');
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut changed = false;
    let mut lines = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.trim().strip_prefix("Button/Hotkey/") {
            if let Some((button, _)) = rest.split_once('=') {
                if let Some(key) = wanted.get(button.trim()) {
                    lines.push(format!("Button/Hotkey/{}={}", button.trim(), key));
                    changed = true;
                    continue;
                }
            }
        }
        lines.push(line.to_string());
    }
    if !changed {
        return None;
    }
    if trailing {
        lines.pop();
    }
    let mut out = lines.join(eol);
    if trailing {
        out.push_str(eol);
    }
    Some(out)
}

pub(crate) fn read_with_bom(path: &Path) -> Result<(String, bool)> {
    let bytes = std::fs::read(path)?;
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let body = if bom { &bytes[3..] } else { &bytes[..] };
    let text = String::from_utf8(body.to_vec())
        .map_err(|_| Error::Parse(format!("{} 不是 UTF-8 编码", path.display())))?;
    Ok((text, bom))
}

fn write_with_bom(path: &Path, text: &str, bom: bool) -> Result<()> {
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if bom {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_SHAPE: &str = "[Settings]\r\n\r\n[Hotkeys]\r\nCommanderAbility0=Control+Z,ForwardMouseButton\r\nHeroSelect0=F3,BackMouseButton\r\nTargetChoose=LeftMouseButton,E\r\n\r\n[Commands]\r\nGaryStetmannOrb/GaryStetmann=Q\r\nGaryStetmannOrb/SuperGaryStetmann=Q\r\n";

    #[test]
    fn parses_three_sections_in_order() {
        let entries = parse(REAL_SHAPE);
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0].section, "hotkeys");
        assert_eq!(entries[0].value, "Control+Z,ForwardMouseButton");
        assert_eq!(entries[3].section, "commands");
        assert_eq!(entries[3].id, "GaryStetmannOrb/GaryStetmann");
    }

    #[test]
    fn patch_keeps_alternates_and_other_lines() {
        let changes = vec![Entry {
            section: "commands".into(),
            id: "GaryStetmannOrb/GaryStetmann".into(),
            value: "W".into(),
        }];
        let text = apply(REAL_SHAPE, &changes);
        assert!(text.contains("GaryStetmannOrb/GaryStetmann=W\r\n"));
        assert!(text.contains("GaryStetmannOrb/SuperGaryStetmann=Q\r\n"));
        assert!(text.contains("TargetChoose=LeftMouseButton,E\r\n"));
        assert!(text.starts_with("[Settings]\r\n"));
    }

    #[test]
    fn patch_appends_missing_id_to_its_section() {
        let changes = vec![Entry {
            section: "hotkeys".into(),
            id: "MenuGame".into(),
            value: "F10".into(),
        }];
        let text = apply(REAL_SHAPE, &changes);
        let entries = parse(&text);
        let menu = entries.iter().find(|entry| entry.id == "MenuGame").unwrap();
        assert_eq!(menu.section, "hotkeys");
        assert!(text.contains("TargetChoose=LeftMouseButton,E\r\nMenuGame=F10\r\n"));
    }

    #[test]
    fn patch_creates_missing_section() {
        let text = apply(
            "[Settings]\r\n",
            &[Entry {
                section: "commands".into(),
                id: "Custom/Unit".into(),
                value: "Q".into(),
            }],
        );
        assert!(text.contains("[Commands]\r\nCustom/Unit=Q\r\n"));
    }

    #[test]
    fn scans_accounts_and_offline() {
        let temp = tempfile::tempdir().unwrap();
        let documents = temp.path();
        let account = documents.join("Accounts").join("123").join("Hotkeys");
        std::fs::create_dir_all(&account).unwrap();
        std::fs::write(account.join("A.SC2Hotkeys"), "[Hotkeys]\r\n").unwrap();
        std::fs::create_dir_all(documents.join("Hotkeys")).unwrap();
        std::fs::write(
            documents.join("Hotkeys").join("B.SC2Hotkeys"),
            "[Hotkeys]\r\n",
        )
        .unwrap();
        let profiles = scan(documents).unwrap();
        assert_eq!(profiles.len(), 2);
        assert!(
            profiles
                .iter()
                .any(|profile| profile.account.as_deref() == Some("123"))
        );
        assert!(
            profiles
                .iter()
                .any(|profile| profile.name == "B.SC2Hotkeys")
        );
    }

    #[test]
    fn rejects_paths_outside_hotkey_roots() {
        let temp = tempfile::tempdir().unwrap();
        let documents = temp.path().join("StarCraft II");
        let account = documents.join("Accounts").join("1").join("Hotkeys");
        std::fs::create_dir_all(&account).unwrap();
        let valid = account.join("A.SC2Hotkeys");
        std::fs::write(&valid, "[Hotkeys]\r\n").unwrap();
        assert!(validate(&documents, &valid).is_ok());
        let outside = temp.path().join("outside.SC2Hotkeys");
        std::fs::write(&outside, "").unwrap();
        assert!(validate(&documents, &outside).is_err());
    }

    #[test]
    fn read_strips_bom_and_write_backs_plain_utf8() {
        let temp = tempfile::tempdir().unwrap();
        let documents = temp.path().join("StarCraft II");
        let account = documents.join("Accounts").join("1").join("Hotkeys");
        std::fs::create_dir_all(&account).unwrap();
        let path = account.join("A.SC2Hotkeys");
        std::fs::write(&path, b"\xEF\xBB\xBF[Hotkeys]\r\nMenuGame=F10\r\n").unwrap();
        let text = read(&path).unwrap();
        assert!(text.starts_with("[Hotkeys]"));
        let backup_root = temp.path().join("backup");
        write(
            &path,
            &apply(
                &text,
                &[Entry {
                    section: "hotkeys".into(),
                    id: "MenuGame".into(),
                    value: "F9".into(),
                }],
            ),
            &backup_root,
        )
        .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(String::from_utf8(bytes).unwrap().contains("MenuGame=F9"));
        assert!(std::fs::read_dir(&backup_root).unwrap().count() == 1);
    }
}

#[cfg(test)]
mod campaign_tests {
    use super::*;

    fn write(path: &Path, text: &str, bom: bool) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut bytes = Vec::new();
        if bom {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(text.as_bytes());
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn parses_base_entries_and_prefers_chinese() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(
            &root.join("Mods/A/zhCN.SC2Data/LocalizedData/GameHotkeys.txt"),
            "Button/Hotkey/GaryStetmannOrb=T\r\nButton/Hotkey/GaryStetmannOrb_NRS=T\r\nButton/Hotkey/Other=Q\r\nUI/Hotkey/Menu=F10\r\n",
            true,
        );
        write(
            &root.join("Mods/B/enUS.SC2Data/LocalizedData/gamehotkeys.txt"),
            "Button/Hotkey/GaryStetmannOrb=Z\r\nButton/Hotkey/Second=W\r\n",
            false,
        );
        let entries = campaign_entries(root).unwrap();
        assert_eq!(entries.len(), 3);
        let gary = entries
            .iter()
            .find(|entry| entry.button == "GaryStetmannOrb")
            .unwrap();
        assert_eq!(gary.key, "T");
        assert!(gary.file.contains("zhCN"));
        assert!(
            entries
                .iter()
                .any(|entry| entry.button == "Second" && entry.key == "W")
        );
    }

    #[test]
    fn patches_base_lines_only_and_keeps_bom_and_backup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("campaign");
        let path = root.join("Mods/A/zhCN.SC2Data/LocalizedData/GameHotkeys.txt");
        write(
            &path,
            "[Settings]\r\nButton/Hotkey/GaryStetmannOrb=T\r\nButton/Hotkey/GaryStetmannOrb_NRS=T\r\n",
            true,
        );
        let second = root.join("Mods/B/zhCN.SC2Data/LocalizedData/GameHotkeys.txt");
        write(&second, "Button/Hotkey/GaryStetmannOrb=T\r\n", false);
        let backup = temp.path().join("backup");
        let changed = campaign_apply(
            &root,
            &[CampaignEntry {
                file: String::new(),
                button: "GaryStetmannOrb".into(),
                key: "Q".into(),
            }],
            &backup,
        )
        .unwrap();
        assert_eq!(changed.len(), 2);

        let first_bytes = std::fs::read(&path).unwrap();
        assert!(first_bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let first = String::from_utf8(first_bytes).unwrap();
        assert!(first.contains("Button/Hotkey/GaryStetmannOrb=Q\r\n"));
        assert!(first.contains("GaryStetmannOrb_NRS=T"));
        assert!(
            String::from_utf8(std::fs::read(&second).unwrap())
                .unwrap()
                .contains("GaryStetmannOrb=Q")
        );
        assert!(
            backup
                .join("Mods/A/zhCN.SC2Data/LocalizedData/GameHotkeys.txt")
                .exists()
        );
    }

    #[test]
    fn rejects_illegal_button_ids() {
        let temp = tempfile::tempdir().unwrap();
        let result = campaign_apply(
            temp.path(),
            &[CampaignEntry {
                file: String::new(),
                button: "../Bad".into(),
                key: "Q".into(),
            }],
            &temp.path().join("backup"),
        );
        assert!(result.is_err());
    }
}
