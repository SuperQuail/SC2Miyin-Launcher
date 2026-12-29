//! 读取单位命令卡，同时支持 XML 属性和编辑器导出的嵌套 value 节点。
use super::{
    CommandPosition, attr, raw_attr,
    selection::{self, Subgroups},
};
use crate::error::{Error, Result};
use quick_xml::{Reader, events::Event};
use std::collections::BTreeMap;
use std::path::Path;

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
        self.active.retain(|pos| {
            seen.insert((
                pos.card.clone(),
                pos.slot,
                pos.inherit,
                pos.action.clone(),
                pos.map.clone(),
            ))
        });
        self.active
    }
}

type Rows = BTreeMap<String, (String, BTreeMap<String, Layouts>)>;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Units {
    pub rows: Rows,
    pub subgroups: Subgroups,
}

#[derive(Default)]
struct Button {
    index: Option<u16>,
    face: Option<String>,
    kind: Option<String>,
    ability: Option<String>,
    gated: bool,
    row: Option<String>,
    column: Option<String>,
}

impl Button {
    fn position(&self, card: &str) -> CommandPosition {
        let parse = |s: &Option<String>| s.as_deref().and_then(|s| s.parse::<u16>().ok());
        let row = parse(&self.row).map(|v| v.min(2));
        let column = parse(&self.column).map(|v| v.min(4));
        CommandPosition {
            card: card.to_owned(),
            action: None,
            map: None,
            slot: row.unwrap_or_default() * 5 + column.unwrap_or_default(),
            inherit: self
                .index
                .filter(|_| row.is_none() || column.is_none())
                .map(|index| Inherited { index, row, column }),
        }
    }

    fn insert(self, units: &mut Rows, group: &str, unit: &str, card: &str, map: Option<&str>) {
        let mut position = self.position(card);
        position.map = map.map(str::to_owned);
        if !self.gated && matches!(self.kind.as_deref(), Some("AbilCmd") | None) {
            position.action = self.ability.clone().filter(|s| {
                s.split_once(',').is_some_and(|(ability, cmd)| {
                    !ability.is_empty() && !cmd.is_empty() && cmd != "255" && ability != "255"
                })
            });
        }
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
        positions.push(position);
    }
}

pub(super) fn parse(text: &str, group: &str, path: &Path) -> Result<Units> {
    let map = path
        .ancestors()
        .find(|p| {
            p.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("sc2map"))
        })
        .map(|p| p.to_string_lossy().replace('\\', "/"));
    let mut rows = Rows::new();
    let mut subgroups = visit(text, group, |id, card, b| {
        b.insert(&mut rows, group, id, card, map.as_deref())
    })?;
    if map.is_some() {
        subgroups.mark_map_rules();
    }
    Ok(Units { rows, subgroups })
}

fn visit(text: &str, group: &str, mut push: impl FnMut(&str, &str, Button)) -> Result<Subgroups> {
    let mut subgroups = Subgroups::default();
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
                    if let Some(id) = &unit {
                        subgroups.read(id, &tag);
                    }
                    ordinal = 0;
                }
                b"SubgroupAlias" | b"Flags" if button.is_none() => {
                    if let Some(id) = &unit {
                        subgroups.read(id, &tag);
                    }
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
                        index: attr(&tag, b"index").and_then(|s| s.parse().ok()),
                        face: attr(&tag, b"Face"),
                        kind: attr(&tag, b"Type"),
                        ability: raw_attr(&tag, b"AbilCmd"),
                        gated: selection::gated(&tag),
                        row: attr(&tag, b"Row"),
                        column: attr(&tag, b"Column"),
                    });
                }
                name => {
                    let Some(current) = button.as_mut() else {
                        continue;
                    };
                    current.gated |= selection::gate_field(&tag);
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
                        push(id, &card, b);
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
    Ok(subgroups)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) struct Inherited {
    index: u16,
    row: Option<u16>,
    column: Option<u16>,
}

impl Inherited {
    fn resolve(&self, slot: u16) -> u16 {
        self.row.unwrap_or(slot / 5) * 5 + self.column.unwrap_or(slot % 5)
    }
}

/// index 是父卡上的条目序号，不是屏幕格位。包含取消、被动等不可编辑的条目。
#[derive(Default)]
pub(super) struct BaseCards {
    cards: BTreeMap<String, BTreeMap<String, Vec<Option<u16>>>>,
    subgroups: Subgroups,
    restricted: selection::Restrictions,
}

impl BaseCards {
    pub fn extend(&mut self, text: &str) -> Result<()> {
        let subgroups = visit(text, "游戏", |id, card, button| {
            let positions = self
                .cards
                .entry(id.to_owned())
                .or_default()
                .entry(card.to_owned())
                .or_default();
            let index = button.index.map_or(positions.len(), usize::from);
            if index >= 256 {
                return;
            }
            if positions.len() <= index {
                positions.resize(index + 1, None);
            }
            let pos = button.position(card);
            positions[index] = match pos.inherit {
                Some(patch) => positions[index].map(|base| patch.resolve(base)),
                None => Some(pos.slot),
            };
        })?;
        self.subgroups.extend(subgroups);
        Ok(())
    }

    pub fn extend_abilities(&mut self, text: &str) {
        self.restricted.extend(selection::Restrictions::parse(text));
    }

    pub fn resolve(&self, units: &mut [super::CampaignUnit]) {
        for unit in units {
            if unit.subgroup.is_none() {
                unit.subgroup = self.subgroups.resolve(&unit.id);
            }
            let cards = self.cards.get(&unit.id);
            for command in &mut unit.commands {
                for pos in &mut command.positions {
                    self.restricted.apply(pos);
                    let Some(patch) = pos.inherit else { continue };
                    let base = cards
                        .and_then(|c| c.get(&pos.card))
                        .and_then(|row| row.get(usize::from(patch.index)));
                    if let Some(Some(slot)) = base {
                        pos.slot = patch.resolve(*slot);
                        pos.inherit = None;
                    }
                }
                if let Some(first) = command.positions.first() {
                    command.slot = first.slot;
                }
            }
            unit.commands.sort_by_key(|command| command.slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherits_by_button_index_including_passives_and_keeps_explicit_coordinates() {
        let mut cards = BaseCards::default();
        cards
            .extend(
                r#"<Catalog><CUnit id="Building"><CardLayouts>
          <LayoutButtons Face="Passive" Type="Passive" Row="0" Column="0"/>
          <LayoutButtons Face="Ship" Type="AbilCmd" Row="1" Column="3"/>
        </CardLayouts></CUnit></Catalog>"#,
            )
            .unwrap();
        let local = parse(
            r#"<Catalog><CUnit id="Building"><CardLayouts index="0">
          <LayoutButtons index="1" Face="NewShip" AbilCmd="Train,1"/>
          <LayoutButtons index="1" Face="MovedShip" AbilCmd="Train,2" Row="2"/>
          <LayoutButtons index="1" Face="Explicit" AbilCmd="Train,3" Row="0" Column="0"/>
          <LayoutButtons index="8" Face="Other" AbilCmd="Train,4"/>
        </CardLayouts></CUnit></Catalog>"#,
            "fixture",
            Path::new("unitdata.xml"),
        )
        .unwrap();
        let mut units =
            super::super::assemble([super::super::Table::Units(local)].into_iter()).unwrap();
        cards.resolve(&mut units);
        let by_id = |id| units[0].commands.iter().find(|c| c.button == id).unwrap();
        assert_eq!(by_id("NewShip").slot, 8);
        assert_eq!(by_id("MovedShip").slot, 13);
        assert_eq!(by_id("Explicit").slot, 0);
        assert!(by_id("NewShip").positions[0].inherit.is_none());
        assert!(by_id("Other").positions[0].inherit.is_some());
    }
}
