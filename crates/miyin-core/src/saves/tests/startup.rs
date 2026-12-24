//! 首次启动、升级和恢复。所有路径指向临时夹具。
use super::fixture::write;
use crate::saves::*;
use std::fs;

#[test]
fn first_run_copies_all_progress_once_then_switches_only_on_request() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let snapshots = data.join("save-original");
    let paths = ["Accounts/A/CN", "Accounts/A/EU", "Accounts/B/CN"];
    for rel in paths {
        for sub in ["Saves/Campaign", "Saves/Unsaved/Campaign"] {
            write(
                &docs.join(rel).join(sub),
                "same.SC2Save",
                &format!("{rel}/{sub}"),
            );
        }
        write(&docs.join(rel).join("Banks/map"), "same.SC2Bank", rel);
    }
    assert!(!initialize_isolation(&data, Some(&docs)).unwrap().enabled);
    assert!(!data.join("save-original").exists());
    let first = set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    assert!(first.enabled && first.manage_saves && first.assignments.is_empty());
    let group = first.active.unwrap();
    assert_eq!(group_files(&data, &group).unwrap().len(), 3);
    assert_eq!(scan(&docs).saves.len(), 6);
    assert_eq!(scan(&snapshots).saves.len(), 6);
    assert_eq!(scan(&snapshots).banks.len(), 3);
    assert_eq!(
        initialize_isolation(&data, Some(&docs))
            .unwrap()
            .active
            .as_ref(),
        Some(&group)
    );
    assert_eq!(backups(&data).unwrap().len(), 1);

    let play = |key| {
        ensure_for_slot_paths(&data, &SavesRoots::discover(&docs), key, key)
            .unwrap()
            .unwrap()
    };
    let live = docs.join("Accounts/A/CN/Saves/Campaign");
    let bank = docs.join("Accounts/A/CN/Banks/map");
    for key in ["wol/mod", "custom/a", "custom/b"] {
        play(key);
        assert!(scan(&docs).saves.is_empty() && scan(&docs).banks.is_empty());
        write(&live, "same.SC2Save", key);
        write(&bank, "same.SC2Bank", key);
    }
    for key in ["custom/a", "wol/mod", "custom/b"] {
        play(key);
        assert_eq!(fs::read_to_string(live.join("same.SC2Save")).unwrap(), key);
        assert_eq!(fs::read_to_string(bank.join("same.SC2Bank")).unwrap(), key);
    }
    assert_eq!(play("wol"), group);
    for rel in paths {
        for sub in ["Saves/Campaign", "Saves/Unsaved/Campaign"] {
            let file = docs.join(rel).join(sub).join("same.SC2Save");
            assert_eq!(fs::read_to_string(file).unwrap(), format!("{rel}/{sub}"));
        }
        assert_eq!(
            fs::read_to_string(docs.join(rel).join("Banks/map/same.SC2Bank")).unwrap(),
            rel
        );
    }
    write(&live, "same.SC2Save", "新原版");
    play("custom/a");
    let off = set_isolation_paths(&data, &SavesRoots::discover(&docs), false).unwrap();
    let restart = initialize_isolation(&data, None).unwrap();
    assert!(!restart.enabled && !restart.manage_saves && restart.active.is_none());
    assert_eq!(off.assignments, restart.assignments);
    assert_eq!(
        ensure_for_slot_paths(&data, &SavesRoots::discover(&docs), "wol", "原版").unwrap(),
        None
    );
    assert_eq!(
        fs::read_to_string(live.join("same.SC2Save")).unwrap(),
        "custom/a"
    );
    assert_eq!(
        fs::read_to_string(snapshots.join("Accounts/A/CN/Saves/Campaign/same.SC2Save")).unwrap(),
        "Accounts/A/CN/Saves/Campaign"
    );
}

#[test]
fn empty_startup_and_late_saves_do_not_replace_vanilla_with_an_empty_group() {
    for key in ["wol", "custom/mod"] {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let docs = tmp.path().join("docs");
        assert!(!initialize_isolation(&data, Some(&docs)).unwrap().enabled);
        assert!(!data.join("save-original").exists());
        let first = set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
        assert!(first.enabled && first.manage_saves && first.active.is_none());
        assert!(backups(&data).unwrap().is_empty() && !docs.exists());
        let live = docs.join("Accounts/1/CN/Saves");
        write(&live, "a.SC2Save", "原版");
        let play = |key| {
            ensure_for_slot_paths(&data, &SavesRoots::discover(&docs), key, key)
                .unwrap()
                .unwrap()
        };
        play(key);
        if key == "custom/mod" {
            assert!(!live.join("a.SC2Save").exists());
            play("wol");
        }
        assert_eq!(fs::read_to_string(live.join("a.SC2Save")).unwrap(), "原版");
    }
}

#[test]
fn missing_documents_or_failed_first_commit_can_retry_without_orphan_groups() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    assert!(initialize_isolation(&data, None).is_err());
    assert!(isolation(&data).unwrap().enabled);
    write(&docs.join("Banks"), "a.SC2Bank", "银行");
    write(&docs.join("Saves"), "a.SC2Save", "存档");
    let blocked = data.join("saves/state.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(initialize_isolation(&data, Some(&docs)).is_err());
    assert!(isolation(&data).unwrap().active.is_none());
    assert!(!data.join("save-original").exists());
    assert_eq!(
        fs::read_to_string(docs.join("Banks/a.SC2Bank")).unwrap(),
        "银行"
    );
    assert_eq!(
        fs::read_to_string(docs.join("Saves/a.SC2Save")).unwrap(),
        "存档"
    );
    fs::remove_dir(blocked).unwrap();
    assert!(backups(&data).unwrap().is_empty());
    assert!(
        initialize_isolation(&data, Some(&docs))
            .unwrap()
            .active
            .is_some()
    );
    assert_eq!(backups(&data).unwrap().len(), 1);
    assert_eq!(
        fs::read_to_string(data.join("save-original/Banks/a.SC2Bank")).unwrap(),
        "银行"
    );
}

#[test]
fn upgrade_does_not_override_disabled_legacy_corrupt_or_missing_records() {
    for (text, enabled) in [
        (
            r#"{"enabled":false,"active":null,"assignments":{"old":"wol"}}"#,
            false,
        ),
        (
            r#"{"enabled":true,"active":"old","assignments":{"old":"wol"}}"#,
            true,
        ),
        ("{broken", false),
        ("", false),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let docs = tmp.path().join("docs");
        write(&docs.join("Saves"), "save.SC2Save", "现场");
        write(&data.join("saves/old"), "a.SC2Bank", "旧组");
        if text.is_empty() {
            assert!(initialize_isolation(&data, Some(&docs)).is_err());
            assert!(!data.join("saves/state.json").exists());
        } else {
            write(&data.join("saves"), "state.json", text);
            let state = initialize_isolation(&data, Some(&docs)).unwrap();
            assert_eq!(state.enabled, enabled);
            assert!(!state.manage_saves);
            assert_eq!(state.warning.is_some(), text == "{broken");
            assert_eq!(
                fs::read_to_string(data.join("saves/state.json")).unwrap(),
                text
            );
        }
        assert!(!data.join("save-original").exists());
        assert_eq!(
            fs::read_to_string(docs.join("Saves/save.SC2Save")).unwrap(),
            "现场"
        );
    }
}

#[test]
fn nested_data_root_and_untracked_old_installation_are_not_auto_adopted() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let nested = docs.join("Accounts/1/CN/Banks/data");
    write(&docs.join("Accounts/1/CN/Banks"), "old.SC2Bank", "旧进度");
    assert!(initialize_isolation(&nested, Some(&docs)).is_err());
    assert!(!nested.exists());
    let data = tmp.path().join("data");
    write(&data, "installed.json", "{}");
    assert!(!initialize_isolation(&data, Some(&docs)).unwrap().enabled);
    assert!(!data.join("saves/state.json").exists());
    assert!(!data.join("save-original").exists());
}

#[test]
fn invalid_accounts_never_falls_back_to_legacy_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    write(&docs.join("Banks"), "old.SC2Bank", "旧进度");
    write(&docs, "Accounts", "占位");
    assert!(initialize_isolation(&data, Some(&docs)).is_err());
    assert!(ensure_for_slot(&data, &docs.join("Banks"), "wol/mod", "改版").is_err());
    assert!(!data.join("save-original").exists());
    assert_eq!(
        fs::read_to_string(docs.join("Banks/old.SC2Bank")).unwrap(),
        "旧进度"
    );
}

#[cfg(windows)]
#[test]
fn locked_first_save_is_retried_before_the_first_switch() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    write(&docs.join("Saves"), "a.SC2Save", "原版");
    let path = docs.join("Saves/a.SC2Save");
    let lock = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert!(initialize_isolation(&data, Some(&docs)).is_err());
    assert!(ensure_for_slot_paths(&data, &SavesRoots::discover(&docs), "wol/mod", "改版").is_err());
    assert!(isolation(&data).unwrap().active.is_none());
    assert!(backups(&data).unwrap().is_empty() && !data.join("save-original").exists());
    drop(lock);
    assert_eq!(fs::read_to_string(&path).unwrap(), "原版");
    ensure_for_slot_paths(&data, &SavesRoots::discover(&docs), "wol/mod", "改版").unwrap();
    assert!(!path.exists());
    assert_eq!(
        fs::read_to_string(data.join("save-original/Saves/a.SC2Save")).unwrap(),
        "原版"
    );
}
