//! 只读识别 Galaxy 中与命令可见性有关的调用。不执行脚本，不把 AI 下令或事件监听当作授权。
use super::{
    catalog::{Catalogs, Kind, Node},
    dependencies::Package,
    requirements::{Gate, link},
};
use crate::library::game_commands::galaxy::{end, literal, tokens};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Triggers {
    ability: BTreeMap<String, String>,
    training: BTreeMap<String, String>,
    upgrade: BTreeMap<String, String>,
    pub(super) requirement: BTreeMap<String, String>,
    unit: BTreeMap<String, String>,
    pub incomplete: bool,
}

impl Triggers {
    pub(super) fn text_len(&self) -> usize {
        [
            &self.ability,
            &self.training,
            &self.upgrade,
            &self.requirement,
            &self.unit,
        ]
        .into_iter()
        .flatten()
        .map(|(id, reason)| id.len() + reason.len())
        .sum()
    }

    pub fn extend(&mut self, other: Self) {
        self.incomplete |= other.incomplete;
        self.ability.extend(other.ability);
        self.training.extend(other.training);
        self.upgrade.extend(other.upgrade);
        self.requirement.extend(other.requirement);
        self.unit.extend(other.unit);
    }

    pub fn parse(code: &str) -> Self {
        let mut out = Self::default();
        if ![
            "TechTree",
            "_gf_EnableCampaignTech",
            "UnitAbility",
            "UnitAddAbility",
            "CatalogFieldValueSet",
            "UnitRemoveAbility",
        ]
        .iter()
        .any(|s| code.contains(s))
        {
            return out;
        }
        let Some(t) = tokens(code) else {
            out.incomplete = true;
            return out;
        };
        let mut conditions = Vec::<Option<&str>>::new();
        for (i, &name) in t.iter().enumerate() {
            // 战役库的包装函数也能改变单位、升级或技能的可用性。
            let name = match name.rsplit_once("_gf_EnableCampaignTech") {
                Some((_, "Unit")) => "TechTreeUnitAllow",
                Some((_, "Ability")) => "TechTreeAbilityAllow",
                Some((_, "Upgrade")) => "TechTreeUpgradeAllow",
                _ => name,
            };
            match name {
                "{" => {
                    let mut block = t[..i]
                        .rsplit(|s| matches!(*s, "{" | "}" | ";"))
                        .next()
                        .unwrap_or_default();
                    if block.len() > 96 {
                        block = &block[block.len() - 96..]
                    }
                    let upgrade = block
                        .iter()
                        .position(|s| *s == "TechTreeUpgradeCount")
                        .and_then(|n| block[n..].iter().find_map(|s| literal(s)));
                    conditions.push(upgrade);
                    continue;
                }
                "}" => {
                    conditions.pop();
                    continue;
                }
                "TechTreeUnitAllow"
                | "TechTreeUpgradeAllow"
                | "TechTreeAbilityAllow"
                | "TechTreeSpecificRequirementEnable"
                | "UnitAbilityEnable"
                | "UnitAbilityShow"
                | "UnitAddAbility"
                | "UnitRemoveAbility"
                | "UnitAbilityAdd"
                | "UnitAbilityRemove"
                | "CatalogFieldValueSet" => {}
                _ => continue,
            }
            let args = &t[i + 1..t.len().min(i + 192)];
            if args.first() != Some(&"(") {
                continue;
            }
            let Some(n) = end(args, ")") else {
                out.incomplete = true;
                continue;
            };
            let args = &args[..n];
            let mut literals = args.iter().filter_map(|s| literal(s));
            let Some(id) = literals.next() else { continue };
            if id.is_empty() || id.len() > 256 {
                continue;
            }
            let target = match name {
                "TechTreeUnitAllow" => &mut out.training,
                "TechTreeUpgradeAllow" => &mut out.upgrade,
                "TechTreeSpecificRequirementEnable" => &mut out.requirement,
                "CatalogFieldValueSet" => {
                    let field = literals.next().unwrap_or_default();
                    if args.contains(&"c_gameCatalogUnit")
                        && ["CardLayouts", "AbilArray", "SubgroupAlias", "HotkeyAlias"]
                            .iter()
                            .any(|s| field.starts_with(s))
                    {
                        &mut out.unit
                    } else if args.contains(&"c_gameCatalogAbil")
                        && [
                            "State",
                            "Requirements",
                            "CmdButtonArray",
                            "Button",
                            "Validator",
                        ]
                        .iter()
                        .any(|s| field.contains(s))
                    {
                        &mut out.ability
                    } else {
                        continue;
                    }
                }
                _ => &mut out.ability,
            };
            let reason = conditions.iter().rev().flatten().next().map_or_else(
                || format!("脚本控制（{id}）"),
                |u| format!("脚本按升级开放（{u}）"),
            );
            target.insert(id.to_string(), reason);
        }
        out
    }
}

pub(super) fn subgroup(unit: &Node, id: &str) -> Option<String> {
    if unit.flag("IndividualSubgroups") || unit.incomplete {
        return Some(String::new());
    }
    let alias = unit.field("SubgroupAlias")?;
    let name = super::buttons::expand(alias, id);
    if name.contains('#') {
        Some(String::new())
    } else if name == id {
        None
    } else {
        Some(name)
    }
}

/// 未完整加载的命令也可由玩家手动编辑，不能充当智能改键证据。
pub(super) struct Action {
    pub gate: Gate,
    pub selection: bool,
    pub mounted: bool,
    pub morph: Option<String>,
}

pub(super) fn inspect(
    books: &Catalogs<'_>,
    layers: &[&Package],
    unit: &Node,
    button: &Node,
    cmd: &str,
) -> Action {
    let mut gate = Gate::default();
    gate.read(books, layers, button);
    let mut action = Action {
        gate,
        selection: false,
        mounted: false,
        morph: None,
    };
    let Some((id, index)) = cmd.split_once(',') else {
        action.gate.review("缺少可执行命令");
        return action;
    };
    if let Some(entry) = unit.children("AbilArray").find(|n| link(n) == id) {
        action.gate.read(books, layers, entry);
        action.mounted = true;
    }
    let ability = books.resolve(Kind::Ability, id);
    let gate = &mut action.gate;
    if let Some(abil) = ability.as_ref() {
        gate.read(books, layers, abil);
        if index.contains(',') || index.is_empty() || id.contains('#') || index.contains('#') {
            gate.review("命令索引未能确定");
        }
        if abil.tag.starts_with("CAbilEffect")
            && index != "Execute"
            && abil.child("CmdButtonArray", index).is_none()
        {
            gate.review("未确认对应的可执行命令");
        }
        if abil.tag.starts_with("CAbilMorph") && index == "Execute" {
            let mut targets = abil
                .children("InfoArray")
                .filter_map(|row| {
                    row.field("Unit")
                        .or_else(|| row.children("Unit").next().map(link))
                })
                .filter(|id| !id.is_empty());
            if let Some(target) = targets.next()
                && targets.all(|s| s == target)
            {
                action.morph = Some(target.to_owned());
            }
        }
        if matches!(abil.tag.as_str(), "CAbilPassive" | "CAbilAttribute") {
            gate.hidden = true
        }
        for name in ["InfoArray", "CmdButtonArray"] {
            // Morph.InfoArray 描述形态切换的阶段，Execute 的实际按钮在 CmdButtonArray。
            if name == "InfoArray"
                && matches!(
                    abil.tag.as_str(),
                    "CAbilMorph"
                        | "CAbilMorphPlacement"
                        | "CAbilMorphSimple"
                        | "CAbilEffectTarget"
                        | "CAbilEffectInstant"
                )
            {
                continue;
            }
            if let Some(row) = abil.child(name, index) {
                gate.read(books, layers, row);
                action.selection |= row.flag("ToSelection");
                if let Some(btn) = row.child("Button", "") {
                    gate.read(books, layers, btn);
                    action.selection |= btn.flag("ToSelection");
                }
                if let Some(reason) = layers.iter().find_map(|p| {
                    p.triggers
                        .upgrade
                        .get(row.get("Upgrade"))
                        .or_else(|| p.triggers.training.get(row.get("Unit")))
                }) {
                    gate.reason = Some(reason.clone());
                }
                for target in row.children("Unit") {
                    for pkg in layers {
                        if let Some(reason) = pkg.triggers.training.get(link(target)) {
                            gate.reason = Some(reason.clone());
                        }
                    }
                }
            } else if abil.children(name).any(|n| n.get("index").is_empty()) {
                gate.review("技能命令索引不完整");
            } else if name == "InfoArray"
                && (abil.children(name).next().is_some()
                    || matches!(
                        abil.tag.as_str(),
                        "CAbilBuild" | "CAbilTrain" | "CAbilResearch" | "CAbilWarpTrain"
                    ))
                && index.chars().last().is_some_and(|c| c.is_ascii_digit())
            {
                gate.review("未找到对应的技能命令");
            }
        }
    } else {
        gate.review("技能定义尚未解析");
    }
    for p in layers {
        let t = &p.triggers;
        if let Some(reason) = t.ability.get(id).or_else(|| t.unit.get(unit.get("id"))) {
            gate.reason = Some(reason.clone());
        }
        if t.incomplete {
            gate.review("脚本未能完整读取");
        }
    }
    if !action.mounted {
        gate.review("未确认单位已获得该技能");
    }
    action
}

#[cfg(test)]
mod tests {
    use crate::campaign_hotkeys::campaign_units_cached;
    use std::fs;

    #[test]
    fn mixed_selection_uses_subgroups_not_selection_or_hotkey_aliases() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("content");
        let map = root.join("Maps/Level.SC2Map/Base.SC2Data/GameData");
        let cache = tmp.path().join("cache");
        fs::create_dir_all(&map).unwrap();
        fs::write(map.join("UnitData.xml"),r#"<Catalog>
          <CUnit id="ModeA"><LayoutButtons Face="One" AbilCmd="One,Execute"/></CUnit>
          <CUnit id="ModeB" SubgroupAlias="ModeA"><LayoutButtons Face="Two" Column="1">
            <AbilCmd value="Two,Execute"/></LayoutButtons></CUnit>
          <CUnit id="Child" parent="ModeB"><LayoutButtons Face="Fire" AbilCmd="Fire,On"/></CUnit>
          <CUnit id="Solo"><SubgroupAlias value="ModeA"/><Flags index="IndividualSubgroups" value="1"/>
            <LayoutButtons Face="Solo" AbilCmd="Solo,On"/></CUnit>
          <CUnit id="Other"><SelectAlias value="ModeA"/><HotkeyAlias value="ModeA"/>
            <LayoutButtons Face="Other" AbilCmd="Other,On"/></CUnit>
        </Catalog>"#).unwrap();
        let units = campaign_units_cached(&root, &cache).unwrap();
        assert_eq!(units, campaign_units_cached(&root, &cache).unwrap());
        let unit = |id: &str| units.iter().find(|u| u.id == id).unwrap();
        assert_eq!(unit("ModeB").subgroup.as_deref(), Some("ModeA"));
        assert_eq!(unit("Child").subgroup.as_deref(), Some("ModeA"));
        assert_eq!(unit("Solo").subgroup.as_deref(), Some(""));
        assert_eq!(unit("Other").subgroup, None);
        let pos = &unit("ModeB").commands[0].positions[0];
        assert_eq!(pos.action.as_deref(), Some("Two,Execute"));
        assert_eq!(pos.map.as_deref(), Some("Maps/Level.SC2Map"));
        fs::write(
            root.join("UnitData.xml"),
            r#"<Catalog>
          <CUnit id="ModeA"><SubgroupAlias value="Main"/></CUnit>
          <CUnit id="ModeB"><SubgroupAlias value="Base"/></CUnit>
          <CUnit id="Other"><SubgroupAlias value="ModeA"/></CUnit>
        </Catalog>"#,
        )
        .unwrap();
        let units = campaign_units_cached(&root, &cache).unwrap();
        let unit = |id: &str| units.iter().find(|u| u.id == id).unwrap();
        assert_eq!(unit("ModeB").subgroup.as_deref(), Some("ModeA"));
        assert_eq!(unit("Other").subgroup.as_deref(), Some("ModeA"));
    }

    #[test]
    fn a_single_map_cannot_decide_another_maps_subgroup() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("content");
        let map = base.join("Intro.SC2Map");
        fs::create_dir_all(&map).unwrap();
        fs::write(
            base.join("UnitData.xml"),
            r#"<Catalog>
          <CUnit id="B"><LayoutButtons Face="One" AbilCmd="One,Execute"/></CUnit>
          <CUnit id="Loop" parent="Loop" SubgroupAlias="A">
            <LayoutButtons Face="Loop" AbilCmd="Loop,Execute"/>
          </CUnit>
        </Catalog>"#,
        )
        .unwrap();
        fs::write(
            map.join("UnitData.xml"),
            r#"<CUnit id="B"><SubgroupAlias value="A"/></CUnit>"#,
        )
        .unwrap();
        fs::create_dir_all(base.join("Final.SC2Map")).unwrap();
        fs::write(base.join("Final.SC2Map/UnitData.xml"), "<CUnit id='B'/>").unwrap();
        let units = campaign_units_cached(&base, &tmp.path().join("cache")).unwrap();
        let variants: Vec<_> = units.iter().filter(|u| u.id == "B").collect();
        assert_eq!(variants.len(), 2);
        assert_ne!(variants[0].scope, variants[1].scope);
        assert!(
            variants
                .iter()
                .any(|u| u.maps == ["Intro.SC2Map"] && u.subgroup.as_deref() == Some("A"))
        );
        assert!(
            variants
                .iter()
                .any(|u| u.maps == ["Final.SC2Map"] && u.subgroup.is_none())
        );
        assert_eq!(
            units
                .iter()
                .find(|u| u.id == "Loop")
                .unwrap()
                .subgroup
                .as_deref(),
            Some("")
        );
    }

    #[test]
    fn ambiguous_or_hidden_commands_never_supply_mixed_visibility() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("M.SC2Mod");
        let cache = tmp.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("UnitData.xml"),r#"<CUnit id="U">
          <AbilArray Link="Spell"/><AbilArray Link="Gate"/><AbilArray Link="Choice"/>
          <AbilArray Link="Hidden"/><AbilArray Link="Make"/><AbilArray Link="Mystery"/>
          <CardLayouts>
          <LayoutButtons Face="On" AbilCmd="Spell,On" Row="1"/>
          <LayoutButtons Face="Off" AbilCmd="Spell,Off" Column="1"/>
          <LayoutButtons Face="Locked" AbilCmd="Gate,Execute" Column="2"/>
          <LayoutButtons Face="Maybe" AbilCmd="Choice,Execute" Column="3" Requirements="IfClassA"/>
          <LayoutButtons Face="Maybe2" AbilCmd="Choice,Execute" Column="4"><Requirements value="IfClassB"/></LayoutButtons>
          <LayoutButtons Face="Hidden" AbilCmd="Hidden,Execute" Row="1" Column="1"/>
          <LayoutButtons Face="Build" AbilCmd="Make,Build1" Row="1" Column="2"/>
          <LayoutButtons Face="Unindexed" AbilCmd="Mystery,Execute" Row="1" Column="3"/>
        </CardLayouts></CUnit>"#).unwrap();
        fs::write(root.join("AbilData.xml"),r#"<Catalog>
          <CAbilBehavior id="Spell"><CmdButtonArray index="On"><Flags index="ToSelection" value="1"/></CmdButtonArray>
            <CmdButtonArray index="Off"><Flags index="IgnoreUser" value="1"/></CmdButtonArray></CAbilBehavior>
          <CAbilEffectTarget id="Gate"><CmdButtonArray index="Execute" State="Restricted"/></CAbilEffectTarget>
          <CAbilEffectTarget id="Hidden"><CmdButtonArray index="Execute"><Flags index="Hidden" value="1"/></CmdButtonArray></CAbilEffectTarget>
          <CAbilEffectTarget id="Mystery"><CmdButtonArray Requirements="Quest"/></CAbilEffectTarget>
          <CAbilBuild id="Make"><InfoArray index="Build1"><Button Requirements="Tech"/></InfoArray></CAbilBuild>
        </Catalog>"#).unwrap();
        let units = campaign_units_cached(&root, &cache).unwrap();
        let visible: Vec<_> = units[0]
            .commands
            .iter()
            .flat_map(|c| &c.positions)
            .filter(|p| p.review.is_none() && p.selection)
            .filter_map(|p| p.action.as_deref())
            .collect();
        assert_eq!(visible, ["Spell,On"]);
        assert_eq!(units[0].commands.len(), 6);
        assert!(
            !units[0]
                .commands
                .iter()
                .any(|c| matches!(c.button.as_str(), "Off" | "Hidden"))
        );
        fs::write(
            root.join("AbilData.xml"),
            r#"<CAbilBehavior id="Spell"><CmdButtonArray>"#,
        )
        .unwrap();
        let units = campaign_units_cached(&root, &cache).unwrap();
        assert!(
            units[0]
                .commands
                .iter()
                .flat_map(|c| &c.positions)
                .all(|pos| !pos.selection && pos.review.is_some())
        );
    }
}
