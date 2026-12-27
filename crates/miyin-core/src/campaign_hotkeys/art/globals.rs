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
}

fn parse(keys: &mut BTreeMap<String, GlobalKey>, text: &str, names: bool) {
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((path, value)) = line
            .strip_prefix("UI/Hotkey/")
            .and_then(|s| s.split_once('='))
        else {
            continue;
        };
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
        if path.contains('/') || path.is_empty() {
            continue;
        }
        let (id, suffix) = path.rsplit_once('_').unwrap_or((path, ""));
        let key = keys.entry(id.into()).or_insert_with(|| GlobalKey {
            id: id.into(),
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

pub(super) fn read(storage: &Storage) -> Vec<GlobalKey> {
    let mut rows = BTreeMap::new();
    for (name, labels) in [("gamehotkeys", false), ("gamestrings", true)] {
        for module in ["core", "liberty", "swarm", "void"] {
            for locale in ["zhcn", "enus"] {
                let path =
                    format!("mods/{module}.sc2mod/{locale}.sc2data/localizeddata/{name}.txt");
                if let Some(data) = storage.read_file(&path) {
                    parse(&mut rows, &String::from_utf8_lossy(&data), labels);
                    break;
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
            "\u{feff}UI/Hotkey/Recall9=9 /// 9\nUI/Hotkey/Recall9_NRS=Minus /// Minus\nButton/Hotkey/Fire=T\nUI/Hotkey/Recall9_USD=",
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
        assert_eq!(row.variants["NRS"], "Minus");
        assert_eq!(row.variants["USD"], "");
    }
}
