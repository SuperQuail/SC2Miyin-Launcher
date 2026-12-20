//! 聊天指令的只读验收。样本库必须显式指定，缓存始终写到独立的临时目录。
use std::fs;
use std::time::Instant;

use super::*;
use crate::campaign::package::{Payload, PayloadTarget};
use crate::library::{Binding, LibraryIndex, Patch, Variant};

#[test]
#[ignore = "仅用于显式指定的只读样本库"]
fn read_only_commands_samples() {
    let Some(root) = std::env::var_os("MIYIN_TEST_COMMANDS_LIBRARY").filter(|s| !s.is_empty())
    else {
        return;
    };
    let cache = tempfile::tempdir().unwrap();
    let lib = Library::new(root);
    let before = fs::read(lib.index_path()).unwrap();
    for (slot, item) in lib.panel_index().unwrap().slots {
        for variant in item.variants {
            let start = Instant::now();
            let result = scan(&lib, &slot, &variant.id, true, cache.path()).unwrap();
            let cold = start.elapsed().as_micros();
            let start = Instant::now();
            let warm = scan(&lib, &slot, &variant.id, false, cache.path()).unwrap();
            let cached = start.elapsed().as_micros();
            assert_eq!(result, warm);
            println!(
                "COMMANDS {}",
                serde_json::json!({
                    "slot": slot, "id": variant.id, "version": variant.version,
                    "scan_us": cold, "cached_us": cached, "result": result
                })
            );
        }
    }
    assert_eq!(before, fs::read(lib.index_path()).unwrap());
}

fn parse(script: &str, texts: &[String]) -> GameCommands {
    let mut result = GameCommands::default();
    let mut help = hints::Help::default();
    galaxy::parse(
        script,
        "",
        texts,
        &mut help,
        &mut result.commands,
        &mut result.partial,
    );
    help.apply(&mut result.commands);
    result
}

fn get<'a>(result: &'a GameCommands, command: &str) -> &'a GameCommand {
    result
        .commands
        .iter()
        .find(|row| row.command == command)
        .unwrap_or_else(|| panic!("missing {command} in {result:?}"))
}

fn trigger(name: &str, command: &str, action: &str) -> String {
    format!(
        r#"
    bool {name}_Func (bool testConds, bool runActions) {{
        {action}
        return true;
    }}
    void {name}_Init () {{
        {name} = TriggerCreate("{name}_Func");
        TriggerAddEventChatMessage({name}, c_playerAny, "{command}", true);
    }}
    "#
    )
}

const MINERALS: &str =
    "PlayerModifyPropertyInt(EventPlayer(), c_playerPropMinerals, c_playerPropOperAdd, 5000);";

#[test]
fn same_action_merges_aliases_but_parameters_stay_separate() {
    let script = trigger("min", "-minerals", MINERALS)
        + r#"
        TriggerAddEventChatMessage(min, c_playerAny, "-m", true);
        TriggerAddEventChatMessage(min, c_playerAny, "-m", true);
        TriggerAddEventChatMessage(amount, 1, "-minerals ", false);
        bool amount_Func() {
            UnitSetPropertyFixed(u, c_unitPropResources, StringToInt(StringWord(EventChatMessage(false), 2)));
            return true;
        }"#;
    let mut result = parse(&script, &[]);
    assert!(!result.partial);
    result.commands.sort_by_key(|row| row.usage.len());
    assert_eq!(result.commands.len(), 2);
    let row = &result.commands[0];
    let with_parameter = &result.commands[1];
    assert_eq!(with_parameter.command, "-minerals");
    assert_eq!(with_parameter.usage, "数值");
    assert!(with_parameter.aliases.is_empty());
    assert_eq!(
        serde_json::to_value(row).unwrap(),
        serde_json::json!({
            "command": "-minerals", "aliases": ["-m"], "description": "增加 5000 晶矿",
            "developer": false, "scope": "", "usage": ""
        })
    );
}

#[test]
fn prefix_branches_keep_their_own_conditions_and_localized_hints() {
    let script = r#"
        TriggerAddEventChatMessage(difficulty, c_playerAny, "-", false);
        bool difficulty_Func () {
            lv_cmd = StringCase(EventChatMessage(false), false);
            if ((lv_cmd == "-normal")) { SetDifficulty(0, StringExternal("D/Normal")); }
            else if (StringEqual(lv_cmd, "-hard", false)) { SetDifficulty(1, StringExternal("D/Hard")); }
            else if ("-brutal" == lv_cmd) { SetDifficulty(2, StringExternal("D/Brutal")); }
            else if (lv_cmd == "-nightmare") { SetDifficulty(3, StringExternal("D/Nightmare")); }
            if (other == "-unrelated") { Test(); }
            if (lv_cmd == "-secret") { if (GameCheatsEnabled(c_gameCheatCategoryDevelopment)) { Test(); } }
        }"#;
    let result = parse(script,&[
        "D/Normal=普通难度。文字\nD/Hard=<c val=\"red\">困难难度</c>。文字\nD/Brutal=残酷难度\nD/Nightmare=噩梦难度".into(),
        "D/Hard=Hard".into(),
    ]);
    assert!(!result.partial);
    assert_eq!(result.commands.len(), 5);
    assert_eq!(get(&result, "-hard").description, "切换至困难难度");
    assert!(get(&result, "-secret").developer);
    for name in ["-normal", "-hard", "-brutal", "-nightmare"] {
        let row = get(&result, name);
        assert!(row.aliases.is_empty() && !row.developer && row.usage.is_empty());
    }
}

#[test]
fn localized_author_list_only_labels_registered_commands() {
    let script = trigger(
        "libA_gt_DebugCheatlist",
        "thievescant",
        r#"UIDisplayMessage(all, area, StringExternal("Hint"));"#,
    ) + &trigger(
        "libA_gt_DebugRoll",
        "thistimeforsure",
        "gv_rerolls += 3; gv_bans += 3;",
    ) + r#"
        TriggerAddEventChatMessage(remove, 1, "begone", false);
        bool remove_Func() {
            lv_talentName = StringSub(EventChatMessage(false), 8, 263);
            libA_gf_CurseTime(false,0);
            return true;
        }
        TriggerAddEventChatMessage(choose, 1, "whenigrowup", false);
        bool choose_Func() { gv_class = StringToInt(StringSub(EventChatMessage(false), 13, 100)); }
        "#;
    let result = parse(&script, &[
        "Hint=作弊码：奖励：<c val=\"123\">thistimeforsure.</c>。<n/>移除天赋：begone [天赋名称]。无关：fake。".into(),
        "Hint=Cheats: Remove talent/curse: begone [talent name].<n/>Force select class (starting screen only): whenigrowup [class number].".into(),
    ]);
    assert!(!result.partial);
    assert_eq!(result.commands.len(), 4);
    assert_eq!(get(&result, "thievescant").description, "显示指令列表");
    let roll = get(&result, "thistimeforsure");
    assert!(!roll.developer);
    assert_eq!(roll.description, "增加重骰和禁用次数各 3 次");
    assert_eq!(get(&result, "begone").description, "移除天赋");
    assert_eq!(get(&result, "begone").usage, "天赋名称");
    assert_eq!(get(&result, "whenigrowup").usage, "职业编号");
    assert_eq!(
        get(&result, "whenigrowup").description,
        "在初始界面选择职业"
    );
}

#[test]
fn explicit_diagnostics_are_distinct_from_player_commands_in_debug_handlers() {
    let mut script = String::new();
    for (i, name) in [
        "-debug",
        "!test",
        "/DEBUG",
        "debugunlock",
        "test",
        "3test",
        "Reset Bank",
        "正常",
    ]
    .iter()
    .enumerate()
    {
        let action = if *name == "Reset Bank" {
            "Confirm();"
        } else {
            MINERALS
        };
        script.push_str(&trigger(&format!("gt_Debug{i}"), name, action));
    }
    script.push_str(&trigger(
        "gate",
        "-power",
        "if (!GameCheatsEnabled(c_gameCheatCategoryDevelopment)) { return false; } Grant();",
    ));
    script.push_str(&trigger(
        "wipe",
        "-restart",
        "BankSectionRemove(bank, section); BankSave(bank);",
    ));
    let result = parse(&script, &[]);
    assert!(!result.partial);
    for name in [
        "-debug",
        "!test",
        "/DEBUG",
        "debugunlock",
        "-power",
        "-restart",
        "Reset Bank",
    ] {
        assert!(get(&result, name).developer, "{name}");
    }
    for name in ["test", "3test", "正常"] {
        assert!(!get(&result, name).developer);
    }
    assert!(get(&result, "Reset Bank").description.contains("谨慎"));
    assert!(get(&result, "-restart").description.contains("存档"));
}

#[test]
fn ignores_comments_ordinary_chat_and_stock_story_debuggers() {
    let mut script = trigger("welcome", "hello", "Hello();")
        + &trigger("chat", "good game", "Hello();")
        + r#"
        // TriggerAddEventChatMessage(welcome, 1, "-fake", true);
        /* TriggerAddEventChatMessage(welcome, 1, "-fake2", true); */
        text = "TriggerAddEventChatMessage(welcome, 1, \"-fake3\", true);";
        "#;
    for name in [
        "gt_EnableDebug",
        "gt_DisableDebug",
        "gt_DebugROOM",
        "gt_Debug_Briefing",
        "gt_DebugCAMERA",
    ] {
        script.push_str(&trigger(name, "-debug", "Test();"));
    }
    let result = parse(&script, &[]);
    assert_eq!(result, GameCommands::default());
}

#[test]
fn unresolved_or_excess_events_report_partial_without_evaluating_them() {
    for script in [
        "TriggerAddEventChatMessage(foo, 1, compute(), false);",
        "TriggerAddEventChatMessage(foo, 1, \"-bad\", true);",
        "TriggerAddEventChatMessage(foo, 1, \"-bad\", true); /*",
        "TriggerAddEventChatMessage(foo, 1, \"-bad",
    ] {
        let result = parse(script, &[]);
        assert!(result.partial && result.commands.is_empty());
    }
    let many = trigger("cmd", "-base", MINERALS)
        + &(0..MAX_COMMANDS)
            .map(|i| format!("TriggerAddEventChatMessage(cmd, 1, \"-alias{i}\", true);"))
            .collect::<String>();
    let result = parse(&many, &[]);
    assert!(result.partial);
    assert_eq!(result.commands.len(), 1);
    assert_eq!(result.commands[0].aliases.len(), 16);
}

const ID: &str = "样本";
const MOD: &str = "Mods/Core.SC2Mod";
const SCRIPT: &str = "Base.SC2Data/LibA.galaxy";

fn payload(source: &str) -> Payload {
    Payload {
        source: source.into(),
        target: PayloadTarget::GamePath {
            path: source.into(),
        },
        expanded: true,
        is_mod: source.ends_with(".SC2Mod"),
    }
}

fn put(path: &Path, text: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn fixture() -> (tempfile::TempDir, Library) {
    let temp = tempfile::tempdir().unwrap();
    let lib = Library::new(temp.path().join("data"));
    let mut index = LibraryIndex::default();
    let slot = index.slots.entry("wol".into()).or_default();
    for (id, cmd) in [(ID, "-base"), ("另一个版本", "-other")] {
        slot.variants.push(Variant {
            id: id.into(),
            payloads: vec![payload(MOD)],
            ..Default::default()
        });
        let root = lib.slot_dir("wol").join(id).join(MOD);
        put(&root.join(SCRIPT), trigger("give", cmd, MINERALS));
    }
    lib.save_index(&index).unwrap();
    (temp, lib)
}

fn read(lib: &Library) -> GameCommands {
    lib.variant_game_commands("wol", ID, false).unwrap()
}

#[test]
fn scoped_localized_maps_and_versions_only_read_whitelisted_files() {
    let (_temp, lib) = fixture();
    let mut index = lib.panel_index().unwrap();
    let map = "Maps/Level.SC2Map";
    index.slots.get_mut("wol").unwrap().variants[0]
        .payloads
        .push(payload(map));
    lib.save_index(&index).unwrap();
    let root = lib.slot_dir("wol").join(ID).join(map);
    put(
        &root.join("MapScript.galaxy"),
        trigger("command", "-map", "DoIt();"),
    );
    for other in [
        "LibWoLC.galaxy",
        "LibWCMI.galaxy",
        "LibNtve.galaxy",
        "LibABC_h.galaxy",
        "Other.galaxy",
        "docs/LibA.galaxy",
        "GameStrings.txt",
    ] {
        put(&root.join(other), trigger("other", "-fake", MINERALS));
    }
    let (gbk, _, _) = encoding_rs::GBK.encode("DocInfo/Name=<c val=\"FF0000\">中文关卡</c>");
    put(
        &root.join("zhCN.SC2Data/LocalizedData/GameStrings.txt"),
        &gbk,
    );
    put(
        &root.join("enUS.SC2Data/LocalizedData/GameStrings.txt"),
        "DocInfo/Name=English",
    );
    let before = fs::read(lib.index_path()).unwrap();
    assert!(!lib.root().join("cache").exists());
    let result = read(&lib);
    assert!(!result.partial);
    assert_eq!(result.commands.len(), 2);
    assert_eq!(get(&result, "-base").scope, "");
    assert_eq!(get(&result, "-map").scope, "中文关卡");
    let other = lib
        .variant_game_commands("wol", "另一个版本", false)
        .unwrap();
    assert_eq!(other.commands.len(), 1);
    assert_eq!(other.commands[0].command, "-other");
    assert_eq!(before, fs::read(lib.index_path()).unwrap());
}

#[test]
fn overlay_replaces_only_the_selected_script_and_keeps_other_commands() {
    let (_temp, lib) = fixture();
    put(
        &lib.slot_dir("wol")
            .join(ID)
            .join(MOD)
            .join("Base.SC2Data/LibB.galaxy"),
        trigger("keep", "-keep", "DoIt();"),
    );
    let folder = _temp.path().join("局部补丁");
    put(
        &folder.join(MOD).join(SCRIPT),
        trigger("changed", "-patched", MINERALS),
    );
    let patch =
        crate::library::patch::import_patch_for(&lib, &folder, None, "wol", ID, None).unwrap();
    assert!(patch.file_overlay);
    let result = read(&lib);
    assert!(!result.partial);
    assert_eq!(result.commands.len(), 2, "{result:?}");
    get(&result, "-patched");
    get(&result, "-keep");
    crate::library::patch::unbind(&lib, "wol", ID, &patch.id).unwrap();
    get(&read(&lib), "-base");
}

#[test]
fn cache_respects_mounts_patch_precedence_and_source_changes() {
    let (_temp, lib) = fixture();
    let mut index = lib.panel_index().unwrap();
    assert_eq!(read(&lib).commands[0].command, "-base");
    index.slots.get_mut("wol").unwrap().variants[0].mounted_mods = Some(Vec::new());
    lib.save_index(&index).unwrap();
    assert_eq!(read(&lib), GameCommands::default());

    let key = binding_key("wol", ID);
    for (i, id) in ["first", "second"].into_iter().enumerate() {
        index.patches.insert(
            id.into(),
            Patch {
                id: id.into(),
                payloads: vec![payload(MOD)],
                ..Default::default()
            },
        );
        index
            .bindings
            .entry(key.clone())
            .or_default()
            .push(Binding {
                patch_id: id.into(),
                priority: i as i64,
                enabled: true,
            });
        put(
            &lib.patch_dir(id).join(MOD).join(SCRIPT),
            trigger("give", &format!("-{id}"), MINERALS),
        );
    }
    lib.save_index(&index).unwrap();
    assert_eq!(read(&lib).commands[0].command, "-second");
    index.bindings.get_mut(&key).unwrap()[0].priority = 9;
    lib.save_index(&index).unwrap();
    assert_eq!(read(&lib).commands[0].command, "-first");
    index.bindings.get_mut(&key).unwrap()[0].enabled = false;
    lib.save_index(&index).unwrap();
    assert_eq!(read(&lib).commands[0].command, "-second");
    put(
        &lib.patch_dir("second").join(MOD).join(SCRIPT),
        trigger("give", "-updated", MINERALS),
    );
    assert_eq!(read(&lib).commands[0].command, "-updated");
    index.patches.get_mut("second").unwrap().id = "first".into();
    lib.save_index(&index).unwrap();
    let missing = read(&lib);
    assert!(missing.partial && missing.commands.is_empty());
}

#[test]
fn persistent_cache_is_optional_and_refresh_bypasses_it() {
    let (_temp, lib) = fixture();
    let first = read(&lib);
    let dir = lib.root().join("cache/game-commands-v1");
    let path = fs::read_dir(dir).unwrap().next().unwrap().unwrap().path();
    let bytes = fs::read(&path).unwrap();
    let (key, mut data): (String, GameCommands) = serde_json::from_slice(&bytes).unwrap();
    data.commands[0].description.clear();
    put(&path, serde_json::to_vec(&(key, &data)).unwrap());
    assert_eq!(read(&Library::new(lib.root())), data);
    assert_eq!(lib.variant_game_commands("wol", ID, true).unwrap(), first);
    assert_eq!(read(&lib), first);
    put(&path, b"{");
    assert_eq!(read(&lib), first);
    assert!(
        !String::from_utf8(bytes)
            .unwrap()
            .contains("PlayerModifyPropertyInt")
    );
}

#[test]
fn invalid_paths_oversized_members_and_bad_mpq_never_discard_safe_results() {
    let (_temp, lib) = fixture();
    assert!(lib.variant_game_commands("wol", "../", false).is_err());
    assert!(lib.variant_game_commands("..", ID, false).is_err());
    assert!(lib.variant_game_commands("wol", "未登记", false).is_err());
    let mut index = lib.panel_index().unwrap();
    let v = &mut index.slots.get_mut("wol").unwrap().variants[0];
    v.payloads.push(payload("../另一个版本/Mods/Core.SC2Mod"));
    v.payloads.push(payload(".miyin-data/私有.SC2Mod"));
    v.payloads.push(Payload {
        expanded: false,
        ..payload("Broken.SC2Map")
    });
    lib.save_index(&index).unwrap();
    let root = lib.slot_dir("wol").join(ID);
    put(&root.join("Broken.SC2Map"), b"MPQ\x1a");
    put(
        &root.join(".miyin-data/私有.SC2Mod").join(SCRIPT),
        trigger("give", "-no", MINERALS),
    );
    let bad = root.join(MOD).join("LibBig.galaxy");
    put(&bad, trigger("give", "-large", MINERALS));
    fs::OpenOptions::new()
        .write(true)
        .open(bad)
        .unwrap()
        .set_len(crate::campaign_hotkeys::mpq::MAX_MEMBER as u64 + 1)
        .unwrap();
    let result = read(&lib);
    assert!(result.partial);
    assert_eq!(result.commands.len(), 1);
    assert_eq!(result.commands[0].command, "-base");
}

#[test]
#[cfg(any(unix, windows))]
fn rejects_source_and_cache_links() {
    #[cfg(unix)]
    use std::os::unix::fs::symlink as link_dir;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_dir as link_dir;

    let (temp, lib) = fixture();
    let outside = temp.path().join("outside");
    put(
        &outside.join("LibA.galaxy"),
        trigger("give", "-outside", MINERALS),
    );
    let root = lib.slot_dir("wol").join(ID).join(MOD);
    if let Err(error) = link_dir(&outside, root.join("TriggerLibs")) {
        // 非开发者模式的 Windows 可能不能创建符号链接。
        assert!(cfg!(windows) && error.raw_os_error() == Some(1314));
        return;
    }
    link_dir(&outside, lib.root().join("cache")).unwrap();
    let result = read(&lib);
    assert!(result.partial);
    assert_eq!(result.commands.len(), 1);
    assert_eq!(result.commands[0].command, "-base");
    assert!(!outside.join("game-commands-v1").exists());
}
