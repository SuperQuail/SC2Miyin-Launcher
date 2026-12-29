//! 热键所需的目录字段。先保留数组补丁，再按依赖顺序解析父项和有效索引。
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::{cell::RefCell, rc::Rc};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Node {
    pub tag: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<Node>,
    #[serde(skip)]
    pub incomplete: bool,
}

impl Node {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }
    pub fn get(&self, name: &str) -> &str {
        self.field(name).unwrap_or_default()
    }
    pub fn flag(&self, name: &str) -> bool {
        matches!(self.get(name), "1" | "true" | "True")
    }
    pub fn removed(&self) -> bool {
        self.flag("removed")
    }
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children
            .iter()
            .filter(move |n| n.tag == name && !n.removed())
    }
    pub fn child(&self, name: &str, index: &str) -> Option<&Node> {
        self.children
            .iter()
            .find(|n| n.tag == name && n.get("index") == index)
    }
    pub fn index(&self) -> Option<u16> {
        self.get("index").parse().ok()
    }

    fn append(&mut self, mut child: Node) {
        // 简写和 <Row value="..."/> 语义相同，显式空值会取消继承。
        match child.tag.as_str() {
            "Flags" | "FlagArray" => {
                let field = child.get("index");
                if !field.is_empty() {
                    self.fields.insert(
                        field.to_owned(),
                        if child.removed() {
                            "0"
                        } else {
                            child.field("value").unwrap_or("1")
                        }
                        .into(),
                    );
                }
            }
            "CardLayouts" | "LayoutButtons" | "AbilArray" | "CmdButtonArray" | "InfoArray"
            | "Button" | "NodeArray" | "OperandArray" | "Count" | "Unit" | "ValidatorArray"
            | "Validators" | "CombineArray" | "Show" | "Use" | "Validator" | "DisplayCondition" => {
                if child.tag == "LayoutButtons" && self.tag.starts_with("CUnit") {
                    if self.children.last().is_none_or(|n| n.tag != "CardLayouts") {
                        let mut card = Node {
                            tag: "CardLayouts".into(),
                            ..Node::default()
                        };
                        card.fields.insert("index".into(), "0".into());
                        self.children.push(card);
                    }
                    if let Some(card) = self.children.last_mut() {
                        card.children.push(child)
                    }
                } else {
                    self.children.push(child);
                }
            }
            _ => {
                let value = if child.removed() {
                    String::new()
                } else {
                    child
                        .fields
                        .remove("value")
                        .or_else(|| child.fields.remove("Link"))
                        .unwrap_or_default()
                };
                self.fields.insert(child.tag, value);
            }
        }
    }

    fn overlay(&mut self, patch: &Node) {
        if self.removed() || patch.removed() || patch.flag("reset") {
            *self = Self::default();
        }
        self.tag.clone_from(&patch.tag);
        self.fields.extend(patch.fields.clone());
        if patch.removed() {
            return;
        }
        for child in &patch.children {
            let tag = &child.tag;
            let indexed = matches!(
                tag.as_str(),
                "CardLayouts"
                    | "LayoutButtons"
                    | "AbilArray"
                    | "OperandArray"
                    | "Unit"
                    | "ValidatorArray"
                    | "Validators"
                    | "CombineArray"
            );
            let key = child.field("index");
            // 删除留下空洞。后续的 index 仍指向原数组序号，不按剩余按钮重新排序。
            let index = if indexed && key.is_none() {
                self.children
                    .iter()
                    .rev()
                    .filter(|n| n.tag == *tag)
                    .filter_map(Node::index)
                    .max()
                    .map_or(0, |n| n.saturating_add(1))
                    .to_string()
            } else {
                key.unwrap_or_default().to_owned()
            };
            if let Some(existing) = self
                .children
                .iter_mut()
                .find(|n| n.tag == *tag && n.get("index") == index)
            {
                let reset = existing.removed() || child.flag("reset");
                existing.overlay(child);
                if reset
                    && tag == "LayoutButtons"
                    && (child.field("Row").is_none() || child.field("Column").is_none())
                {
                    existing.incomplete = true;
                }
                existing.fields.insert("index".into(), index);
            } else {
                let mut value = Node::default();
                value.overlay(child);
                value.incomplete = tag == "LayoutButtons"
                    && key.is_some()
                    && (child.field("Row").is_none() || child.field("Column").is_none());
                value.fields.insert("index".into(), index);
                self.children.push(value);
            }
        }
        if self.tag == "LayoutButtons"
            && self.field("Row").is_some()
            && self.field("Column").is_some()
        {
            self.incomplete = false;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Unit,
    Button,
    Ability,
    Requirement,
    Node,
    Validator,
}

fn category(s: &str) -> Option<Kind> {
    match s {
        "CUnit" | "CUnitHero" | "CUnitPawn" | "CUnitItem" => Some(Kind::Unit),
        "CButton" => Some(Kind::Button),
        "CRequirement" => Some(Kind::Requirement),
        _ if s.starts_with("CAbil") => Some(Kind::Ability),
        _ if s.starts_with("CRequirement") => Some(Kind::Node),
        _ if s.starts_with("CValidator") => Some(Kind::Validator),
        _ => None,
    }
}

fn keep(name: &str) -> bool {
    matches!(
        name,
        "CardLayouts"
            | "LayoutButtons"
            | "AbilArray"
            | "CmdButtonArray"
            | "InfoArray"
            | "Button"
            | "Face"
            | "Type"
            | "Row"
            | "Column"
            | "AbilCmd"
            | "CardId"
            | "SubmenuCardId"
            | "SubgroupAlias"
            | "HotkeyAlias"
            | "Hotkey"
            | "HotkeySet"
            | "Universal"
            | "Name"
            | "Flags"
            | "FlagArray"
            | "Requirements"
            | "Requirement"
            | "State"
            | "NodeArray"
            | "OperandArray"
            | "Count"
            | "Link"
            | "Value"
            | "Unit"
            | "DefaultButtonFace"
            | "Show"
            | "Use"
            | "ValidatorArray"
            | "Validators"
            | "Validator"
            | "CombineArray"
            | "CombineType"
            | "Negate"
            | "Find"
            | "DisplayCondition"
            | "Hidden"
            | "IgnoreUser"
            | "IndividualSubgroups"
            | "Location"
            | "Index"
            | "Enabled"
            | "Disabled"
            | "Behavior"
            | "ButtonFace"
            | "On"
            | "Off"
            | "Parent"
            | "ShowInHotkeyEditor"
            | "Upgrade"
            | "Uncommandable"
            | "Unselectable"
    )
}

fn element(tag: &BytesStart<'_>, name: &str) -> Option<Node> {
    let mut n = Node {
        tag: name.into(),
        ..Node::default()
    };
    for pair in tag.attributes() {
        let pair = pair.ok()?;
        let key = std::str::from_utf8(pair.key.as_ref()).ok()?;
        if matches!(
            key,
            "id" | "index" | "default" | "parent" | "removed" | "reset" | "value"
        ) || keep(key)
        {
            let value = pair.decode_and_unescape_value(tag.decoder()).ok()?;
            n.fields.insert(key.into(), value.trim().into());
        }
    }
    Some(n)
}

/// 只保留直接相关字段。遇到不完整的 XML，整表作废，避免局部结果混入其他关卡。
pub(super) fn parse(text: &str) -> Option<Vec<Node>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut rows = Vec::new();
    let mut stack = Vec::<Node>::new();
    let mut skip = 0;
    let mut depth = 0usize;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                depth += 1;
                if depth > 96 {
                    return None;
                }
                if skip > 0 {
                    skip += 1;
                    continue;
                }
                let raw = tag.name();
                let name = std::str::from_utf8(raw.as_ref()).ok()?;
                if stack.is_empty() {
                    if category(name).is_none() {
                        continue;
                    }
                } else if !keep(name) {
                    skip = 1;
                    continue;
                }
                stack.push(element(&tag, name)?);
            }
            Event::End(_) => {
                depth = depth.checked_sub(1)?;
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                let Some(child) = stack.pop() else { continue };
                if let Some(parent) = stack.last_mut() {
                    parent.append(child)
                } else if !child.get("id").is_empty() || child.flag("default") {
                    rows.push(child)
                }
            }
            Event::Eof => return (depth == 0).then_some(rows),
            _ => {}
        }
    }
}

/// 各层只保存增量。同一份公共依赖可由多张地图只读复用。
#[derive(Default)]
pub(super) struct Catalog(HashMap<Kind, HashMap<String, Vec<Node>>>);
impl Catalog {
    pub fn extend(&mut self, rows: Vec<Node>) {
        for row in rows {
            let Some(kind) = category(&row.tag) else {
                continue;
            };
            let key = if row.get("id").is_empty() {
                format!("#{}", row.tag)
            } else {
                row.get("id").to_owned()
            };
            self.0
                .entry(kind)
                .or_default()
                .entry(key)
                .or_default()
                .push(row);
        }
    }
    pub fn ids(&self, kind: Kind) -> impl Iterator<Item = &String> {
        self.0
            .get(&kind)
            .into_iter()
            .flat_map(|m| m.keys())
            .filter(|s| !s.starts_with('#'))
    }
    /// 仅改了键表、按钮或技能的关卡也可能影响完全继承的单位。
    pub fn affected(
        &self,
        faces: &std::collections::HashSet<&str>,
        abilities: &std::collections::HashSet<&str>,
    ) -> Vec<&String> {
        self.ids(Kind::Unit)
            .filter(|id| {
                self.rows(Kind::Unit, id)
                    .into_iter()
                    .flatten()
                    .flat_map(|u| u.children("CardLayouts"))
                    .flat_map(|c| c.children("LayoutButtons"))
                    .any(|b| {
                        faces.contains(b.get("Face"))
                            || b.get("AbilCmd")
                                .split_once(',')
                                .is_some_and(|(a, _)| abilities.contains(a))
                    })
            })
            .collect()
    }

    pub fn has_card(&self, id: &str) -> bool {
        self.rows(Kind::Unit, id).into_iter().flatten().any(|n| {
            n.children("CardLayouts").next().is_some()
                || n.children("AbilArray").next().is_some()
                || n.field("parent").is_some()
                || n.field("SubgroupAlias").is_some()
                || n.field("HotkeyAlias").is_some()
        })
    }
    pub fn contains(&self, kind: Kind, id: &str) -> bool {
        self.rows(kind, id).is_some()
    }
    fn rows(&self, kind: Kind, id: &str) -> Option<&Vec<Node>> {
        self.0.get(&kind)?.get(id)
    }
}

type Resolved = HashMap<Kind, HashMap<String, Option<Rc<Node>>>>;
pub(super) struct Catalogs<'a> {
    layers: Vec<&'a Catalog>,
    resolved: RefCell<Resolved>,
}
impl<'a> Catalogs<'a> {
    pub fn new(layers: Vec<&'a Catalog>) -> Self {
        Self {
            layers,
            resolved: RefCell::default(),
        }
    }
    // 训练、建造等能力可以有数十条 InfoArray。只在同一个依赖上下文内复用解析结果。
    pub fn resolve(&self, kind: Kind, id: &str) -> Option<Rc<Node>> {
        if let Some(row) = self.resolved.borrow().get(&kind).and_then(|m| m.get(id)) {
            return row.clone();
        }
        let value = self.inherit(kind, id, &mut Vec::new()).map(Rc::new);
        if kind != Kind::Unit {
            self.resolved
                .borrow_mut()
                .entry(kind)
                .or_default()
                .insert(id.to_string(), value.clone());
        }
        value
    }

    fn inherit<'b>(&'b self, kind: Kind, id: &'b str, stack: &mut Vec<&'b str>) -> Option<Node> {
        if stack.len() >= 32 || stack.contains(&id) {
            return None;
        }
        let patches: Vec<_> = self
            .layers
            .iter()
            .filter_map(|layer| layer.rows(kind, id))
            .flatten()
            .collect();
        let last = patches.last()?;
        if last.removed() {
            return None;
        }
        let start = patches
            .iter()
            .rposition(|p| p.removed() || p.flag("reset"))
            .unwrap_or_default();
        let patches = &patches[start..];
        let parent = patches.iter().rev().find_map(|p| p.field("parent"));
        let mut value = Node::default();
        if let Some(parent) = parent.filter(|s| !s.is_empty()) {
            stack.push(id);
            let base = self.inherit(kind, parent, stack);
            stack.pop();
            match base {
                Some(base) => value = base,
                None => value.incomplete = true,
            }
        } else {
            let default = match kind {
                Kind::Unit => "CUnit",
                Kind::Ability => "CAbil",
                Kind::Button => "CButton",
                _ => "",
            };
            for name in [default, last.tag.as_str()] {
                if !name.is_empty() {
                    let key = format!("#{name}");
                    for row in self
                        .layers
                        .iter()
                        .filter_map(|l| l.rows(kind, &key))
                        .flatten()
                    {
                        value.overlay(row);
                    }
                }
                if name == last.tag {
                    break;
                }
            }
        }
        value.fields.remove("default");
        for patch in patches {
            value.overlay(patch)
        }
        Some(value)
    }
}
