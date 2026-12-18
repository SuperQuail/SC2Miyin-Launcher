//! 战役单位的命令卡：把 `unitdata.xml` 里的按钮按单位归组，配上 `GameHotkeys.txt` 的默认键。
//!
//! 只读；写回仍走用户热键档。

use std::collections::HashMap;
use std::path::Path;

use quick_xml::events::BytesStart;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

mod buttons;
mod layouts;
mod mpq;
pub(crate) mod sources;
use layouts::Units;
use sources::{Kind, Source};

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

/// 作用域为当前单位，同一张命令卡的不同格位才比较快捷键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandPosition {
    /// 卡页标识，未命名时使用页序号。
    pub card: String,
    /// 格位 0–14。
    pub slot: u16,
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

/// 解析战役里可编辑的命令卡按钮。主动命令缺少默认键时仍允许绑定。
pub fn campaign_units(root: &Path) -> Result<Vec<CampaignUnit>> {
    if !root.is_dir() {
        return Err(Error::Parse(format!("战役目录不存在：{}", root.display())));
    }
    let sources = sources::scan(root, false)?;
    let entries = sources::entries(&sources);
    let keys: HashMap<String, String> = entries
        .into_iter()
        .map(|entry| (entry.button, entry.key))
        .collect();
    let (unit_names, button_names) = read_strings(&sources);
    let definitions = buttons::Buttons::read(&sources);
    let mut grouped = Units::new();
    let mut failure = None;
    for source in sources.iter().filter(|s| s.kind == Kind::Units) {
        // 一个地图的 XML 损坏时，跳过整份表，不把解析到一半的命令混入其他模组。
        let part = match layouts::parse(source.body(), &group_of(&source.path)) {
            Ok(part) => part,
            Err(error) => {
                failure.get_or_insert(error);
                continue;
            }
        };
        for (unit, (group, buttons)) in part {
            let (_, dest) = grouped
                .entry(unit)
                .or_insert_with(|| (group, Default::default()));
            for (button, layouts) in buttons {
                dest.entry(button).or_default().merge(layouts);
            }
        }
    }

    let mut units = Vec::new();
    for (id, (group, buttons)) in grouped {
        let mut commands: Vec<CampaignCommand> = buttons
            .into_iter()
            .filter_map(|(button, layouts)| {
                let binding = definitions.resolve(&keys, &id, &button);
                let has_key = binding.key.is_some();
                let declared =
                    has_key || definitions.contains(&button) || button_names.contains_key(&button);
                let positions = layouts.positions(has_key, declared, &button);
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
