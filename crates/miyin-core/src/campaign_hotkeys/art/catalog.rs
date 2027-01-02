//! SC2 的头像由单位关联的 Actor 指定，技能图标由按钮指定。战役常只覆盖其中一项。

use std::collections::HashMap;

use quick_xml::{Reader, events::Event};

use super::super::attr;
use super::IconKind;

#[derive(Default)]
struct Entry {
    parent: Option<String>,
    icon: Option<String>,
}

#[derive(Default)]
pub(super) struct Catalog {
    actors: HashMap<String, Entry>,
    buttons: HashMap<String, Entry>,
    unit_actors: HashMap<String, String>,
    pub unit_buttons: HashMap<String, String>,
    pub aliases: HashMap<String, String>,
    pub base_units: HashMap<String, String>,
}

impl Catalog {
    pub fn extend(&mut self, bytes: &[u8]) {
        let mut reader = Reader::from_reader(bytes);
        let mut unit_id = None;
        loop {
            let (tag, empty) = match reader.read_event() {
                Ok(Event::Start(tag)) => (tag, false),
                Ok(Event::Empty(tag)) => (tag, true),
                Ok(Event::End(tag)) if tag.name().as_ref() == b"CUnit" => {
                    unit_id = None;
                    continue;
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => continue,
            };
            let unit = match tag.name().as_ref() {
                b"CActorUnit" => true,
                b"CActorMissile" if attr(&tag, b"unitName").is_some() => true,
                b"CButton" => false,
                b"CUnit" if !empty => {
                    unit_id = attr(&tag, b"id").map(|name| name.to_ascii_lowercase());
                    continue;
                }
                b"LeaderAlias" => {
                    if let (Some(id), Some(alias)) = (unit_id.as_ref(), attr(&tag, b"value")) {
                        self.aliases.insert(id.clone(), alias.to_ascii_lowercase());
                    }
                    continue;
                }
                b"AIEvaluateAlias" => {
                    // AI 别名可能只是强度相仿的另一兵种。只接受与形态名称吻合的基础单位。
                    if let (Some(id), Some(base)) = (unit_id.as_ref(), attr(&tag, b"value")) {
                        let base = base.to_ascii_lowercase();
                        if appearance(id).ends_with(&base) {
                            self.base_units.insert(id.clone(), base);
                        }
                    }
                    continue;
                }
                b"CAbilTrain" | b"CAbilBuild" if !empty => {
                    self.production(&mut reader, tag.name().as_ref());
                    continue;
                }
                _ => continue,
            };
            let Some(id) = attr(&tag, b"id").map(|id| id.to_ascii_lowercase()) else {
                continue;
            };
            let rows = if unit {
                if let Some(name) = attr(&tag, b"unitName") {
                    self.unit_actors
                        .insert(name.to_ascii_lowercase(), id.clone());
                }
                &mut self.actors
            } else {
                &mut self.buttons
            };
            let entry = rows.entry(id).or_default();
            if let Some(parent) = attr(&tag, b"parent") {
                entry.parent = Some(parent.to_ascii_lowercase());
            }
            if empty {
                continue;
            }
            let field = if unit {
                b"UnitIcon".as_slice()
            } else {
                b"Icon".as_slice()
            };
            loop {
                match reader.read_event() {
                    Ok(Event::Empty(child) | Event::Start(child))
                        if child.name().as_ref() == field =>
                    {
                        if let Some(path) = attr(&child, b"value") {
                            entry.icon = Some(path.to_ascii_lowercase().replace('\\', "/"));
                        }
                    }
                    Ok(Event::End(end)) if end.name() == tag.name() => break,
                    Ok(Event::Eof) | Err(_) => return,
                    _ => {}
                }
            }
        }
    }

    // 部分作者给训练按钮配图，单位的 Actor 则直接继承。仅使用该项明确关联的按钮。
    fn production(&mut self, reader: &mut Reader<&[u8]>, end: &[u8]) {
        let (mut unit, mut button) = (None, None);
        loop {
            match reader.read_event() {
                Ok(Event::Start(tag) | Event::Empty(tag)) => match tag.name().as_ref() {
                    b"InfoArray" => {
                        unit = attr(&tag, b"Unit");
                        button = None;
                    }
                    b"Unit" => unit = attr(&tag, b"value"),
                    b"Button" => button = attr(&tag, b"DefaultButtonFace"),
                    _ => {}
                },
                Ok(Event::End(tag)) if tag.name().as_ref() == b"InfoArray" => {
                    if let (Some(unit), Some(button)) = (unit.take(), button.take()) {
                        self.unit_buttons
                            .insert(unit.to_ascii_lowercase(), button.to_ascii_lowercase());
                    }
                }
                Ok(Event::End(tag)) if tag.name().as_ref() == end => break,
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
    }
}

/// 查找顺序由调用方决定。只改了部分属性的对象仍能从其他包或父项继承。
pub(super) fn icon(layers: &[&Catalog], kind: IconKind, id: &str) -> Option<String> {
    let mut current = id;
    if kind == IconKind::Unit {
        if let Some(actor) = layers.iter().find_map(|c| c.unit_actors.get(id)) {
            current = actor;
        }
    }
    let original = current;
    for _ in 0..16 {
        let mut parent = None;
        for layer in layers {
            let rows = match kind {
                IconKind::Unit => &layer.actors,
                IconKind::Button => &layer.buttons,
            };
            if let Some(row) = rows.get(current) {
                if let Some(icon) = &row.icon {
                    return Some(icon.replace("##unitname##", id).replace("##id##", original));
                }
                parent = parent.or(row.parent.as_deref());
            }
        }
        current = parent?;
    }
    None
}

/// 数据里显示为独立单位的形态常沿用原始头像。仅在直接引用缺失时使用，
/// 这些别名不参与任何热键匹配或保存。
pub(super) fn appearance(id: &str) -> &str {
    let id = id.rsplit('@').next().unwrap_or(id);
    let base = [
        "burrowed",
        "burrowed2",
        "uprooted",
        "rooted",
        "flying",
        "underground",
        "moving",
        "leaping",
        "sieged",
        "covertops",
        "unlocked",
    ]
    .iter()
    .find_map(|suffix| id.strip_suffix(suffix))
    .unwrap_or(id);
    match base {
        "hellbat" => "hellionbattlemode",
        "stone" => "novastoneheroic",
        "barracksreactor" | "factoryreactor" | "starportreactor" => "reactor",
        "barrackstechlab" | "factorytechlab" | "starporttechlab" => "techlab",
        "assimilatorprotossgeyser" | "assimilatorpurifiergeyser" | "assimilatorshakurasgeyser" => {
            "assimilator"
        }
        "refinerypipes" => "refinery",
        "observersiegemode" => "observer",
        "thorap" => "thor",
        "artanisvoid" => "artanis",
        "novahero" => "nova",
        "tychushero" => "tychuscoop",
        _ if base.ends_with("artanis") => "artanis",
        _ if base.ends_with("kerrigan") => "kerrigan",
        "k5kerriganpsistrike" | "kerriganclone" | "kerriganvoid" | "kerriganvoidulnar02" => {
            "kerrigan"
        }
        "hotsraptor" => "zergling-raptor",
        "hotshunter" => "baneling-hunter",
        "roachvile" => "roach-vile",
        "roachcorpser" => "roach-corpser",
        "swarmhostsplita" | "swarmhostsplitb" => "swarmhost",
        _ => base,
    }
}

/// 只接受包内相对资源名。拒绝盘符、UNC、父目录、空路径和 ADS。
pub(in crate::campaign_hotkeys) fn relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() < 512
        && !path.contains([':', '\0', '\\'])
        && path
            .split('/')
            .all(|s| !s.is_empty() && !s.ends_with(['.', ' ']))
}

pub(in crate::campaign_hotkeys) fn includes(data: &[u8]) -> Vec<String> {
    // 《星际尖塔》的一个模组就声明了 300 余张表，仍需限制单份清单的查找次数。
    const MAX_INCLUDES: usize = 512;
    let mut result = Vec::new();
    let mut reader = Reader::from_reader(data);
    while result.len() < MAX_INCLUDES {
        match reader.read_event() {
            Ok(Event::Empty(tag) | Event::Start(tag)) if tag.name().as_ref() == b"Catalog" => {
                if let Some(path) = attr(&tag, b"path") {
                    let path = path.replace('\\', "/");
                    if relative(&path) && path.to_ascii_lowercase().ends_with(".xml") {
                        result.push(path);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actors_resolve_parent_in_game_and_buttons_use_mod_override() {
        let mut game = Catalog::default();
        game.extend(
            br###"<Catalog>
          <CActorUnit id="Base"><UnitIcon value="Assets\Textures\##unitName##.dds"/></CActorUnit>
          <CButton id="Shot"><Icon value="old.dds"/></CButton></Catalog>"###,
        );
        let mut campaign = Catalog::default();
        campaign.extend(
            br#"<Catalog>
          <CActorUnit id="Engineer" unitName="Tower" parent="Base"></CActorUnit>
          <CButton id="Shot"><Icon value="New.dds"/></CButton>
          <CButton id="Loop" parent="Loop"></CButton></Catalog>"#,
        );
        let layers = [&campaign, &game];
        assert_eq!(
            icon(&layers, IconKind::Unit, "tower").as_deref(),
            Some("assets/textures/tower.dds")
        );
        assert_eq!(
            icon(&layers, IconKind::Button, "shot").as_deref(),
            Some("new.dds")
        );
        assert!(icon(&layers, IconKind::Button, "loop").is_none());
    }

    #[test]
    fn accepts_only_relative_catalog_files() {
        assert_eq!(includes(br#"<Includes>
          <Catalog path="GameData\Units.xml"/><Catalog path="../bad.xml"/><Catalog path="D:/bad.xml"/>
          <Catalog path="/absolute.xml"/><Catalog path="a/b.xml:foo"/><Catalog path="a/b.exe"/>
        </Includes>"#), vec!["GameData/Units.xml"]);
    }
}
