//! 读取单位命令卡，同时支持 XML 属性和编辑器导出的嵌套 value 节点。
use super::{CommandPosition, attr, raw_attr};
use crate::error::{Error, Result};
use quick_xml::{Reader, events::Event};
use std::collections::BTreeMap;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Layouts {
    active: Vec<CommandPosition>,
    menus: Vec<CommandPosition>,
    inherited: Vec<CommandPosition>,
    passive: bool,
}

impl Layouts {
    pub fn merge(&mut self, other: Self) {
        self.passive |= other.passive;
        self.active.extend(other.active);
        self.menus.extend(other.menus);
        self.inherited.extend(other.inherited);
    }

    pub fn positions(mut self, has_key: bool, declared: bool, face: &str) -> Vec<CommandPosition> {
        // 战役未自定义的通用操作由基础页管理。不要给每个单位添加一套空的移动、攻击和取消。
        if !declared
            && matches!(
                face,
                "Move"
                    | "Stop"
                    | "MoveHoldPosition"
                    | "MovePatrol"
                    | "Attack"
                    | "AcquireMove"
                    | "AttackBuilding"
                    | "AttackWorker"
                    | "Cancel"
                    | "CancelBuilding"
                    | "Rally"
                    | "Halt"
                    | "ReturnCargo"
            )
        {
            return Vec::new();
        }
        if declared {
            self.active.extend(self.menus);
        }
        // 局部地图常只覆盖 Face 或格位，不可用这种记录把显式被动重新变成主动。
        if has_key && !self.passive {
            self.active.extend(self.inherited);
        }
        let mut seen = std::collections::HashSet::new();
        self.active
            .retain(|pos| seen.insert((pos.card.clone(), pos.slot)));
        self.active
    }
}

pub(super) type Units = BTreeMap<String, (String, BTreeMap<String, Layouts>)>;

#[derive(Default)]
struct Button {
    face: Option<String>,
    kind: Option<String>,
    ability: Option<String>,
    row: Option<String>,
    column: Option<String>,
}

impl Button {
    fn insert(self, units: &mut Units, group: &str, unit: &str, card: &str) {
        let Some(face) = self.face else { return };
        let buttons = &mut units
            .entry(unit.to_owned())
            .or_insert_with(|| (group.to_owned(), BTreeMap::new()))
            .1;
        let layouts = buttons.entry(face).or_default();
        let positions = match self.kind.as_deref() {
            Some("Passive") => {
                layouts.passive = true;
                return;
            }
            Some("Submenu" | "CancelSubmenu" | "SelectBuilder" | "SelectLarva") => {
                &mut layouts.menus
            }
            // 未写 AbilCmd 时可能来自父级。显式清空或占位值则没有可执行命令。
            _ if matches!(self.ability.as_deref(), Some("" | "255,255" | "255")) => return,
            Some("AbilCmd") => &mut layouts.active,
            None if self.ability.is_some() => &mut layouts.active,
            None => &mut layouts.inherited,
            _ => return,
        };
        let number = |value: Option<String>| value.and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
        let slot = number(self.row).min(2) * 5 + number(self.column).min(4);
        positions.push(CommandPosition {
            card: card.to_owned(),
            slot,
        });
    }
}

pub(super) fn parse(text: &str, group: &str) -> Result<Units> {
    let mut units = Units::new();
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut unit = None;
    let mut card = String::from("0");
    let mut ordinal = 0;
    let mut removed = false;
    let mut button = None;
    loop {
        match reader
            .read_event()
            .map_err(|error| Error::Parse(format!("{group} 的单位表格式错误：{error}")))?
        {
            Event::Start(tag) => match tag.name().as_ref() {
                b"CUnit" => {
                    unit = attr(&tag, b"id")
                        .filter(|_| attr(&tag, b"removed").as_deref() != Some("1"));
                    ordinal = 0;
                }
                b"CardLayouts" => {
                    removed = attr(&tag, b"removed").as_deref() == Some("1");
                    card = attr(&tag, b"CardId")
                        .or_else(|| attr(&tag, b"index"))
                        .unwrap_or_else(|| ordinal.to_string());
                    ordinal += 1;
                }
                b"CardId" => {
                    if let Some(id) = attr(&tag, b"value") {
                        card = id;
                    }
                }
                b"LayoutButtons"
                    if unit.is_some()
                        && !removed
                        && attr(&tag, b"removed").as_deref() != Some("1") =>
                {
                    button = Some(Button {
                        face: attr(&tag, b"Face"),
                        kind: attr(&tag, b"Type"),
                        ability: raw_attr(&tag, b"AbilCmd"),
                        row: attr(&tag, b"Row"),
                        column: attr(&tag, b"Column"),
                    });
                }
                name => {
                    let Some(current) = button.as_mut() else {
                        continue;
                    };
                    let field = match name {
                        b"Face" => &mut current.face,
                        b"Type" => &mut current.kind,
                        b"AbilCmd" => {
                            current.ability = Some(attr(&tag, b"value").unwrap_or_default());
                            continue;
                        }
                        b"Row" => &mut current.row,
                        b"Column" => &mut current.column,
                        _ => continue,
                    };
                    *field = attr(&tag, b"value");
                }
            },
            Event::End(tag) => match tag.name().as_ref() {
                b"LayoutButtons" => {
                    if let (Some(b), Some(id)) = (button.take(), unit.as_deref()) {
                        b.insert(&mut units, group, id, &card);
                    }
                }
                b"CardLayouts" => {
                    removed = false;
                    card = String::from("0");
                }
                b"CUnit" => unit = None,
                _ => {}
            },
            Event::Eof if unit.is_some() => {
                return Err(Error::Parse(format!("{group} 的单位表不完整")));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(units)
}
