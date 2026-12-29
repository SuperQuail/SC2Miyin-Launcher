//! 只有子组别名能把不同单位放到同一个 Tab 子组。选取别名、快捷键别名、
//! 子组优先级和向选区发送命令的标记都不能单独证明按钮会同时显示。

use super::{CommandPosition, attr, raw_attr};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Subgroups(BTreeMap<String, Rule>);

#[derive(Default, Serialize, Deserialize)]
struct Rule {
    alias: Option<String>,
    parent: Option<String>,
    separate: bool,
    map_only: bool,
}

impl Subgroups {
    pub fn read(&mut self, id: &str, tag: &BytesStart<'_>) {
        let rule = self.0.entry(id.to_string()).or_default();
        match tag.name().as_ref() {
            b"CUnit" => {
                if let Some(parent) = attr(tag, b"parent") {
                    rule.parent = Some(parent);
                }
                if let Some(alias) = raw_attr(tag, b"SubgroupAlias") {
                    rule.alias = Some(alias);
                }
            }
            b"SubgroupAlias" => rule.alias = Some(attr(tag, b"value").unwrap_or_default()),
            b"Flags" if attr(tag, b"index").as_deref() == Some("IndividualSubgroups") => {
                rule.separate |= !matches!(attr(tag, b"value").as_deref(), Some("0" | "false"));
            }
            _ => {}
        }
    }

    pub fn mark_map_rules(&mut self) {
        for rule in self.0.values_mut() {
            rule.map_only = rule.alias.is_some() || rule.parent.is_some();
        }
    }

    pub fn extend(&mut self, other: Self) {
        for (id, next) in other.0 {
            let Some(current) = self.0.get_mut(&id) else {
                self.0.insert(id, next);
                continue;
            };
            // 单张地图的子组覆盖不能传播到公共单位或其他关卡。
            let differs = |a: &Option<String>, b: &Option<String>| {
                a != b && ((a.is_some() && b.is_some()) || current.map_only || next.map_only)
            };
            current.separate |= next.separate
                || differs(&current.alias, &next.alias)
                || differs(&current.parent, &next.parent);
            current.map_only &= next.map_only;
            current.alias = current.alias.take().or(next.alias);
            current.parent = current.parent.take().or(next.parent);
        }
    }

    pub fn resolve(&self, id: &str) -> Option<String> {
        let mut current = id;
        let mut alias = None;
        let mut depth = 0;
        while let Some(rule) = self.0.get(current) {
            if depth >= 32 || rule.separate {
                return Some(String::new());
            }
            depth += 1;
            alias = alias.or(rule.alias.as_deref());
            let Some(parent) = &rule.parent else { break };
            current = parent;
        }
        alias.map(|name| match name {
            "##id##" => id.to_owned(),
            s if s.contains('#') => String::new(),
            s => s.to_owned(),
        })
    }
}

/// 隐藏、忽略用户操作、限制状态和条件按钮不能凭格位推断为混编同屏。
pub(super) fn gated(tag: &BytesStart<'_>) -> bool {
    attr(tag, b"Requirements").is_some() || attr(tag, b"State").is_some_and(|s| s != "Available")
}

pub(super) fn gate_field(tag: &BytesStart<'_>) -> bool {
    match tag.name().as_ref() {
        b"Requirements" => attr(tag, b"value").is_some(),
        b"State" => attr(tag, b"value").is_some_and(|s| s != "Available"),
        b"Flags" => {
            matches!(
                attr(tag, b"index").as_deref(),
                Some("Hidden" | "IgnoreUser")
            ) && !matches!(attr(tag, b"value").as_deref(), Some("0" | "false"))
        }
        _ => false,
    }
}

/// 技能表损坏时保留单单位编辑能力，但不再根据不完整的条件自动调整混编按键。
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Restrictions {
    blocked: BTreeSet<String>,
    incomplete: bool,
}

impl Restrictions {
    pub fn parse(text: &str) -> Self {
        match restricted(text) {
            Some(blocked) => Self {
                blocked,
                incomplete: false,
            },
            None => Self {
                incomplete: true,
                ..Self::default()
            },
        }
    }

    pub fn extend(&mut self, other: Self) {
        self.incomplete |= other.incomplete;
        self.blocked.extend(other.blocked);
    }

    pub fn apply(&self, pos: &mut CommandPosition) {
        let Some(action) = &pos.action else { return };
        if self.incomplete
            || self.blocked.contains(action)
            || action
                .split_once(',')
                .is_some_and(|(id, _)| self.blocked.contains(id))
        {
            pos.action = None;
        }
    }
}

/// 每条 AbilCmd 单独判断，不能把 Cancel 按钮的限制套给 Execute。
fn restricted(text: &str) -> Option<BTreeSet<String>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().expand_empty_elements = true;
    let mut result = BTreeSet::new();
    let mut ability = None;
    let mut command = None;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) if tag.name().as_ref().starts_with(b"CAbil") => {
                ability = attr(&tag, b"id");
            }
            Event::Start(tag) if ability.is_some() => {
                let name = tag.name();
                if matches!(name.as_ref(), b"CmdButtonArray" | b"InfoArray") {
                    command = Some(attr(&tag, b"index").unwrap_or_default());
                }
                if let (Some(id), Some(index)) = (&ability, &command) {
                    let restricted = match name.as_ref() {
                        b"CmdButtonArray" | b"InfoArray" | b"Button" => {
                            gated(&tag) || attr(&tag, b"removed").as_deref() == Some("1")
                        }
                        _ => gate_field(&tag),
                    };
                    if restricted {
                        // 无索引时无法定位具体命令，只对这个技能放弃推断。
                        result.insert(if index.is_empty() {
                            id.clone()
                        } else {
                            format!("{id},{index}")
                        });
                    }
                }
            }
            Event::End(tag) => match tag.name().as_ref() {
                b"CmdButtonArray" | b"InfoArray" => command = None,
                name if name.starts_with(b"CAbil") => ability = None,
                _ => {}
            },
            Event::Eof => return ability.is_none().then_some(result),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::campaign_hotkeys::{campaign_units_cached, layouts::BaseCards};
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
        let mut units = campaign_units_cached(&root, &cache).unwrap();
        assert_eq!(units, campaign_units_cached(&root, &cache).unwrap());
        let unit = |id: &str| units.iter().find(|u| u.id == id).unwrap();
        assert_eq!(unit("ModeB").subgroup.as_deref(), Some("ModeA"));
        assert_eq!(unit("Child").subgroup.as_deref(), Some("ModeA"));
        assert_eq!(unit("Solo").subgroup.as_deref(), Some(""));
        assert_eq!(unit("Other").subgroup, None);
        let pos = &unit("ModeB").commands[0].positions[0];
        assert_eq!(pos.action.as_deref(), Some("Two,Execute"));
        assert_eq!(pos.map.as_deref(), Some("Maps/Level.SC2Map"));
        let mut base = BaseCards::default();
        base.extend(
            r#"<Catalog><CUnit id="ModeB"><SubgroupAlias value="Base"/></CUnit>
          <CUnit id="Other"><SubgroupAlias value="ModeA"/></CUnit></Catalog>"#,
        )
        .unwrap();
        base.resolve(&mut units);
        assert_eq!(
            units
                .iter()
                .find(|u| u.id == "ModeB")
                .unwrap()
                .subgroup
                .as_deref(),
            Some("ModeA")
        );
        assert_eq!(
            units
                .iter()
                .find(|u| u.id == "Other")
                .unwrap()
                .subgroup
                .as_deref(),
            Some("ModeA")
        );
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
        let units = campaign_units_cached(&base, &tmp.path().join("cache")).unwrap();
        assert_eq!(units.len(), 2);
        assert!(
            units
                .iter()
                .all(|unit| unit.subgroup.as_deref() == Some(""))
        );
    }

    #[test]
    fn ambiguous_or_hidden_commands_never_supply_mixed_visibility() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("M.SC2Mod");
        let cache = tmp.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("UnitData.xml"),r#"<CUnit id="U"><CardLayouts>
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
            .filter_map(|p| p.action.as_deref())
            .collect();
        assert_eq!(visible, ["Spell,On"]);
        assert_eq!(units[0].commands.len(), 8);
        let mut units = units;
        let mut base = BaseCards::default();
        base.extend_abilities(r#"<CAbilBehavior id="Spell"><CmdButtonArray>"#);
        base.resolve(&mut units);
        assert!(
            units[0]
                .commands
                .iter()
                .flat_map(|c| &c.positions)
                .all(|pos| pos.action.is_none())
        );
    }
}
