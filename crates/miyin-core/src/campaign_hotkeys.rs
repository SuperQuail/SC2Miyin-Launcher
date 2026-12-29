//! 战役单位的命令卡：把 `unitdata.xml` 里的按钮按单位归组，配上 `GameHotkeys.txt` 的默认键。
//!
//! 战役文件只读。可选索引保存在启动器的缓存目录中，玩家热键档不参与索引。

use std::collections::HashMap;
use std::path::Path;

use quick_xml::events::BytesStart;
use serde::{Deserialize, Serialize};

use crate::error::Result;

pub mod art;
mod buttons;
pub(crate) use buttons::order as is_shared_order;
mod cache;
mod catalog;
mod dependencies;
mod layouts;
pub(crate) mod mpq;
mod requirements;
mod selection;
pub(crate) mod sources;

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
    /// 同名单位的有效命令卡因地图而异时使用；写档和图标仍使用原始 ID。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// 共享这份完整命令卡的关卡，空列表代表包内的独立模组。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<String>,
    /// 本关对 UI/Hotkey 的覆盖。玩家档覆盖它们。
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub globals: std::collections::BTreeMap<String, String>,
    /// 各页中由被动、菜单等占据的格位，不能据此推断其他单位的技能会显示。
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub occupied: std::collections::BTreeMap<String, Vec<u16>>,
    pub commands: Vec<CampaignCommand>,
}

/// 尚未叠加玩家档案和草稿的默认键状态。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultSource {
    /// 当前定义直接指定。
    Local,
    /// 来自上游表、别名或引用。
    Inherited,
    /// 游戏数据显式留空。
    Unbound,
    /// 没有足够证据判定默认值。
    #[default]
    Unknown,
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
    /// 未解析与确认留空不能混用。
    #[serde(default)]
    pub source: DefaultSource,
    /// 作者显式提供且与别名不同的原按钮默认键，仅用于核对。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_key: Option<String>,
    /// 当前资料片和关卡提供的字母布局变体。
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub variants: std::collections::BTreeMap<String, String>,
    /// 编辑器未给出唯一可写别名时只能核对。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncertain_binding: bool,
}

/// 记录命令所属卡页、位置和混编时的可见性依据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandPosition {
    /// 卡页标识，未命名时使用页序号。
    pub card: String,
    /// 页名由作者决定，不能用数字或字符串形式推断其是否为主卡。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub submenu: bool,
    /// 格位 0–14。
    pub slot: u16,
    /// 展开后的技能 ID 和命令索引。是否可用另看 review。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// 条件不能静态确认时只展示，不自动改键。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// 使按钮可见、可用的必要条件，! 表示反向判断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// 该技能具有明确的群选指令，且已挂在单位上。
    #[serde(default)]
    pub selection: bool,
    /// 该格与游戏基础命令卡相同，没有局部技能、格位或键表改动。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stock: bool,
    /// 变形能力的目标单位。相互变形的一对命令是同一操作的两个方向。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morph: Option<String>,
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

fn names(text: &str) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut units = HashMap::new();
    let mut buttons = HashMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.split("///").next().unwrap_or_default().trim();
        if value.is_empty() {
            continue;
        }
        if let Some(id) = key.strip_prefix("Unit/Name/") {
            units.insert(id.trim().into(), value.into());
        } else if let Some(id) = key.strip_prefix("Button/Name/") {
            buttons.insert(id.trim().into(), value.into());
        }
    }
    (units, buttons)
}

/// 解析战役中的可编辑命令，不产生缓存文件。
pub fn campaign_units(root: &Path) -> Result<Vec<CampaignUnit>> {
    cache::load(root, None, false, None, None)
}

/// 缓存战役的命令卡及默认键。cache_dir 为启动器的数据缓存目录。
pub fn campaign_units_cached(root: &Path, cache_dir: &Path) -> Result<Vec<CampaignUnit>> {
    cache::load(root, Some(cache_dir), false, None, None)
}

/// 手动重新读取所有命令卡，用于替换包后文件大小和时间戳均未改变的情况。
pub fn rebuild_campaign_units(root: &Path, cache_dir: &Path) -> Result<Vec<CampaignUnit>> {
    cache::load(root, Some(cache_dir), true, None, None)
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
