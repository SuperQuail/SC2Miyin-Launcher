//! 区分按钮的默认键引用、绑定别名、单位别名和切换组。
use std::collections::BTreeMap;

use super::catalog::{Catalogs, Kind, Node};
use super::dependencies::Package;
use super::{DefaultSource, sources::MODE_SUFFIXES};

pub(super) struct Binding {
    pub key: String,
    pub source: DefaultSource,
    pub variants: BTreeMap<String, String>,
    pub binding_id: Option<String>,
    pub hotkey_set: Option<String>,
    pub uncertain: bool,
    pub declared_key: Option<String>,
    pub name: String,
}

pub(super) fn expand(value: &str, id: &str) -> String {
    value.replace("##id##", id)
}

pub(crate) fn order(path: &str) -> bool {
    let id = MODE_SUFFIXES
        .iter()
        .find_map(|suffix| path.strip_suffix(suffix))
        .unwrap_or(path);
    matches!(
        id,
        "Attack" | "Move" | "MoveHoldPosition" | "MovePatrol" | "Stop" | "Cancel" | "Rally"
    )
}

fn valid(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\', '=', '\r', '\n', '\0', '#', ';', '[', ']'])
}

fn alias(row: &Node, own: &str) -> String {
    let name = row.field("HotkeyAlias").unwrap_or(own);
    expand(name.strip_prefix("Button/Hotkey/").unwrap_or(name), own)
}

fn explicit_key<'a>(layers: &[&'a Package], reference: &str) -> Option<(&'a str, &'a Package)> {
    layers
        .iter()
        .rev()
        .find_map(|p| p.keys.get(reference).map(|k| (k.as_str(), *p)))
}

// 同一单位的所有按钮共用单位别名。每张有效卡只追踪一次，避免按技能反复合并父单位。
pub(super) fn caster(catalogs: &Catalogs<'_>, unit: &Node, id: &str) -> String {
    let mut caster = alias(unit, id);
    let mut chain = vec![id.to_owned()];
    while chain.last() != Some(&caster) {
        if chain.contains(&caster) || chain.len() >= 32 {
            caster.clear();
            break;
        }
        let Some(row) = catalogs.resolve(Kind::Unit, &caster) else {
            break;
        };
        if row.incomplete {
            caster.clear();
            break;
        }
        let next = alias(&row, &caster);
        chain.push(caster);
        caster = next;
    }
    caster
}

pub(super) fn resolve(
    layers: &[&Package],
    catalogs: &Catalogs<'_>,
    caster: &str,
    id: &str,
    face: &str,
) -> Binding {
    let button = catalogs.resolve(Kind::Button, face).unwrap_or_default();
    let mut target = button.clone();
    let mut name = face.to_owned();
    let mut universal = button.flag("Universal");
    let mut uncertain = button.incomplete || !valid(face) || !valid(id);
    let mut visited = Vec::new();
    loop {
        let next = alias(&target, &name);
        if next == name {
            break;
        }
        if !valid(&next) || visited.contains(&next) || visited.len() >= 32 {
            uncertain = true;
            break;
        }
        visited.push(name);
        name = next;
        let Some(link) = catalogs.resolve(Kind::Button, &name) else {
            break;
        };
        target = link;
        uncertain |= target.incomplete;
        universal |= target.flag("Universal");
    }
    uncertain |= !universal && !valid(caster);
    let binding_id = if universal {
        Some(name.clone())
    } else if name != face || (caster != id && valid(caster)) {
        Some(format!(
            "{name}/{}",
            if valid(caster) { caster } else { id }
        ))
    } else {
        None
    };

    let set = button
        .field("HotkeySet")
        .or_else(|| target.field("HotkeySet"))
        .filter(|s| !s.is_empty())
        .map(|s| expand(s, face));
    let value = expand(
        target.field("Hotkey").unwrap_or("Button/Hotkey/##id##"),
        &name,
    );
    let mut variants = BTreeMap::new();
    let mut origin = DefaultSource::Local;
    let mut fallback = false;
    let key = if let Some(key_id) = value.strip_prefix("Button/Hotkey/") {
        let mut selected = key_id;
        let mut found = explicit_key(layers, key_id);
        if found.is_none() && name != face && key_id == name {
            fallback = true;
            selected = face;
            found = explicit_key(layers, face);
        }
        for suffix in MODE_SUFFIXES {
            if let Some((alt, _)) = explicit_key(layers, &format!("{selected}{suffix}")) {
                variants.insert(suffix[1..].to_string(), alt.to_string());
            }
        }
        found.map(|(key, p)| {
            if p.game || selected != face || layers.last().is_some_and(|last| last.path != p.path) {
                origin = DefaultSource::Inherited;
            }
            key.to_string()
        })
    } else {
        (!value.contains(['/', '=', '\r', '\n', '#'])).then_some(value)
    };
    // 别名决定档案 ID。作者有时又给原按钮单独写了不同的键，保留两项证据以供实机核对。
    let declared_key = if name != face {
        let own = expand(
            button.field("Hotkey").unwrap_or("Button/Hotkey/##id##"),
            face,
        );
        let original = if let Some(id) = own.strip_prefix("Button/Hotkey/") {
            explicit_key(layers, id)
                .filter(|(_, p)| !p.game)
                .map(|(k, _)| k.to_owned())
        } else {
            Some(own)
        };
        original.filter(|s| Some(s) != key.as_ref())
    } else {
        None
    };
    let source = match &key {
        None => DefaultSource::Unknown,
        Some(k) if k.is_empty() && fallback => DefaultSource::Unknown,
        Some(k) if k.is_empty() => DefaultSource::Unbound,
        _ => origin,
    };
    let label = expand(button.field("Name").unwrap_or("Button/Name/##id##"), face);
    let label = label.strip_prefix("Button/Name/").unwrap_or(face);
    let name = layers
        .iter()
        .rev()
        .find_map(|p| p.buttons.get(label))
        .cloned()
        .unwrap_or_else(|| face.to_string());
    Binding {
        key: key.unwrap_or_default(),
        source,
        binding_id,
        hotkey_set: set,
        uncertain,
        variants,
        name,
        declared_key,
    }
}
