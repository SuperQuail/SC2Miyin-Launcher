//! 从已安装游戏读取 UI/Hotkey 的默认组合与中文名称。玩家改键仍由界面按档案覆盖。

use std::collections::BTreeMap;

use serde::Serialize;
use whiteout::casc::Storage;

#[derive(Clone, Default, Serialize)]
pub struct GlobalKey {
    pub id: String,
    pub name: String,
    pub value: String,
    pub variants: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub command: bool,
}

fn parse(keys: &mut BTreeMap<String, GlobalKey>, text: &str, names: bool) {
    for line in text.trim_start_matches('\u{feff}').lines() {
        let command = line.starts_with("Button/Hotkey/");
        let Some((path, value)) = line
            .strip_prefix("UI/Hotkey/")
            .or_else(|| line.strip_prefix("Button/Hotkey/"))
            .and_then(|s| s.split_once('='))
        else {
            continue;
        };
        if command && (names || !super::super::buttons::order(path)) {
            continue;
        }
        let value = value.split("///").next().unwrap_or_default().trim();
        if names {
            if let Some(key) = path
                .strip_prefix("Name/")
                .and_then(|s| s.rsplit_once('/'))
                .and_then(|(_, id)| keys.get_mut(id))
            {
                key.name = value.to_string();
            }
            continue;
        }
        if path.contains('/') || path.is_empty() || super::super::sources::other_layout(path) {
            continue;
        }
        let (id, suffix) = super::super::sources::MODE_SUFFIXES
            .iter()
            .find_map(|s| path.strip_suffix(s).map(|name| (name, &s[1..])))
            .unwrap_or((path, ""));
        let key = keys.entry(id.into()).or_insert_with(|| GlobalKey {
            id: id.into(),
            command,
            ..GlobalKey::default()
        });
        if suffix.is_empty() {
            key.value = value.to_string();
        } else {
            key.variants
                .insert(suffix.to_ascii_uppercase(), value.to_string());
        }
    }
}

pub(super) fn read(storage: &Storage, locale: &str) -> Vec<GlobalKey> {
    let mut rows = BTreeMap::new();
    for (name, labels) in [("gamehotkeys", false), ("gamestrings", true)] {
        for module in ["core", "liberty", "swarm", "void"] {
            for locale in ["enus", locale] {
                let path =
                    format!("mods/{module}.sc2mod/{locale}.sc2data/localizeddata/{name}.txt");
                if let Some(data) = storage.read_file(&path) {
                    parse(&mut rows, &String::from_utf8_lossy(&data), labels);
                }
            }
        }
    }
    rows.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_suffixes_and_excludes_unit_commands() {
        let mut rows = BTreeMap::new();
        parse(
            &mut rows,
            "\u{feff}UI/Hotkey/Recall9=9 /// 9\nUI/Hotkey/Recall9_NRS=Minus /// Minus\nButton/Hotkey/Fire=T\nUI/Hotkey/Recall9_USD=\nUI/Hotkey/Recall9_GRS=3\nUI/Hotkey/CommandButton00_GLS=Q",
            false,
        );
        parse(
            &mut rows,
            "UI/Hotkey/Name/12/Recall9=选择编组9\nUI/Hotkey/Tooltip/Recall9=tooltip",
            true,
        );
        assert_eq!(rows.len(), 1);
        let row = &rows["Recall9"];
        assert_eq!(row.name, "选择编组9");
        assert_eq!(row.value, "9");
        assert_eq!(row.variants.len(), 2);
        assert_eq!(row.variants["NRS"], "Minus");
        assert_eq!(row.variants["USD"], "");
    }
}
