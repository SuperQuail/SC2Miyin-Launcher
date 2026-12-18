//! 通过战役单位接口验证键表、按钮定义和命令卡的组合。
use miyin_core::campaign_hotkeys::{CampaignUnit, campaign_units};
use std::fs;

fn campaign(layout: &str, buttons: &str, keys: &str) -> Vec<CampaignUnit> {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Demo.SC2Mod");
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("UnitData.xml"),
        format!("<Catalog>{layout}</Catalog>"),
    )
    .unwrap();
    if !buttons.is_empty() {
        fs::write(
            root.join("ButtonData.xml"),
            format!("<Catalog>{buttons}</Catalog>"),
        )
        .unwrap();
    }
    if !keys.is_empty() {
        fs::write(root.join("GameHotkeys.txt"), keys).unwrap();
    }
    campaign_units(tmp.path()).unwrap()
}

#[test]
fn missing_hotkey_table_does_not_hide_actions_or_create_inert_commands() {
    let units = campaign(
        r#"<CUnit id="U">
          <CardLayouts index="0">
            <LayoutButtons Face="Heal" Type="AbilCmd" AbilCmd="Heal,Execute"/>
            <LayoutButtons Face="Train" AbilCmd="Train,Train1" Column="1"/>
            <LayoutButtons><Face value="Cloud"/><Type value="AbilCmd"/><Row value="2"/><Column value="3"/></LayoutButtons>
            <LayoutButtons Face="Decoration"/>
            <LayoutButtons Face="Gone" Type="AbilCmd" removed="1"/>
            <LayoutButtons Face="Passive" Type="Passive" AbilCmd="Heal,Execute"/>
            <LayoutButtons Face="Locked" AbilCmd="255,255"/>
          </CardLayouts>
          <CardLayouts index="1" removed="1"><LayoutButtons Face="GoneToo" Type="AbilCmd"/></CardLayouts>
        </CUnit>"#,
        "",
        "",
    );
    assert_eq!(units.len(), 1);
    let rows: Vec<_> = units[0]
        .commands
        .iter()
        .map(|c| (c.button.as_str(), c.slot))
        .collect();
    assert_eq!(rows, [("Heal", 0), ("Train", 1), ("Cloud", 13)]);
    assert!(units[0].commands.iter().all(|c| c.key.is_empty()));
}

#[test]
fn custom_menus_need_no_key_and_cleared_commands_stay_hidden() {
    let units = campaign(
        r#"<CUnit id="U"><CardLayouts>
           <LayoutButtons Type="Submenu" Face="Learn" AbilCmd=""/>
           <LayoutButtons Type="SelectBuilder" Face="SelectBuilder"/>
           <LayoutButtons Face="Armor" AbilCmd=""/>
           <LayoutButtons Face="Lost" Type="AbilCmd"><AbilCmd value=""/></LayoutButtons>
           <LayoutButtons Face="Placeholder" Type="AbilCmd" AbilCmd="255,255"/>
           <LayoutButtons Face="Keep" Type="AbilCmd" Column="1"/>
          </CardLayouts></CUnit>"#,
        r#"<CButton id="Learn"/><CButton id="Keep" parent="Base" Hotkey=""/>
           <CButton id="Base" Hotkey="Control+T"/>"#,
        "Button/Hotkey/Armor=A\nButton/Hotkey/Lost=B\nButton/Hotkey/Placeholder=P\n",
    );
    let commands = &units[0].commands;
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[0].button, "Learn");
    assert!(commands[0].missing_default);
    assert_eq!(commands[1].button, "Keep");
    assert!(commands[1].key.is_empty() && !commands[1].missing_default);
}

#[test]
fn passive_buttons_cannot_be_edited_even_with_a_key_or_an_incomplete_override() {
    let units = campaign(
        r#"<CUnit id="Beast">
            <LayoutButtons Face="Ravage" Type="Passive" AbilCmd="Something,Execute"/>
            <LayoutButtons Face="Ravage" index="3"/>
            <LayoutButtons Face="Hidden"><Type value="Passive"/></LayoutButtons>
           </CUnit>
           <CUnit id="Caster"><LayoutButtons Face="Ravage" Type="AbilCmd" AbilCmd="Spell,Execute"/></CUnit>"#,
        "",
        "Button/Hotkey/Ravage=R\nButton/Hotkey/Hidden=H",
    );
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].id, "Caster");
    assert_eq!(units[0].commands[0].key, "R");
}

#[test]
fn referenced_and_literal_keys_are_distinct_from_aliases_sets_and_missing_keys() {
    let units = campaign(
        r#"<CUnit id="Caster"><CardLayouts>
         <LayoutButtons Face="Fire" Type="AbilCmd"/>
         <LayoutButtons Face="Literal" Type="AbilCmd" Column="1"/>
         <LayoutButtons Face="Blank" Type="AbilCmd" Column="2"/>
         <LayoutButtons Face="Unknown" Type="AbilCmd" Column="3"/>
         <LayoutButtons Face="Attack" Type="AbilCmd" AbilCmd="attack,Execute" Column="4"/>
        </CardLayouts></CUnit>"#,
        r#"<CButton id="Fire" parent="Weapon"><HotkeyAlias value="Blast"/></CButton>
           <CButton id="Weapon"><Hotkey value="Button/Hotkey/Shoot"/><HotkeySet value="WeaponToggle"/></CButton>
           <CButton id="Literal"><Hotkey value="Control+T"/><Universal value="1"/></CButton>
           <CButton id="Blank"><HotkeySet value="Ctrl+v"/></CButton>
           <CButton id="Unknown" parent="Loop"><HotkeySet value="Ctrl+c"/></CButton>
           <CButton id="Loop" parent="Unknown"/>"#,
        "Button/Hotkey/Shoot=Q,E\nButton/Hotkey/Blank=\n",
    );
    let c = &units[0].commands;
    assert_eq!(c.len(), 4);
    assert_eq!(c[0].key, "Q,E");
    assert_eq!(c[0].binding_id.as_deref(), Some("Blast/Caster"));
    assert_eq!(c[0].hotkey_set.as_deref(), Some("WeaponToggle"));
    assert_eq!(c[1].key, "Control+T");
    assert_eq!(c[1].binding_id.as_deref(), Some("Literal"));
    assert!(c[2].key.is_empty() && !c[2].missing_default);
    assert!(c[3].key.is_empty() && c[3].missing_default);
}

#[test]
fn one_command_keeps_every_active_card_position_once() {
    let units = campaign(
        r#"<CUnit id="U">
          <CardLayouts index="0"><LayoutButtons Face="Switch" Type="Passive"/></CardLayouts>
          <CardLayouts index="1"><LayoutButtons Face="Switch" Type="AbilCmd" Row="1" Column="1"/></CardLayouts>
          <CardLayouts CardId="Build">
            <LayoutButtons Face="Switch" Type="AbilCmd"/>
            <LayoutButtons Face="Switch" Type="AbilCmd"/>
          </CardLayouts>
        </CUnit>"#,
        "",
        "Button/Hotkey/Switch=A",
    );
    assert_eq!(units[0].commands.len(), 1);
    let command = &units[0].commands[0];
    assert_eq!(command.slot, 6);
    let pages: Vec<_> = command
        .positions
        .iter()
        .map(|p| (p.card.as_str(), p.slot))
        .collect();
    assert_eq!(pages, [("1", 6), ("Build", 0)]);
}
