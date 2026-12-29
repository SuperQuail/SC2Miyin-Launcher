//! 战役单位的命令卡：把 `unitdata.xml` 里的按钮按单位归组，配上 `GameHotkeys.txt` 的默认键。
//!
//! 战役文件只读。可选索引保存在启动器的缓存目录中，玩家热键档不参与索引。

use std::collections::HashMap;
use std::path::Path;

use quick_xml::events::BytesStart;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub mod art;
mod buttons;
mod cache;
mod layouts;
pub(crate) mod mpq;
mod selection;
pub(crate) mod sources;
use cache::Table;
use layouts::Units;
use sources::{Kind, Source};

/// 一个战役单位及其命令卡上的按键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignUnit {
    pub id: String,
    pub name: String,
    /// 来源模组/地图（例如 `XMStetmann`），用于单位分组筛选。
    pub group: String,
    /// 选中时所在的 Tab 子组。省略时为自身，空串表示禁止推断混编同屏。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subgroup: Option<String>,
    pub commands: Vec<CampaignCommand>,
}

/// 命令卡上的一格：按钮、按钮名、默认键、行列（行 0-2，列 0-4）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignCommand {
    pub button: String,
    pub name: String,
    pub key: String,
    pub slot: u16,
    /// 同一按钮可能参与多张命令卡。slot 保留首个显示位置。
    #[serde(default)]
    pub positions: Vec<CommandPosition>,
    /// 按钮有专门的别名或通用绑定时使用的档案条目。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding_id: Option<String>,
    /// 切换命令共用的热键组，与实际按键不同。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey_set: Option<String>,
    /// 包内没有提供可解析的默认键，与显式留空区分。
    #[serde(default)]
    pub missing_default: bool,
}

/// 记录命令所属卡页、位置和混编时的可见性依据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandPosition {
    /// 卡页标识，未命名时使用页序号。
    pub card: String,
    /// 格位 0–14。
    pub slot: u16,
    /// 仅当布局给出了明确、可直接操作的技能命令时用于混编比较。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// 地图独有的按钮只在该地图中参与混编比较。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    /// 局部覆盖时保留缺少的行列，读取游戏资源后再确认位置。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) inherit: Option<layouts::Inherited>,
}

fn raw_attr(tag: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    let attr = tag.try_get_attribute(name).ok()??;
    let value = attr.decode_and_unescape_value(tag.decoder()).ok()?;
    Some(value.trim().to_string())
}

fn attr(tag: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    raw_attr(tag, name).filter(|s| !s.is_empty())
}

fn group_of(path: &Path) -> String {
    for component in path.components().rev() {
        let name = component.as_os_str().to_string_lossy();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".sc2mod")
            || lower.ends_with(".sc2map")
            || lower.ends_with(".sc2campaign")
        {
            return name
                .rsplit_once('.')
                .map(|(stem, _)| stem.to_string())
                .unwrap_or_default();
        }
    }
    "其他".to_string()
}

fn read_strings(sources: &[Source]) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut units = HashMap::new();
    let mut buttons = HashMap::new();
    for source in sources.iter().filter(|s| s.kind == Kind::Strings) {
        for line in source.body().lines() {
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
    (units, buttons)
}

/// 解析战役中的可编辑命令，不产生缓存文件。
pub fn campaign_units(root: &Path) -> Result<Vec<CampaignUnit>> {
    cache::load(root, None, false)
}

/// 缓存战役的命令卡及默认键。cache_dir 为启动器的数据缓存目录。
pub fn campaign_units_cached(root: &Path, cache_dir: &Path) -> Result<Vec<CampaignUnit>> {
    cache::load(root, Some(cache_dir), false)
}

/// 手动重新读取所有命令卡，用于替换包后文件大小和时间戳均未改变的情况。
pub fn rebuild_campaign_units(root: &Path, cache_dir: &Path) -> Result<Vec<CampaignUnit>> {
    cache::load(root, Some(cache_dir), true)
}

fn assemble(tables: impl Iterator<Item = Table>) -> Result<Vec<CampaignUnit>> {
    let mut keys = HashMap::new();
    let mut unit_names = HashMap::new();
    let mut button_names = HashMap::new();
    let mut definitions = buttons::Buttons::default();
    let mut grouped = Units::default();
    let mut restricted = selection::Restrictions::default();
    let mut failure = None;
    for table in tables {
        match table {
            Table::Keys(rows) => {
                for (id, key) in rows {
                    keys.entry(id).or_insert(key);
                }
            }
            Table::Names(units, buttons) => {
                for (id, name) in units {
                    unit_names.entry(id).or_insert(name);
                }
                for (id, name) in buttons {
                    button_names.entry(id).or_insert(name);
                }
            }
            Table::Buttons(rows) => definitions.extend(rows),
            Table::Restricted(commands) => restricted.extend(commands),
            Table::Units(part) => {
                grouped.subgroups.extend(part.subgroups);
                for (unit, (group, buttons)) in part.rows {
                    let (_, dest) = grouped
                        .rows
                        .entry(unit)
                        .or_insert_with(|| (group, Default::default()));
                    for (button, layouts) in buttons {
                        dest.entry(button).or_default().merge(layouts);
                    }
                }
            }
            Table::Invalid(message) => {
                failure.get_or_insert(Error::Parse(message));
            }
        }
    }

    let mut units = Vec::new();
    for (id, (group, buttons)) in grouped.rows {
        let mut commands: Vec<CampaignCommand> = buttons
            .into_iter()
            .filter_map(|(button, layouts)| {
                let binding = definitions.resolve(&keys, &id, &button);
                let has_key = binding.key.is_some();
                let declared =
                    has_key || definitions.contains(&button) || button_names.contains_key(&button);
                let mut positions = layouts.positions(has_key, declared, &button);
                for pos in &mut positions {
                    restricted.apply(pos);
                }
                let slot = positions.first()?.slot;
                Some(CampaignCommand {
                    name: button_names
                        .get(&button)
                        .cloned()
                        .unwrap_or_else(|| button.clone()),
                    button,
                    key: binding.key.unwrap_or_default(),
                    slot,
                    positions,
                    binding_id: binding.binding_id,
                    hotkey_set: binding.hotkey_set,
                    missing_default: !has_key,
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
            subgroup: grouped.subgroups.resolve(&id),
            name: unit_names.get(&id).cloned().unwrap_or_else(|| id.clone()),
            id,
            group,
            commands,
        });
    }
    if let Some(error) = failure
        && units.is_empty()
    {
        return Err(error);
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
    fn keeps_valid_mod_and_discards_a_broken_map_as_a_whole() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        write(&root.join("GameHotkeys.txt"), "Button/Hotkey/C=E\n");
        write(
            &root.join("Bad.SC2Map/UnitData.xml"),
            "<CUnit id='Bad'><LayoutButtons Face='C'/></Type>",
        );
        assert!(campaign_units(root).is_err());
        write(
            &root.join("Good.SC2Mod/UnitData.xml"),
            "<CUnit id='Good'><LayoutButtons Face='C'/></CUnit>",
        );
        std::fs::write(root.join("GameStrings.txt"), [0xff, 0xff]).unwrap();
        let units = campaign_units(root).unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].name, "Good");
    }

    #[test]
    fn skips_bare_faces_without_an_action_or_key() {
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
