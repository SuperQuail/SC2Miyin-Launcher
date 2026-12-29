//! 临时账号与热键档。切换测试使用和战役启用相同的持久化入口。
use super::*;
use std::path::PathBuf;

const BASE: &str = "\u{feff}[Settings]\r\nSuffix=_NRS\r\n[Hotkeys]\r\nTargetChoose=LeftMouseButton,E\r\nControlGroupRecall4=4,Alt+4\r\n[Commands]\r\n; 玩家习惯\r\n  Warp/Ship = Control+J,G \r\nEmpty=\r\nAttack=A\r\n[Other]\r\nWarp/Ship=Leave";

struct Fixture {
    _temp: tempfile::TempDir,
    data: PathBuf,
    docs: PathBuf,
    path: PathBuf,
}

fn select_fixture(
    data: &Path,
    docs: Option<&Path>,
    target: Option<&str>,
    leave: Option<&str>,
) -> Result<()> {
    selection::with_current(data, docs, |mut p| {
        p.check_client = || Ok(());
        p.switch_to(target, leave)
    })
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let docs = tmp.path().join("星际争霸 II");
        let path = docs.join("Accounts/123/Hotkeys/主力.SC2Hotkeys");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(docs.join("Variables.txt"), "hotkeyprofile=主力\n").unwrap();
        fs::write(&path, BASE).unwrap();
        Self {
            data: tmp.path().join("弥音"),
            docs,
            path,
            _temp: tmp,
        }
    }
    fn profile(&self) -> Profiles<'_> {
        Profiles {
            check_client: || Ok(()),
            data: &self.data,
            documents: &self.docs,
            path: &self.path,
        }
    }
    fn raw(&self) -> String {
        fs::read_to_string(&self.path).unwrap()
    }
    fn select(&self, k: Option<&str>) {
        select_fixture(&self.data, Some(&self.docs), k, None).unwrap()
    }
    fn view(&self, k: &str) -> (Target, View) {
        let (slot, id) = k.split_once('/').unwrap();
        let mut target = Target {
            slot: slot.into(),
            variant_id: id.into(),
            revision: None,
            local_ids: Default::default(),
        };
        let view = self.profile().read(Some(&target)).unwrap();
        target.revision = Some(view.revision.clone());
        (target, view)
    }
    fn save(&self, k: &str, enabled: bool, changes: &[Entry]) {
        let (t, v) = self.view(k);
        self.profile()
            .edit(&t, enabled, &v.entries, Some(changes))
            .unwrap();
    }
    fn undo(&self, k: &str) {
        let (t, v) = self.view(k);
        self.profile().edit(&t, false, &v.entries, None).unwrap();
    }
}

fn cmd(id: &str, value: &str) -> Entry {
    Entry {
        section: "commands".into(),
        id: id.into(),
        value: value.into(),
    }
}

#[test]
fn same_ids_across_slots_versions_and_vanilla_return_to_exact_baseline() {
    let f = Fixture::new();
    let a = "wol/甲";
    let b = "wol/乙";
    let c = "lotv/甲";
    f.select(Some(a));
    assert!(!f.data.exists());
    f.save(
        a,
        false,
        &[cmd("Warp/Ship", "Q"), cmd("Common", "E"), cmd("Empty", "W")],
    );
    f.save(b, false, &[cmd("Warp/Ship", "R"), cmd("Common", "T")]);
    f.save(c, false, &[cmd("Warp/Ship", "")]);
    assert_eq!(f.raw(), BASE);
    for _ in 0..2 {
        f.select(Some(a));
        assert!(f.raw().contains("Warp/Ship=Q\r\nEmpty=W"));
        let mut current = f.raw();
        f.select(Some(a));
        assert_eq!(current, f.raw());
        assert_eq!(f.view(b).1.bindings["Warp/Ship"].as_deref(), Some("R"));
        assert_eq!(f.raw(), current, "查看其他战役不能切换当前游戏档");
        f.select(Some(b));
        current = f.raw();
        assert!(current.contains("Warp/Ship=R\r\nEmpty=\r\nAttack=A"));
        assert!(current.contains("Common=T"));
        f.select(Some(c));
        assert!(f.raw().contains("Warp/Ship=\r\nEmpty=\r\nAttack=A"));
        assert!(!f.raw().contains("Common="));
        f.select(Some("custom/未配置"));
        assert_eq!(f.raw(), BASE);
        f.select(None);
        assert_eq!(f.raw(), BASE);
    }
}

#[test]
fn editing_another_enabled_slot_cannot_displace_live_keys_or_undo_global_changes() {
    let f = Fixture::new();
    f.save("wol/a", true, &[cmd("Warp/Ship", "D")]);
    f.save("hots/b", true, &[cmd("Warp/Ship", "J")]);
    assert!(f.raw().contains("Warp/Ship=D"));
    let (old, v) = f.view("wol/a");
    f.save("wol/a", true, &[cmd("Warp/Ship", "R")]);
    let before = f.raw();
    assert!(
        f.profile()
            .edit(&old, true, &v.entries, Some(&[cmd("Warp/Ship", "Q")]))
            .is_err()
    );
    assert_eq!(f.raw(), before);
    let change = Entry {
        section: "hotkeys".into(),
        id: "TargetChoose".into(),
        value: "LeftMouseButton,F".into(),
    };
    f.profile()
        .update_shared(
            &v.entries,
            &[change, cmd("Attack", "X"), cmd("Warp/Ship", "Alt+J")],
        )
        .unwrap();
    assert!(f.raw().contains("Warp/Ship=R"));
    f.undo("wol/a");
    assert!(f.raw().contains("Warp/Ship=D"));
    f.select(Some("hots/b"));
    assert!(f.raw().contains("Warp/Ship=J"));
    select_fixture(&f.data, Some(&f.docs), None, Some("wol/a")).unwrap();
    assert!(f.raw().contains("Warp/Ship=J"));
    f.undo("wol/a");
    assert!(f.raw().contains("Warp/Ship=J"));
    f.select(None);
    assert!(f.raw().contains("Warp/Ship=Alt+J"));
    assert!(f.raw().contains("Attack=X"));
    assert!(f.raw().contains("TargetChoose=LeftMouseButton,F"));
}

#[test]
fn client_changes_follow_their_owner_including_explicit_empty_and_removed_override() {
    let f = Fixture::new();
    f.save(
        "hots/a",
        true,
        &[cmd("Warp/Ship", "E"), cmd("Free", "Z"), cmd("Other", "D")],
    );
    let written = f
        .raw()
        .replace("Warp/Ship=E", "Warp/Ship=")
        .replace("Free=Z", "Free=Control+T,Q")
        .replace("Other=D\r\n", "")
        .replace("4,Alt+4", "4,Shift+F7");
    fs::write(&f.path, &written).unwrap();
    f.select(Some("hots/b"));
    assert_eq!(f.raw(), BASE.replace("4,Alt+4", "4,Shift+F7"));
    let (_, v) = f.view("hots/a");
    assert_eq!(v.bindings["Warp/Ship"], Some("".into()));
    assert_eq!(v.bindings["Other"], None);
    assert_eq!(v.bindings["Free"], Some("Control+T,Q".into()));
    f.select(Some("hots/a"));
    assert_eq!(f.raw(), written);
}

#[test]
fn ambiguous_profile_requires_explicit_choice_and_offline_cannot_modify_account() {
    let mut f = Fixture::new();
    f.save("wol/a", false, &[cmd("Warp/Ship", "X")]);
    let account = f.path.clone();
    f.path = f.docs.join("Hotkeys/主力.SC2Hotkeys");
    fs::create_dir_all(f.path.parent().unwrap()).unwrap();
    fs::write(&f.path, BASE).unwrap();
    assert!(select_fixture(&f.data, Some(&f.docs), Some("wol/a"), None).is_err());
    f.save("wol/a", false, &[cmd("Warp/Ship", "O")]);
    let chosen = list(&f.data, &f.docs)
        .unwrap()
        .into_iter()
        .filter(|p| p.preferred)
        .collect::<Vec<_>>();
    assert_eq!(chosen.len(), 1);
    assert_eq!(Path::new(&chosen[0].path), f.path);
    f.select(Some("wol/a"));
    assert!(f.raw().contains("Warp/Ship=O"));
    assert_eq!(fs::read_to_string(account).unwrap(), BASE);
    f.select(None);
    assert_eq!(f.raw(), BASE);
}

#[test]
fn a_corrupt_overlay_stale_request_duplicate_or_global_id_never_overwrites_file() {
    let f = Fixture::new();
    let (t, v) = f.view("wol/a");
    let mut global = cmd("ControlGroupRecall4", "X");
    global.section = "hotkeys".into();
    for bad in [
        global,
        cmd("Attack", "X"),
        cmd("Move", "Y"),
        cmd("X", "R\nAttack=Q"),
        cmd("a=b", "Y"),
    ] {
        assert!(
            f.profile()
                .edit(&t, true, &v.entries, Some(&[bad]))
                .is_err()
        );
        assert_eq!(f.raw(), BASE);
    }
    f.save("wol/a", false, &[cmd("Warp/Ship", "E")]);
    let duplicate = BASE.replace("Empty=", "Warp/Ship=K\r\nEmpty=");
    fs::write(&f.path, &duplicate).unwrap();
    assert!(select_fixture(&f.data, Some(&f.docs), Some("wol/a"), None).is_err());
    assert_eq!(f.raw(), duplicate);
    let file =
        storage::folder(&f.data).join(format!("{}.json", recovery::profile_id(&f.path).unwrap()));
    fs::write(file, "{bad").unwrap();
    assert!(select_fixture(&f.data, Some(&f.docs), Some("wol/a"), None).is_err());
    assert_eq!(f.raw(), duplicate);
}

#[test]
fn undo_reverses_insertions_without_clearing_an_existing_binding() {
    let keys = Values::from([
        ("Alias".into(), Some("Shift+J".into())),
        ("Fire/U".into(), Some(String::new())),
    ]);
    for raw in [
        "",
        "[Commands]",
        "[Commands]\r\n",
        "\u{feff}[Hotkeys]\nFoo=L",
        "; 注释\r\n[Settings]\r\n",
        "[Commands]\nAlias=M\n[Other]\r\nFire/U=Y",
        "[COMMANDS]\r\n#note\r\n Fire/U = D  ",
    ] {
        let (text, original) = lines::apply(raw, &keys).unwrap();
        let (clean, current) = lines::peel(&text, &original, &keys).unwrap();
        assert_eq!(current, keys);
        assert_eq!(raw, clean);
    }
}

#[test]
fn running_game_blocks_physical_switch_and_preserves_undo_but_allows_inactive_drafts() {
    let f = Fixture::new();
    let mut running = f.profile();
    running.check_client = || Err(Error::Parse("游戏运行中".into()));
    let (t, v) = f.view("wol/a");
    running
        .edit(&t, false, &v.entries, Some(&[cmd("Warp/Ship", "E")]))
        .unwrap();
    assert!(running.switch_to(Some("wol/a"), None).is_err());
    assert_eq!(f.raw(), BASE);
    f.select(Some("wol/a"));
    let (t, v) = f.view("wol/a");
    assert!(running.edit(&t, true, &v.entries, None).is_err());
    assert_eq!(f.view("wol/a").1.revision, v.revision);
    assert!(f.raw().contains("Warp/Ship=E"));
    f.undo("wol/a");
    assert_eq!(f.raw(), BASE);
}

#[test]
fn interrupted_commit_recognizes_both_sides_and_refuses_a_third_state() {
    let f = Fixture::new();
    f.save("wol/a", false, &[cmd("Warp/Ship", "G")]);
    let p = f.profile();
    let mut session = p.open(true).unwrap();
    let after = session.state.project(&session.base, Some("wol/a")).unwrap();
    let blocked = f.data.join("blocked");
    fs::write(&blocked, "occupied").unwrap();
    assert!(
        session
            .store
            .commit(
                &f.path,
                &blocked,
                &session.prior,
                &session.state,
                &session.raw,
                &after
            )
            .is_err()
    );
    assert_eq!(f.raw(), BASE);
    assert_eq!(session.store.load(BASE).unwrap(), session.prior);
    assert_eq!(session.store.load(&after).unwrap(), session.state);
    assert!(session.store.load("[Commands]\nNew=G").is_err());
    drop(session);
    f.select(Some("wol/a"));
    assert!(f.raw().contains("Warp/Ship=G"));
    f.select(None);
    assert_eq!(f.raw(), BASE);
}

/// 可选的本地样本矩阵。每份输入只有档案文本及各战役的改键建议，写入只在 TempDir。
#[test]
#[ignore = "需要本地战役命令和热键档副本生成的 MIYIN_HOTKEY_CASES"]
fn supplied_profiles_roundtrip_campaign_matrix() {
    #[derive(Deserialize)]
    struct Case {
        original: String,
        versions: BTreeMap<String, Vec<Entry>>,
        offline: bool,
    }
    let input = std::env::var_os("MIYIN_HOTKEY_CASES").expect("需提供副本矩阵");
    let cases: Vec<Case> = serde_json::from_slice(&fs::read(input).unwrap()).unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let mut f = Fixture::new();
        if case.offline {
            f.path = f.docs.join("Hotkeys/临时.SC2Hotkeys");
            fs::create_dir_all(f.path.parent().unwrap()).unwrap();
            fs::write(f.docs.join("Variables.txt"), "hotkeyprofile=临时").unwrap();
        }
        fs::write(&f.path, &case.original).unwrap();
        let shared = f.profile().read(None).unwrap().entries;
        let mut saves = 0;
        for (key, changes) in &case.versions {
            if !changes.is_empty() {
                f.save(key, false, changes);
                saves += changes.len();
            }
        }
        assert_eq!(f.raw(), case.original);
        let mut checks = 0;
        for (key, changes) in case.versions.iter().chain(case.versions.iter().rev()) {
            f.select(Some(key));
            let current = parse(f.raw().trim_start_matches('\u{feff}'));
            let (_, view) = f.view(key);
            assert_eq!(view.entries, shared, "{key}");
            assert_eq!(view.bindings.len(), changes.len(), "{key}");
            let mut expected = shared.clone();
            for change in changes {
                expected.retain(|c| c.section != change.section || c.id != change.id);
                expected.push(change.clone());
            }
            assert_eq!(expected.len(), current.len(), "{key}");
            assert!(expected.iter().all(|row| current.contains(row)), "{key}");
            checks += 1;
        }
        f.select(None);
        assert_eq!(f.raw(), case.original);
        println!(
            "versions={} changes={saves} switches={checks} preserved_empty={} exact_restore=true",
            case.versions.len(),
            shared
                .iter()
                .filter(|row| row.section == "commands" && row.value.is_empty())
                .count()
        );
    }
}

#[test]
fn game_edits_on_known_local_commands_are_captured_without_claiming_unrelated_keys() {
    let f = Fixture::new();
    let (mut t, v) = f.view("custom/一");
    t.local_ids = BTreeSet::from(["Extra/Ship".into(), "Empty".into(), "Warp/Ship".into()]);
    f.profile()
        .edit(&t, true, &v.entries, Some(&[cmd("Activate", "R")]))
        .unwrap();
    assert!(!f.raw().contains("Extra/Ship"));
    let client = f
        .raw()
        .replace("Empty=", "Empty=U\r\nExtra/Ship=Q,Control+R\r\nOther/New=X");
    fs::write(&f.path, client).unwrap();
    f.select(Some("custom/二"));
    assert_eq!(f.raw(), BASE.replace("Empty=", "Empty=\r\nOther/New=X"));
    let (_, view) = f.view("custom/一");
    assert_eq!(view.bindings.len(), 3);
    assert_eq!(view.bindings["Empty"].as_deref(), Some("U"));
    assert_eq!(view.bindings["Extra/Ship"].as_deref(), Some("Q,Control+R"));
    f.select(Some("custom/一"));
    assert!(f.raw().contains("Other/New=X"));
    assert!(f.raw().contains("Extra/Ship=Q,Control+R"));
}
