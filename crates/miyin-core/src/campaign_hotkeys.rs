//! 战役单位的命令卡：把 `unitdata.xml` 里的按钮按单位归组，配上 `GameHotkeys.txt` 的默认键。
//!
//! 只读；写回仍走用户热键档。

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::hotkeys;

/// 一个战役单位及其命令卡上的按键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignUnit {
    pub id: String,
    pub name: String,
    /// 来源模组/地图（例如 `XMStetmann`），用于单位分组筛选。
    pub group: String,
    pub commands: Vec<CampaignCommand>,
}

/// 命令卡上的一格：按钮、按钮名、默认键、行列（行 0-2，列 0-4）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignCommand {
    pub button: String,
    pub name: String,
    pub key: String,
    pub slot: u16,
}

fn named_files(root: &Path, names: &[&str]) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, names: &[&str], out: &mut Vec<PathBuf>, depth: usize) -> Result<()> {
        if depth > 12 {
            return Ok(());
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return Ok(()),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(_) => continue,
            };
            if kind.is_dir() {
                walk(&path, names, out, depth + 1)?;
            } else if kind.is_file() {
                let file = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default();
                if names.iter().any(|name| file.eq_ignore_ascii_case(name)) {
                    out.push(path);
                }
            }
        }
        Ok(())
    }

    let mut files = Vec::new();
    walk(root, names, &mut files, 0)?;
    files.sort_by(|left, right| {
        locale_rank(left)
            .cmp(&locale_rank(right))
            .then_with(|| left.cmp(right))
    });
    Ok(files)
}

fn locale_rank(path: &Path) -> u8 {
    let text = path.to_string_lossy().to_ascii_lowercase();
    if text.contains("zhcn") {
        0
    } else if text.contains("enus") {
        1
    } else {
        2
    }
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

fn number(tag: &str, name: &str) -> Option<u16> {
    attr(tag, name)?.trim().parse().ok()
}

fn opening_tag<'a>(text: &'a str, start: usize, name: &str) -> Option<(&'a str, usize, bool)> {
    let needle = format!("<{name}");
    let pos = text[start..].find(&needle)? + start;
    let tag_start = pos + needle.len();
    let end = text[tag_start..].find('>')? + tag_start;
    let tag = &text[tag_start..end];
    Some((tag, end + 1, tag.trim_end().ends_with('/')))
}

fn parse_units(
    text: &str,
    group: &str,
    units: &mut BTreeMap<String, (String, BTreeMap<String, u16>)>,
) {
    let mut offset = 0;
    while let Some((tag, body_start, closed)) = opening_tag(text, offset, "CUnit") {
        let id = attr(tag, "id").unwrap_or_default().trim().to_string();
        let body_end = if closed {
            body_start
        } else {
            text[body_start..]
                .find("</CUnit>")
                .map(|pos| body_start + pos)
                .unwrap_or(body_start)
        };
        if !id.is_empty() {
            let mut cursor = body_start;
            while let Some((tag, next, _)) = opening_tag(text, cursor, "LayoutButtons") {
                if next > body_end {
                    break;
                }
                if let Some(face) = attr(tag, "Face")
                    .map(str::trim)
                    .filter(|face| !face.is_empty())
                {
                    let row = number(tag, "Row").unwrap_or(0).min(2);
                    let column = number(tag, "Column").unwrap_or(0).min(4);
                    units
                        .entry(id.clone())
                        .or_insert_with(|| (group.to_string(), BTreeMap::new()))
                        .1
                        .entry(face.to_string())
                        .or_insert(row * 5 + column);
                }
                cursor = next;
            }
        }
        offset = body_end.saturating_add(if closed { 0 } else { 8 });
        if offset >= text.len() {
            break;
        }
    }
}

fn group_of(path: &Path) -> String {
    for component in path.components().rev() {
        let name = component.as_os_str().to_string_lossy();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".sc2mod") || lower.ends_with(".sc2map") {
            return name[..name.len() - 7].to_string();
        }
    }
    "其他".to_string()
}

fn read_strings(root: &Path) -> Result<(HashMap<String, String>, HashMap<String, String>)> {
    let files = named_files(
        root,
        &["GameStrings.txt", "gamestrings.txt", "ObjectStrings.txt"],
    )?;
    let mut units = HashMap::new();
    let mut buttons = HashMap::new();
    for file in files {
        let (text, _) = hotkeys::read_with_bom(&file)?;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            if let Some(id) = key.strip_prefix("Unit/Name/") {
                units
                    .entry(id.trim().to_string())
                    .or_insert_with(|| value.to_string());
            } else if let Some(id) = key.strip_prefix("Button/Name/") {
                buttons
                    .entry(id.trim().to_string())
                    .or_insert_with(|| value.to_string());
            }
        }
    }
    Ok((units, buttons))
}

/// 解析战役单位与命令卡默认键。只返回至少有一个已定义按键的单位。
pub fn campaign_units(root: &Path) -> Result<Vec<CampaignUnit>> {
    if !root.is_dir() {
        return Err(Error::Parse(format!("战役目录不存在：{}", root.display())));
    }
    let entries = hotkeys::campaign_entries(root)?;
    let keys: HashMap<String, String> = entries
        .into_iter()
        .map(|entry| (entry.button, entry.key))
        .collect();
    let (unit_names, button_names) = read_strings(root)?;

    let mut grouped: BTreeMap<String, (String, BTreeMap<String, u16>)> = BTreeMap::new();
    for file in named_files(root, &["unitdata.xml"])? {
        let (text, _) = hotkeys::read_with_bom(&file)?;
        parse_units(&text, &group_of(&file), &mut grouped);
    }

    let mut units = Vec::new();
    for (id, (group, buttons)) in grouped {
        let mut commands: Vec<CampaignCommand> = buttons
            .into_iter()
            .filter_map(|(button, slot)| {
                let key = keys.get(&button)?.clone();
                Some(CampaignCommand {
                    name: button_names
                        .get(&button)
                        .cloned()
                        .unwrap_or_else(|| button.clone()),
                    button,
                    key,
                    slot,
                })
            })
            .collect();
        if commands.is_empty() {
            continue;
        }
        commands.sort_by(|left, right| {
            left.slot
                .cmp(&right.slot)
                .then_with(|| left.button.cmp(&right.button))
        });
        units.push(CampaignUnit {
            name: unit_names.get(&id).cloned().unwrap_or_else(|| id.clone()),
            id,
            group,
            commands,
        });
    }
    units.sort_by(|left, right| {
        left.group
            .cmp(&right.group)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn groups_buttons_by_unit_with_names_and_keys() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(
            &root.join("Mods/A/zhCN.SC2Data/LocalizedData/GameHotkeys.txt"),
            "Button/Hotkey/GaryStetmannOrb=T\r\nButton/Hotkey/Move=Z\r\n",
        );
        write(
            &root.join("Mods/A/zhCN.SC2Data/LocalizedData/GameStrings.txt"),
            "Unit/Name/GaryStetmann=盖瑞\r\nButton/Name/GaryStetmannOrb=伤害球\r\n",
        );
        write(
            &root.join("Mods/A.SC2Mod/Base.SC2Data/GameData/unitdata.xml"),
            "<CUnit id=\"GaryStetmann\"><CardLayouts>\r\n             <LayoutButtons Face=\"GaryStetmannOrb\" Row=\"2\" Column=\"0\"/>\r\n             <LayoutButtons Face=\"Move\" Row=\"0\" Column=\"1\"/>\r\n             </CardLayouts></CUnit>\r\n",
        );
        let units = campaign_units(root).unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].name, "盖瑞");
        assert_eq!(units[0].group, "A");
        assert_eq!(units[0].commands.len(), 2);
        assert_eq!(units[0].commands[0].button, "Move");
        assert_eq!(units[0].commands[0].slot, 1);
        assert_eq!(units[0].commands[1].name, "伤害球");
        assert_eq!(units[0].commands[1].key, "T");
        assert_eq!(units[0].commands[1].slot, 10);
    }

    #[test]
    fn skips_buttons_without_default_keys() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(&root.join("GameHotkeys.txt"), "Button/Hotkey/Known=Q\r\n");
        write(
            &root.join("unitdata.xml"),
            "<CUnit id=\"U\"><LayoutButtons Face=\"Known\" Row=\"0\" Column=\"0\"/>             <LayoutButtons Face=\"Unknown\" Row=\"0\" Column=\"1\"/></CUnit>",
        );
        let units = campaign_units(root).unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].commands.len(), 1);
        assert_eq!(units[0].commands[0].button, "Known");
    }
}
