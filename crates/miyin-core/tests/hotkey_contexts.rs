//! 在独立的临时战役中验证目录继承、命令可见性和目标档案，绝不接触玩家目录。
use miyin_core::campaign_hotkeys::{CampaignUnit, DefaultSource, campaign_units};
use miyin_core::hotkeys::{self, Entry};
use std::fs;
use std::path::Path;

fn put(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn dep(root: &Path, source: &str, target: &str) {
    put(
        root,
        &format!("{source}/DocumentInfo"),
        &format!(
            "<DocInfo><Dependencies><Value>bnet:Campaign/0,file:{target}</Value></Dependencies></DocInfo>"
        ),
    );
}

fn unit<'a>(units: &'a [CampaignUnit], id: &str) -> &'a CampaignUnit {
    units.iter().find(|u| u.id == id).unwrap()
}

#[test]
fn dependencies_parent_layers_extra_tables_and_maps_keep_independent_writable_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    put(
        d,
        "Campaigns/Base.SC2Campaign/UnitData.xml",
        r#"<Catalog>
      <CUnit id="Building" default="1"><AbilArray Link="Make"/>
        <CardLayouts><LayoutButtons Type="Passive" Face="Decoration" Row="1" Column="2"/>
          <LayoutButtons Type="AbilCmd" Face="Old" AbilCmd="Make,Train1" Row="1" Column="3"/>
          <LayoutButtons Type="AbilCmd" Face="Gone" AbilCmd="Make,Train2" Row="2" Column="2"/>
        </CardLayouts>
      </CUnit></Catalog>"#,
    );
    put(
        d,
        "Campaigns/Base.SC2Campaign/AbilData.xml",
        r#"<CAbilTrain id="Make">
      <InfoArray index="Train1"><Button DefaultButtonFace="Old"/></InfoArray></CAbilTrain>"#,
    );
    dep(d, "Mods/Layer.SC2Mod", "Campaigns\\Base.SC2Campaign");
    put(
        d,
        "Mods/Layer.SC2Mod/UnitData.xml",
        r#"<CUnit id="Shop" parent="Building">
      <HotkeyAlias value="ShopShared"/><CardLayouts index="0">
        <LayoutButtons index="1" Face="New" Row="2"/><LayoutButtons index="2" removed="1"/>
      </CardLayouts></CUnit>"#,
    );
    put(
        d,
        "Mods/Layer.SC2Mod/ButtonData.xml",
        r#"<Catalog>
      <CButton id="New" HotkeyAlias="Stage"/><CButton id="Stage" HotkeyAlias="Real"/>
      <CButton id="Real" HotkeySet="Paired" Hotkey="Button/Hotkey/Field"/>
    </Catalog>"#,
    );
    put(
        d,
        "Mods/Layer.SC2Mod/GameHotkeys.txt",
        "Button/Hotkey/Field=G\nButton/Hotkey/Field_NRS=Control+H",
    );
    dep(d, "Mods/Child.SC2Mod", "mods\\LAYER.sc2mod");
    put(
        d,
        "Mods/Child.SC2Mod/Base.SC2Data/GameData.xml",
        r#"<Includes>
        <Catalog path="GameData/Balance.xml"/></Includes>"#,
    );
    put(
        d,
        "Mods/Child.SC2Mod/Base.SC2Data/GameData/Balance.xml",
        r#"<Catalog>
        <CUnit id="Shop"><CardLayouts index="0"><LayoutButtons index="1" Column="4"/></CardLayouts></CUnit>
        </Catalog>"#,
    );
    put(
        d,
        "Mods/Other.SC2Mod/UnitData.xml",
        r#"<CUnit id="Unused"><LayoutButtons Face="Never" Type="AbilCmd"/></CUnit>"#,
    );
    for (map, key) in [("06", "4"), ("07", "4"), ("08", "W"), ("09", "W")] {
        let path = format!("Maps/{map}.SC2Map");
        dep(d, &path, "Mods/Child.SC2Mod");
        put(
            d,
            &format!("{path}/zhCN.SC2Data/LocalizedData/GameHotkeys.txt"),
            &format!("Button/Hotkey/Field={key}\nUI/Hotkey/ControlGroupRecall4=4,Control+J"),
        );
        put(
            d,
            &format!("{path}/enUS.SC2Data/LocalizedData/GameHotkeys.txt"),
            "Button/Hotkey/Field=X",
        );
    }
    let units = campaign_units(d).unwrap();
    assert_eq!(units.len(), 2);
    assert_ne!(units[0].scope, units[1].scope);
    for (u, key) in units.iter().zip(["4", "W"]) {
        assert_eq!(u.id, "Shop");
        assert_eq!(u.maps.len(), 2);
        assert_eq!(u.commands.len(), 1);
        assert_eq!(u.globals["ControlGroupRecall4"], "4,Control+J");
        let c = &u.commands[0];
        assert_eq!(
            (c.button.as_str(), c.slot, c.key.as_str()),
            ("New", 14, key)
        );
        assert_eq!(c.variants["NRS"], "Control+H");
        assert_eq!(c.hotkey_set.as_deref(), Some("Paired"));
        assert_eq!(c.binding_id.as_deref(), Some("Real/ShopShared"));
        assert_eq!(c.positions[0].action.as_deref(), Some("Make,Train1"));
        assert_eq!(c.positions[0].review, None);
    }
}

#[test]
fn show_use_validators_and_restricted_commands_never_become_unconditional() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    put(
        d,
        "UnitData.xml",
        r#"<CUnit id="Hero">
      <AbilArray Link="Spell"/><CardLayouts>
        <LayoutButtons Face="Yes" AbilCmd="Spell,On" Requirements="A"/>
        <LayoutButtons Face="No" AbilCmd="Spell,Off" Requirements="B" Column="1"/>
        <LayoutButtons Face="Impossible" AbilCmd="Spell,On" Requirements="None" Column="2"/>
        <LayoutButtons Face="Branch" AbilCmd="Spell,On" Requirements="Positive" Column="3"/>
        <LayoutButtons Face="Dynamic" AbilCmd="Spell,On" Column="4"><ValidatorArray value="TargetAlive"/></LayoutButtons>
        <LayoutButtons Face="Cycle" AbilCmd="Spell,On" Row="1" Requirements="Loop"/>
        <LayoutButtons Face="Hidden" AbilCmd="Spell,Hidden" Row="1" Column="1"/>
        <LayoutButtons Face="Gated" AbilCmd="Spell,Restricted" Row="1" Column="2"/>
        <LayoutButtons Face="Passive" Type="Passive" AbilCmd="Spell,On" Row="2"/>
        <LayoutButtons Face="Valid" AbilCmd="Spell,On" Row="2" Column="1"><Validator value="HaveA"/></LayoutButtons>
        <LayoutButtons Face="Contradiction" AbilCmd="Spell,On" Requirements="Both"/>
      </CardLayouts></CUnit>"#,
    );
    put(
        d,
        "AbilData.xml",
        r#"<CAbilBehavior id="Spell">
      <CmdButtonArray index="On"><Flags index="ToSelection" value="1"/></CmdButtonArray>
      <CmdButtonArray index="Off"/><CmdButtonArray index="Hidden" State="Hidden"/>
      <CmdButtonArray index="Restricted" State="Restricted"/></CAbilBehavior>"#,
    );
    put(
        d,
        "RequirementData.xml",
        r#"<Catalog>
      <CRequirement id="A"><NodeArray index="Show" Link="Have"/><NodeArray index="Use" Link="1"/></CRequirement>
      <CRequirement id="B"><NodeArray index="Use" Link="Lack"/></CRequirement>
      <CRequirement id="Both"><Show value="Have"/><Use value="Lack"/></CRequirement>
      <CRequirement id="None"><NodeArray index="Use" Link="0"/></CRequirement>
      <CRequirement id="Positive" Show="AboveZero"/>
    </Catalog>"#,
    );
    put(
        d,
        "RequirementNodeData.xml",
        r#"<Catalog>
      <CRequirementConst id="0"/><CRequirementConst id="1" Value="1"/>
      <CRequirementCountUpgrade id="Have"><Count Link="Career" State="CompleteOnly"/></CRequirementCountUpgrade>
      <CRequirementNot id="Lack"><OperandArray value="Have"/></CRequirementNot>
      <CRequirementGT id="AboveZero"><OperandArray value="Have"/><OperandArray value="0"/></CRequirementGT>
      <CRequirementNot id="Loop"><OperandArray value="Loop"/></CRequirementNot>
    </Catalog>"#,
    );
    put(
        d,
        "ValidatorData.xml",
        r#"<CValidatorPlayerRequirement id="HaveA" Find="1" Value="A"/>"#,
    );
    let items = campaign_units(d).unwrap();
    let buttons = &unit(&items, "Hero").commands;
    assert_eq!(buttons.len(), 7);
    let at = |face: &str| &buttons.iter().find(|c| c.button == face).unwrap().positions[0];
    assert!(at("Yes").selection);
    assert_eq!(at("Yes").requires, at("Branch").requires);
    assert_eq!(at("Yes").requires, at("Valid").requires);
    assert_eq!(at("No").requires, [format!("!{}", at("Yes").requires[0])]);
    for face in ["Dynamic", "Cycle", "Gated"] {
        assert!(at(face).review.is_some());
        assert!(!at(face).selection);
    }
}

#[test]
fn galaxy_unlocks_are_per_map_and_listeners_comments_and_literals_are_inert() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    put(
        d,
        "Mods/A.SC2Mod/UnitData.xml",
        r#"<CUnit id="Base"><AbilArray Link="Train"/><AbilArray Link="Skill"/>
      <CardLayouts><LayoutButtons Face="Create" AbilCmd="Train,Train1"/>
      <LayoutButtons Face="Cast" Column="1" AbilCmd="Skill,Execute"/></CardLayouts>
    </CUnit>"#,
    );
    put(
        d,
        "Mods/A.SC2Mod/AbilData.xml",
        r#"<Catalog>
      <CAbilTrain id="Train"><InfoArray index="Train1"><Unit value="A"/><Unit value="B"/>
      <Button DefaultButtonFace="Create"/></InfoArray></CAbilTrain>
      <CAbilEffectTarget id="Skill"><CmdButtonArray index="Execute"/></CAbilEffectTarget>
    </Catalog>"#,
    );
    for name in ["One.SC2Map", "Two.SC2Map"] {
        dep(d, name, "Mods/A.SC2Mod")
    }
    put(
        d,
        "One.SC2Map/MapScript.galaxy",
        r#"void unlock() {
        if (TechTreeUpgradeCount(1, "ClassA", c_techCountCompleteOnly) > 0) {
            TechTreeUnitAllow(1, "A", true);
        }
        TechTreeAbilityAllow(1, AbilityCommand("Skill", 0), false);
    }"#,
    );
    put(
        d,
        "Two.SC2Map/MapScript.galaxy",
        r#"// TechTreeUnitAllow(1, "A", true);
        /* TechTreeAbilityAllow(1, AbilityCommand("Skill", 0), false); */
        TriggerAddEventUnitAbility(t, null, AbilityCommand("Skill", 0), 0, false);
        string ignored = "TechTreeUnitAllow(1, \"B\", false)";"#,
    );
    let units = campaign_units(d).unwrap();
    assert_eq!(units.len(), 2);
    let first = units.iter().find(|u| u.maps == ["One.SC2Map"]).unwrap();
    assert!(
        first.commands[0].positions[0]
            .review
            .as_ref()
            .unwrap()
            .contains("ClassA")
    );
    assert!(first.commands[1].positions[0].review.is_some());
    assert!(
        units
            .iter()
            .find(|u| u.maps == ["Two.SC2Map"])
            .unwrap()
            .commands
            .iter()
            .all(|c| c.positions[0].review.is_none())
    );
}

#[test]
fn alias_ambiguity_morph_and_unknown_dependency_are_retained_for_review() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    dep(d, "M.SC2Map", "Mods/Missing.SC2Mod");
    put(
        d,
        "M.SC2Map/UnitData.xml",
        r#"<CUnit id="A"><AbilArray Link="Change"/>
       <CardLayouts><LayoutButtons Face="Form" AbilCmd="Change,Execute" Column="3"/></CardLayouts>
    </CUnit>"#,
    );
    put(
        d,
        "M.SC2Map/AbilData.xml",
        r#"<CAbilMorph id="Change">
       <CmdButtonArray index="Execute"><Flags index="ToSelection" value="1"/></CmdButtonArray>
       <InfoArray Unit="B"/></CAbilMorph>"#,
    );
    put(
        d,
        "M.SC2Map/ButtonData.xml",
        r#"<Catalog><CButton id="Form" HotkeyAlias="Other"/>
       <CButton id="Other" Universal="1"/></Catalog>"#,
    );
    put(
        d,
        "M.SC2Map/GameHotkeys.txt",
        "Button/Hotkey/Form=4\nButton/Hotkey/Other=V",
    );
    let units = campaign_units(d).unwrap();
    let c = &unit(&units, "A").commands[0];
    assert_eq!(c.binding_id.as_deref(), Some("Other"));
    assert_eq!(c.declared_key.as_deref(), Some("4"));
    assert_eq!(c.key, "V");
    assert!(c.positions[0].review.is_some());
    assert_eq!(c.positions[0].morph.as_deref(), Some("B"));
    assert!(!c.positions[0].selection);
}

#[test]
fn default_sources_and_menu_paths_are_not_conflated() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    put(
        d,
        "UnitData.xml",
        r#"<CUnit id="A"><AbilArray Link="Fire"/><CardLayouts>
       <LayoutButtons Type="Submenu" Face="Page" SubmenuCardId="More" State="Restricted"/>
       <LayoutButtons Face="Blank" AbilCmd="Fire,Execute" Column="1"/>
       <LayoutButtons Face="Empty" AbilCmd="Fire,Execute" Column="2"/>
       <LayoutButtons Face="Unknown" AbilCmd="Fire,Execute" Column="3"/>
      </CardLayouts><CardLayouts CardId="More"><LayoutButtons Face="More" AbilCmd="Fire,Execute"/></CardLayouts>
      <CardLayouts CardId="Lost"><LayoutButtons Face="Lost" AbilCmd="Fire,Execute"/></CardLayouts>
    </CUnit>"#,
    );
    put(
        d,
        "AbilData.xml",
        r#"<CAbilEffectInstant id="Fire"><CmdButtonArray index="Execute"/></CAbilEffectInstant>"#,
    );
    put(
        d,
        "ButtonData.xml",
        r#"<Catalog><CButton id="Blank" Hotkey=""/><CButton id="Unknown"/></Catalog>"#,
    );
    put(
        d,
        "GameHotkeys.txt",
        "Button/Hotkey/Empty=\nButton/Hotkey/More=R\nButton/Hotkey/Lost=R",
    );
    let units = campaign_units(d).unwrap();
    let at = |id: &str| units[0].commands.iter().find(|c| c.button == id).unwrap();
    assert_eq!(at("Blank").source, DefaultSource::Unbound);
    assert_eq!(at("Empty").source, DefaultSource::Unbound);
    assert_eq!(at("Unknown").source, DefaultSource::Unknown);
    assert_eq!(at("More").source, DefaultSource::Local);
    assert!(at("More").positions[0].review.is_some());
    assert!(at("Lost").positions[0].review.is_some());
}

#[test]
fn client_selected_name_and_explicit_clears_survive_real_writer_and_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    put(
        d,
        "Variables.txt",
        "\u{feff}hotkeyprofile=\"Preferred\"\r\nlocaleiddata=enUS\r\n",
    );
    let mut original = String::from(
        "\u{feff}[Settings]\r\nAllowSetConflicts=1\r\n[Hotkeys]\r\nTargetChoose=LeftMouseButton,Q\r\n[Commands]\r\n",
    );
    for n in 0..149 {
        original.push_str(&format!("Blank{n}/U=\r\n"))
    }
    let name = "Accounts/Account/Hotkeys/Preferred.SC2Hotkeys";
    put(d, name, &original);
    put(d, "Hotkeys/Newer.SC2Hotkeys", "[Commands]\n");
    let list = hotkeys::scan(d).unwrap();
    assert_eq!(hotkeys::settings(d).locale.as_deref(), Some("enus"));
    let matches: Vec<_> = list.iter().filter(|p| p.current == Some(true)).collect();
    assert_eq!(matches.len(), 1);
    assert_eq!(Path::new(&matches[0].path), d.join(name));
    let path = d.join(name);
    let backup = d.join("backup");
    let before = hotkeys::parse(&hotkeys::read(&path).unwrap());
    let changes: Vec<_> = ["Universal", "Alias/Shared"]
        .into_iter()
        .map(|id| Entry {
            section: "commands".into(),
            id: id.into(),
            value: "Control+Shift+E,Alt+X".into(),
        })
        .collect();
    let (saved, _) = hotkeys::update(d, &path, &before, &changes, &backup).unwrap();
    let reopened = hotkeys::parse(&hotkeys::read(&path).unwrap());
    assert_eq!(saved, reopened);
    assert_eq!(reopened.iter().filter(|e| e.value.is_empty()).count(), 149);
    assert!(changes.iter().all(|e| reopened.contains(e)));
    hotkeys::restore_last(d, &path, &saved, &backup).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    put(
        d,
        "Accounts/Another/Hotkeys/Preferred.SC2Hotkeys",
        "[Commands]\n",
    );
    assert_eq!(
        hotkeys::scan(d)
            .unwrap()
            .iter()
            .filter(|p| p.current == Some(true))
            .count(),
        2
    );
}

#[test]
fn restore_deleted_slot_and_triggered_command_require_new_evidence() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    put(
        d,
        "UnitData.xml",
        r#"<Catalog>
    <CUnit id="Original" HotkeyAlias="Proxy"><AbilArray Link="Train"/>
      <CardLayouts>
        <LayoutButtons Face="Discarded" Row="2" Column="4" AbilCmd="Train,Train1"/>
        <LayoutButtons Face="Conditional" Column="1" AbilCmd="Train,Train2"/>
      </CardLayouts></CUnit>
    <CUnit id="Proxy" HotkeyAlias="Shared"/>
    <CUnit id="Original"><CardLayouts index="0"><LayoutButtons index="0" removed="1"/></CardLayouts></CUnit>
    <CUnit id="Original"><CardLayouts index="0"><LayoutButtons index="0" Face="New" Column="2" AbilCmd="Train,Train1"/></CardLayouts></CUnit>
    </Catalog>"#,
    );
    put(
        d,
        "AbilData.xml",
        r#"<CAbilTrain id="Train">
      <InfoArray index="Train1"><Button DefaultButtonFace="New"/></InfoArray>
      <InfoArray index="Train2"><Button DefaultButtonFace="Conditional" Requirements="Allowed"/></InfoArray>
    </CAbilTrain>"#,
    );
    put(
        d,
        "RequirementData.xml",
        r#"<CRequirement id="Allowed"><Use value="1"/></CRequirement>"#,
    );
    put(
        d,
        "RequirementNodeData.xml",
        r#"<CRequirementConst id="1" Value="1"/>"#,
    );
    put(
        d,
        "MapScript.galaxy",
        r#"void setTech() { TechTreeSpecificRequirementEnable(1, "Allowed", false); }"#,
    );
    let units = campaign_units(d).unwrap();
    let u = unit(&units, "Original");
    let at = |name: &str| u.commands.iter().find(|c| c.button == name).unwrap();
    assert_eq!(at("New").binding_id.as_deref(), Some("New/Shared"));
    assert_eq!(at("New").slot, 2);
    let restored = serde_json::to_value(&at("New").positions[0]).unwrap();
    assert!(restored["inherit"]["row"].is_null());
    assert_eq!(restored["inherit"]["column"], 2);
    assert!(at("New").positions[0].review.is_some());
    assert!(
        at("Conditional").positions[0]
            .review
            .as_deref()
            .unwrap()
            .contains("脚本")
    );
}
