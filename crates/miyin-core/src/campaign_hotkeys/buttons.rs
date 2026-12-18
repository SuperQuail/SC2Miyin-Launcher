//! 按钮定义中的默认键引用、玩家档案别名和切换组是三种不同的字段。
use super::{Kind, Source, attr, raw_attr};
use quick_xml::{Reader, events::Event};
use std::collections::HashMap;

#[derive(Default)]
struct Button {
    parent: Option<String>,
    hotkey: Option<String>,
    alias: Option<String>,
    universal: Option<String>,
    set: Option<String>,
}

impl Button {
    fn inherit(&mut self, base: Self) {
        self.parent = self.parent.take().or(base.parent);
        self.hotkey = self.hotkey.take().or(base.hotkey);
        self.alias = self.alias.take().or(base.alias);
        self.universal = self.universal.take().or(base.universal);
        self.set = self.set.take().or(base.set);
    }
}

fn parse(text: &str) -> Option<Vec<(String, Button)>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut buttons = Vec::new();
    let mut current = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) if tag.name().as_ref() == b"CButton" => {
                current = attr(&tag, b"id").map(|id| {
                    (
                        id,
                        Button {
                            parent: attr(&tag, b"parent"),
                            hotkey: raw_attr(&tag, b"Hotkey"),
                            alias: raw_attr(&tag, b"HotkeyAlias"),
                            universal: raw_attr(&tag, b"Universal"),
                            set: raw_attr(&tag, b"HotkeySet"),
                        },
                    )
                });
            }
            Event::Start(tag) => {
                let Some((_, button)) = current.as_mut() else {
                    continue;
                };
                let field = match tag.name().as_ref() {
                    b"Hotkey" => &mut button.hotkey,
                    b"HotkeyAlias" => &mut button.alias,
                    b"Universal" => &mut button.universal,
                    b"HotkeySet" => &mut button.set,
                    _ => continue,
                };
                *field = Some(attr(&tag, b"value").unwrap_or_default());
            }
            Event::End(tag) if tag.name().as_ref() == b"CButton" => {
                if let Some(button) = current.take() {
                    buttons.push(button);
                }
            }
            Event::Eof => return current.is_none().then_some(buttons),
            _ => {}
        }
    }
}

#[derive(Default)]
pub(super) struct Buttons(HashMap<String, Button>);

pub(super) struct Binding {
    pub key: Option<String>,
    pub binding_id: Option<String>,
    pub hotkey_set: Option<String>,
}

impl Buttons {
    pub fn read(sources: &[Source]) -> Self {
        let mut buttons = Self::default();
        for source in sources.iter().filter(|s| s.kind == Kind::Buttons) {
            if let Some(rows) = parse(source.body()) {
                for (id, rule) in rows {
                    buttons.0.entry(id).or_default().inherit(rule);
                }
            }
        }
        buttons
    }

    pub fn contains(&self, face: &str) -> bool {
        self.0.contains_key(face)
    }

    pub fn resolve(&self, keys: &HashMap<String, String>, unit: &str, face: &str) -> Binding {
        let mut id = face;
        let (mut hotkey, mut alias, mut universal, mut set) = (None, None, None, None);
        // 归档中的 parent 可能自指或形成环。只继承明确写出的属性。
        let mut visited = Vec::new();
        while let Some(rule) = self.0.get(id) {
            if visited.len() >= 32 || visited.contains(&id) {
                break;
            }
            visited.push(id);
            hotkey = hotkey.or(rule.hotkey.as_deref());
            alias = alias.or(rule.alias.as_deref());
            universal = universal.or(rule.universal.as_deref());
            set = set.or(rule.set.as_deref());
            let Some(parent) = rule.parent.as_deref() else {
                break;
            };
            id = parent;
        }
        let alias = alias
            .map(|v| v.strip_prefix("Button/Hotkey/").unwrap_or(v))
            .filter(|v| !v.is_empty() && !v.contains(['/', '=', '\n', '\r', '#', ';', '[', ']']))
            .unwrap_or(face);
        let binding_id = if universal == Some("1") {
            Some(alias.to_owned())
        } else if alias != face {
            Some(format!("{alias}/{unit}"))
        } else {
            None
        };
        let key = hotkey
            .and_then(|value| {
                if let Some(reference) = value.strip_prefix("Button/Hotkey/") {
                    keys.get(reference).cloned()
                } else {
                    (!value.contains(['/', '=', '\r', '\n'])).then(|| value.to_owned())
                }
            })
            .or_else(|| keys.get(face).cloned())
            .or_else(|| keys.get(alias).cloned());
        Binding {
            key,
            binding_id,
            hotkey_set: set.filter(|s| !s.is_empty()).map(str::to_owned),
        }
    }
}
