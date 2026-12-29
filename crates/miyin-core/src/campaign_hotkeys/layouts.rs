//! 按地图装配有效命令卡。索引覆盖由 catalog 完成，到这里才丢弃被动和不可操作的格位。
use super::{
    CampaignCommand, CampaignUnit, CommandPosition, DefaultSource, buttons,
    catalog::{Catalogs, Kind, Node},
    dependencies::{Context, Package},
    selection,
};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Inherited {
    index: u16,
    row: Option<u16>,
    column: Option<u16>,
}

fn common(face: &str) -> bool {
    matches!(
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
}

fn coordinates(button: &Node) -> (u16, Option<Inherited>) {
    let row = button.get("Row").parse::<u16>().ok().filter(|v| *v < 3);
    let column = button.get("Column").parse::<u16>().ok().filter(|v| *v < 5);
    let incomplete = button.incomplete
        || (button.field("Row").is_some() && row.is_none())
        || (button.field("Column").is_some() && column.is_none());
    let slot = row.unwrap_or_default() * 5 + column.unwrap_or_default();
    (
        slot,
        incomplete.then(|| Inherited {
            index: button.index().unwrap_or_default(),
            row,
            column,
        }),
    )
}

struct Layout<'a> {
    books: Catalogs<'a>,
    stock: Catalogs<'a>,
    base: Vec<&'a Package>,
    layers: Vec<&'a Package>,
    globals: BTreeMap<String, String>,
    incomplete: bool,
}

impl Layout<'_> {
    fn unchanged(
        &self,
        stock: &Node,
        caster: &str,
        card: &Node,
        button: &Node,
        binding: &buttons::Binding,
    ) -> bool {
        let Some(old_card) = stock.child("CardLayouts", card.get("index")) else {
            return false;
        };
        if old_card.get("CardId") != card.get("CardId")
            || old_card.child("LayoutButtons", button.get("index")) != Some(button)
        {
            return false;
        }
        let id = stock.get("id");
        let face = button.get("Face");
        let original = buttons::resolve(&self.base, &self.stock, caster, id, face);
        if original.binding_id != binding.binding_id
            || original.key != binding.key
            || original.variants != binding.variants
            || original.hotkey_set != binding.hotkey_set
        {
            return false;
        }
        let Some((ability, index)) = button.get("AbilCmd").split_once(',') else {
            return true;
        };
        if !stock
            .children("AbilArray")
            .any(|a| super::requirements::link(a) == ability)
        {
            return false;
        }
        if self
            .layers
            .iter()
            .any(|p| !p.game && p.catalog.contains(Kind::Ability, ability))
        {
            let old = self.stock.resolve(Kind::Ability, ability);
            let new = self.books.resolve(Kind::Ability, ability);
            let (Some(old), Some(new)) = (old, new) else {
                return false;
            };
            for name in ["InfoArray", "CmdButtonArray"] {
                if old.child(name, index) != new.child(name, index) {
                    return false;
                }
            }
            for field in ["Requirements", "State", "Hidden", "IgnoreUser"] {
                if old.get(field) != new.get(field) {
                    return false;
                }
            }
        }
        true
    }

    // 从主卡到目标页必须存在可用的入口。无入口、入口有歧义或循环时保留编辑能力。
    fn menu<'a>(&self, unit: &'a Node, card: &'a Node) -> Option<Vec<&'a Node>> {
        let mut path = Vec::new();
        let mut current = card;
        while current.index() != Some(0) {
            let page = current.get("CardId");
            let mut links = unit.children("CardLayouts").flat_map(|parent| {
                parent
                    .children("LayoutButtons")
                    .filter(move |n| n.get("Type") == "Submenu" && n.get("SubmenuCardId") == page)
                    .map(move |button| (parent, button))
            });
            let (parent, entry) = links.next()?;
            if page.is_empty() || path.len() >= 16 || links.next().is_some() {
                return None;
            }
            path.push(entry);
            path.push(parent);
            current = parent;
        }
        Some(path)
    }

    fn build(&self, id: &str, group: &str) -> Option<CampaignUnit> {
        let unit = self.books.resolve(Kind::Unit, id)?;
        if unit.flag("default") || unit.flag("Uncommandable") || unit.flag("Unselectable") {
            return None;
        }
        let caster = buttons::caster(&self.books, &unit, id);
        let stock = self.stock.resolve(Kind::Unit, id).map(|u| {
            let caster = buttons::caster(&self.stock, &u, id);
            (u, caster)
        });
        // 仅修改一张通用键表也会命中大量从未在本关授予玩家的基础单位。
        // 仍保留这些卡以约束共用绑定，但不能从改键本身推出单位在本关可操作。
        let local_card = self
            .layers
            .iter()
            .any(|p| !p.game && p.catalog.has_card(id));
        let inherited_card = stock.is_some() && !local_card;
        let name = buttons::expand(unit.field("Name").unwrap_or("Unit/Name/##id##"), id);
        let label = name.strip_prefix("Unit/Name/").unwrap_or(id);
        let name = self
            .layers
            .iter()
            .rev()
            .find_map(|p| p.units.get(label))
            .cloned()
            .unwrap_or_else(|| id.into());
        let mut commands = BTreeMap::<String, CampaignCommand>::new();
        let mut occupied = BTreeMap::<String, Vec<u16>>::new();
        let passive: HashSet<_> = unit
            .children("CardLayouts")
            .flat_map(|c| c.children("LayoutButtons"))
            .filter(|b| b.get("Type") == "Passive")
            .map(|b| b.get("Face"))
            .collect();
        for card in unit.children("CardLayouts") {
            let route = self.menu(&unit, card);
            let page = card
                .field("CardId")
                .filter(|s| !s.is_empty())
                .unwrap_or(card.get("index"));
            for b in card.children("LayoutButtons") {
                let (slot, inherit) = coordinates(b);
                let face = b.get("Face");
                let kind = b.get("Type");
                let cmd = b.get("AbilCmd");
                let menu = matches!(
                    kind,
                    "Submenu" | "CancelSubmenu" | "SelectBuilder" | "SelectLarva"
                );
                let cleared = b.field("AbilCmd").is_some()
                    && cmd.split(',').any(|s| matches!(s.trim(), "" | "255"));
                if face.is_empty() || (!menu && (cleared || !matches!(kind, "" | "AbilCmd"))) {
                    occupied.entry(page.into()).or_default().push(slot);
                    continue;
                }
                let binding = buttons::resolve(&self.layers, &self.books, &caster, id, face);
                let unknown = binding.source == DefaultSource::Unknown;
                if (menu || common(face))
                    && unknown
                    && !self.layers.iter().any(|p| {
                        p.catalog.contains(Kind::Button, face) || p.buttons.contains_key(face)
                    })
                {
                    continue;
                }
                if kind.is_empty() && cmd.is_empty() && (unknown || passive.contains(face)) {
                    continue;
                }
                let cmd = cmd.split(',').map(str::trim).collect::<Vec<_>>().join(",");
                let mut action = selection::inspect(&self.books, &self.layers, &unit, b, &cmd);
                let gate = &mut action.gate;
                gate.read(&self.books, &self.layers, card);
                match &route {
                    Some(route) => {
                        for row in route {
                            gate.read(&self.books, &self.layers, row)
                        }
                    }
                    None => gate.review("未确认子菜单入口"),
                }
                if gate.hidden {
                    continue;
                }
                if inherit.is_some() {
                    gate.review("命令卡格位未解析");
                }
                if binding.uncertain {
                    gate.review("热键别名或继承不完整");
                }
                if self.incomplete || unit.incomplete {
                    gate.review("依赖或单位继承不完整");
                }
                if inherited_card {
                    gate.review("仅继承基础命令卡，未确认本关能操作该单位");
                }
                if menu {
                    gate.review("菜单入口需要核对");
                }
                let pos = CommandPosition {
                    card: page.into(),
                    submenu: card.index() != Some(0),
                    slot,
                    inherit,
                    map: None,
                    morph: action.morph,
                    stock: stock
                        .as_ref()
                        .is_some_and(|old| self.unchanged(&old.0, &old.1, card, b, &binding)),
                    action: (!cmd.is_empty() && !menu).then_some(cmd),
                    selection: action.mounted && action.selection && gate.reason.is_none() && !menu,
                    review: gate.reason.take(),
                    requires: std::mem::take(&mut gate.terms).into_iter().collect(),
                };
                let entry = commands
                    .entry(face.to_string())
                    .or_insert_with(|| CampaignCommand {
                        button: face.into(),
                        name: binding.name,
                        key: binding.key,
                        slot,
                        positions: Vec::new(),
                        binding_id: binding.binding_id,
                        hotkey_set: binding.hotkey_set,
                        missing_default: unknown,
                        declared_key: binding.declared_key,
                        source: binding.source,
                        variants: binding.variants,
                        uncertain_binding: binding.uncertain,
                    });
                if !entry.positions.contains(&pos) {
                    entry.positions.push(pos)
                }
            }
        }
        if commands.is_empty() {
            return None;
        }
        // 仅改生命值、模型等字段不会使基础战役中的其他命令成为这个 Mod 的改键对象。
        if commands
            .values()
            .flat_map(|c| &c.positions)
            .all(|pos| pos.stock)
            && !local_card
            && !self.layers.iter().any(|p| !p.game && !p.globals.is_empty())
        {
            return None;
        }
        let mut commands: Vec<_> = commands.into_values().collect();
        commands.sort_by_key(|c| c.slot);
        Some(CampaignUnit {
            id: id.into(),
            name,
            group: group.into(),
            subgroup: selection::subgroup(&unit, id),
            scope: None,
            maps: Vec::new(),
            globals: self.globals.clone(),
            commands,
            occupied,
        })
    }
}

fn overrides(layers: &[&Package], base: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut apply = |name: String, value: &String| {
        if base.get(&name) == Some(value) {
            result.remove(&name);
        } else {
            result.insert(name, value.clone());
        }
    };
    for layer in layers {
        for (id, value) in &layer.globals {
            apply(id.clone(), value)
        }
        for (id, value) in &layer.keys {
            if buttons::order(id) {
                apply(format!("Commands/{id}"), value);
            }
        }
    }
    result
}

fn map_units(ctx: &Context, base: &BTreeMap<String, String>) -> Result<Vec<CampaignUnit>> {
    let Some(root) = ctx.layers.last() else {
        return Ok(Vec::new());
    };
    let layers: Vec<_> = ctx.layers.iter().map(AsRef::as_ref).collect();
    let mut owners = BTreeMap::new();
    let globals = overrides(&layers, base);
    let mut faces = HashSet::new();
    let mut abilities = HashSet::new();
    for p in layers.iter().filter(|p| !p.game) {
        for id in p.catalog.ids(Kind::Unit) {
            owners.entry(id).or_insert(&p.group);
        }
        faces.extend(p.catalog.ids(Kind::Button).map(String::as_str));
        abilities.extend(p.catalog.ids(Kind::Ability).map(String::as_str));
        for (id, value) in &p.keys {
            let original = layers
                .iter()
                .rev()
                .filter(|l| l.game)
                .find_map(|l| l.keys.get(id));
            if original != Some(value) {
                faces.insert(id.as_str());
            }
        }
    }
    if !faces.is_empty() || !abilities.is_empty() {
        for p in layers.iter().filter(|p| p.game) {
            for id in p.catalog.affected(&faces, &abilities) {
                owners.entry(id).or_insert(&root.group);
            }
        }
    }
    let base: Vec<_> = layers.iter().copied().filter(|p| p.game).collect();
    let view = Layout {
        stock: Catalogs::new(base.iter().map(|p| &p.catalog).collect()),
        base,
        books: Catalogs::new(layers.iter().map(|p| &p.catalog).collect()),
        layers,
        globals,
        incomplete: ctx.incomplete,
    };

    let mut count = 0;
    let mut units = Vec::new();
    for (id, group) in owners {
        if let Some(unit) = view.build(id, group) {
            count += unit.commands.len();
            check_count(count)?;
            units.push(unit);
        }
    }
    Ok(units)
}

fn check_count(count: usize) -> Result<()> {
    if count > 250_000 {
        return Err(Error::Parse("战役命令卡数量过大，请检查导入内容".into()));
    }
    Ok(())
}

pub(super) fn assemble(
    contexts: Vec<Context>,
    defaults: &[super::art::GlobalKey],
) -> Result<Vec<CampaignUnit>> {
    let mut base = BTreeMap::new();
    for key in defaults {
        let id = if key.command {
            format!("Commands/{}", key.id)
        } else {
            key.id.clone()
        };
        for (suffix, value) in &key.variants {
            base.insert(format!("{id}_{suffix}"), value.clone());
        }
        base.insert(id, key.value.clone());
    }
    let mut variants = BTreeMap::<String, Vec<CampaignUnit>>::new();
    let mut count = 0;
    // 各关卡独立解析，按依赖入口的原顺序合并，保持 scope、首张地图和写档建议稳定。
    // 每批最多保留少量临时命令卡，不因地图数量增加而复制整份基础数据。
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(6);
    for batch in contexts.chunks(workers) {
        let build = |ctx: &Context| map_units(ctx, &base);
        let cards = std::thread::scope(|scope| -> Result<Vec<_>> {
            let mut pending = Vec::new();
            for ctx in &batch[1..] {
                let handle = std::thread::Builder::new().spawn_scoped(scope, move || build(ctx))?;
                pending.push(handle);
            }
            let mut cards = vec![build(&batch[0])?];
            for handle in pending {
                cards.push(
                    handle
                        .join()
                        .map_err(|_| Error::Parse("装配命令卡的线程中断".into()))??,
                );
            }
            Ok(cards)
        })?;
        for (ctx, units) in batch.iter().zip(cards) {
            let Some(root) = ctx.layers.last() else {
                continue;
            };
            let map = &root.path;
            for mut unit in units {
                let set = variants.entry(unit.id.clone()).or_default();
                let identical = set.iter_mut().find(|u| {
                    u.commands == unit.commands
                        && u.name == unit.name
                        && u.subgroup == unit.subgroup
                        && u.globals == unit.globals
                        && u.occupied == unit.occupied
                });
                if let Some(old) = identical {
                    if !map.is_empty() {
                        old.maps.push(map.clone());
                    }
                } else {
                    if !map.is_empty() {
                        unit.maps.push(map.clone());
                    }
                    count += unit.commands.len();
                    check_count(count)?;
                    set.push(unit);
                }
            }
        }
    }
    let mut result = Vec::new();
    for (id, mut set) in variants {
        let multiple = set.len() > 1;
        for unit in &mut set {
            if multiple {
                unit.scope = Some(format!(
                    "{id}@{}",
                    unit.maps.first().map_or("", String::as_str)
                ))
            }
            if let [map] = unit.maps.as_slice()
                && map.to_ascii_lowercase().ends_with(".sc2map")
            {
                for pos in unit.commands.iter_mut().flat_map(|c| &mut c.positions) {
                    pos.map = Some(map.clone())
                }
            }
        }
        result.extend(set);
    }
    result.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use crate::campaign_hotkeys::campaign_units;
    use std::fs;

    #[test]
    fn resolves_index_before_filtering_and_later_patches_replace_only_that_index() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("UnitData.xml"),
            r#"<Catalog>
          <CUnit id="Building"><CardLayouts>
            <LayoutButtons Face="Passive" Type="Passive" Row="0" Column="0"/>
            <LayoutButtons Face="Ship" Type="AbilCmd" Row="1" Column="3"/>
          </CardLayouts></CUnit>
          <CUnit id="Building"><CardLayouts index="0">
            <LayoutButtons index="1" Face="NewShip" AbilCmd="Train,1"/>
            <LayoutButtons index="8" Face="Other" AbilCmd="Train,4"/>
          </CardLayouts></CUnit>
        </Catalog>"#,
        )
        .unwrap();
        let units = campaign_units(tmp.path()).unwrap();
        let by_id = |id| units[0].commands.iter().find(|c| c.button == id).unwrap();
        assert_eq!(by_id("NewShip").slot, 8);
        assert!(by_id("NewShip").positions[0].inherit.is_none());
        assert!(by_id("Other").positions[0].inherit.is_some());
        let map = tmp.path().join("M.SC2Map");
        fs::create_dir(&map).unwrap();
        for (extra, slot) in [("Row='2'", 13), ("Row='0' Column='0'", 0)] {
            fs::write(map.join("UnitData.xml"),format!("<CUnit id='Building'><CardLayouts index='0'>
                <LayoutButtons index='1' Face='Moved' {extra}/><LayoutButtons index='8' removed='1'/>
            </CardLayouts></CUnit>")).unwrap();
            let units = campaign_units(tmp.path()).unwrap();
            assert_eq!(units[0].commands.len(), 1);
            let cmd = &units[0].commands[0];
            assert_eq!(cmd.button, "Moved");
            assert_eq!(cmd.slot, slot);
            assert_eq!(cmd.positions[0].action.as_deref(), Some("Train,1"));
        }
    }
}
