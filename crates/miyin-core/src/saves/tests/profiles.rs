use std::{
    fs,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

use super::fixture::write;
use crate::saves::*;

fn play(data: &Path, docs: &Path, key: &str) -> String {
    ensure_for_slot_paths(data, &SavesRoots::discover(docs), key, key)
        .unwrap()
        .unwrap()
}

fn save(dir: &Path, i: u64) {
    let name = format!("{i}.sC2Save");
    write(dir, &name, "存档");
    fs::File::options()
        .write(true)
        .open(dir.join(name))
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1_700_000_000 + i))
        .unwrap();
}

#[test]
fn changes_during_save_staging_abort_before_replacing_either_group() {
    for edit in ["live", "new", "incoming"] {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let docs = tmp.path().join("docs");
        let rel = "Accounts/1/CN/Saves/one.SC2Save";
        let live = docs.join(rel);
        let incoming = data.join("save-games/B").join(rel);
        let outgoing = data.join("save-games/A").join(rel);
        write(live.parent().unwrap(), "one.SC2Save", "A");
        write(incoming.parent().unwrap(), "one.SC2Save", "B");
        let state = Isolation {
            active: Some("A".into()),
            enabled: true,
            manage_saves: true,
            ..Default::default()
        };
        let roots = SavesRoots::discover(&docs);
        let mut tx = transaction::Transaction::default();
        games::exchange(
            &mut tx,
            &data,
            &roots,
            &roots.layout().unwrap().regions,
            &state,
            Some("B"),
        )
        .unwrap();
        let edited = match edit {
            "live" => live.clone(),
            "new" => live.with_file_name("new.SC2Save"),
            _ => incoming.clone(),
        };
        fs::write(&edited, "改写").unwrap();
        assert!(tx.commit(|| Ok(())).is_err(), "{edit}");
        assert_eq!(fs::read_to_string(&edited).unwrap(), "改写");
        assert!(!outgoing.exists());
        assert!(live.is_file() && incoming.is_file());
    }
}

#[test]
fn restores_only_changed_banks_and_rolls_back_across_accounts() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let first = docs.join("Accounts/1/CN/Banks");
    let second = docs.join("Accounts/2/EU/Banks");
    for dir in [&first, &second] {
        fs::create_dir_all(dir).unwrap();
    }
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let a = play(&data, &docs, "wol/a");
    for dir in [&first, &second] {
        write(dir, "common.SC2Bank", "same");
    }
    write(&second, "stage.SC2Bank", "A");
    play(&data, &docs, "wol/b");
    for dir in [&first, &second] {
        write(dir, "common.SC2Bank", "same");
    }
    write(&second, "stage.SC2Bank", "B");
    play(&data, &docs, "wol/a");
    let links = [tmp.path().join("first"), tmp.path().join("second")];
    for (dir, link) in [&first, &second].into_iter().zip(&links) {
        fs::hard_link(dir.join("common.SC2Bank"), link).unwrap();
    }
    let blocked = root(&data).join("state.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(ensure_for_slot_paths(&data, &roots, "wol/b", "B").is_err());
    assert_eq!(fs::read(second.join("stage.SC2Bank")).unwrap(), b"A");
    assert_eq!(isolation(&data).unwrap().active, Some(a));
    fs::remove_dir(blocked).unwrap();
    play(&data, &docs, "wol/b");
    assert_eq!(fs::read(second.join("stage.SC2Bank")).unwrap(), b"B");
    for (dir, link) in [&first, &second].into_iter().zip(&links) {
        fs::write(link, "witness").unwrap();
        assert_eq!(fs::read(dir.join("common.SC2Bank")).unwrap(), b"witness");
    }
}

#[test]
fn unchanged_banks_keep_the_archive_but_equal_length_edits_are_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let banks = docs.join("Accounts/A/CN/Banks");
    fs::create_dir_all(&banks).unwrap();
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let a = play(&data, &docs, "wol/a");
    write(&banks, "a.SC2Bank", "aaa");
    write(&banks, "other.SC2Bank", "keep");
    play(&data, &docs, "wol/b");
    let archived = root(&data).join(a).join("Accounts/A/CN/Banks/a.SC2Bank");
    let witness = tmp.path().join("witness");
    fs::hard_link(&archived, &witness).unwrap();
    let other = archived.with_file_name("other.SC2Bank");
    let unchanged = tmp.path().join("unchanged");
    fs::hard_link(&other, &unchanged).unwrap();
    play(&data, &docs, "wol/a");
    play(&data, &docs, "wol/b");
    // 旧文件的硬链接能区分未改动和整组重写。
    fs::write(&witness, "bbb").unwrap();
    assert_eq!(fs::read(&archived).unwrap(), b"bbb");
    play(&data, &docs, "wol/a");
    let live = banks.join("a.SC2Bank");
    let modified = live.metadata().unwrap().modified().unwrap();
    fs::write(&live, "ccc").unwrap();
    fs::File::options()
        .write(true)
        .open(&live)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let blocked = root(&data).join("state.json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(ensure_for_slot_paths(&data, &roots, "wol/b", "B").is_err());
    assert_eq!(fs::read(&live).unwrap(), b"ccc");
    assert_eq!(fs::read(&archived).unwrap(), b"bbb");
    fs::remove_dir(blocked).unwrap();
    play(&data, &docs, "wol/b");
    assert_eq!(fs::read(archived).unwrap(), b"ccc");
    assert_eq!(fs::read(witness).unwrap(), b"bbb");
    fs::write(unchanged, "original file").unwrap();
    assert_eq!(fs::read(other).unwrap(), b"original file");
}

#[test]
fn switching_refreshes_accounts_and_restores_banks_to_an_empty_region() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let banks = docs.join("Accounts/new/CN/Banks");
    fs::create_dir_all(docs.join("Accounts")).unwrap();
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let select = |key| ensure_for_slot_paths(&data, &roots, key, key).unwrap();
    select("custom/a");
    let stale = roots.layout().unwrap();
    write(&banks, "x.SC2Bank", "A");
    assert!(roots.verify_layout(&stale).is_err());
    select("custom/b");
    fs::remove_dir(&banks).unwrap();
    select("custom/a");
    assert_eq!(fs::read(banks.join("x.SC2Bank")).unwrap(), b"A");
}

#[test]
fn switching_keeps_every_save_across_accounts_and_all_banks() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    let a = docs.join("Accounts/1/CN/Saves/Campaign");
    let b = docs.join("Accounts/2/EU/Saves");
    let banks = docs.join("Accounts/2/EU/Banks");
    for i in 0..12 {
        save(&a, i);
    }
    write(&banks, "original.SC2Bank", "原版");
    write(&a, "note.txt", "不动");
    set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    let first = play(&data, &docs, "wol/a");
    assert!(!a.join("0.sC2Save").exists());
    for i in 0..12 {
        save(if i % 2 == 0 { &a } else { &b }, i);
        write(&banks, &format!("{i}.SC2Bank"), "A");
    }
    // 文件名顺序与时间不同，重复启动不清理。
    play(&data, &docs, "wol/a");
    assert_eq!(scan(&docs).saves.len(), 12);
    play(&data, &docs, "custom/b");
    assert!(scan(&docs).saves.is_empty());
    assert!(scan(&docs).banks.is_empty());
    assert!(a.join("note.txt").is_file());
    let stored = data.join("save-games").join(&first);
    // 切走时所有账号的全部存档都随组保存，不只留一份。
    assert_eq!(scan(&stored).saves.len(), 12);
    assert!(stored.join("Accounts/2/EU/Saves/11.sC2Save").is_file());
    assert!(
        stored
            .join("Accounts/1/CN/Saves/Campaign/10.sC2Save")
            .is_file()
    );

    write(&b, "11.sC2Save", "B");
    write(&banks, "2.SC2Bank", "B");
    assert_eq!(play(&data, &docs, "wol/a"), first);
    assert_eq!(scan(&docs).saves.len(), 12);
    assert_eq!(scan(&docs).banks.len(), 12);
    assert_eq!(fs::read_to_string(b.join("11.sC2Save")).unwrap(), "存档");
    assert_eq!(fs::read_to_string(banks.join("2.SC2Bank")).unwrap(), "A");
    save(&a, 13);
    play(&data, &docs, "custom/b");
    assert_eq!(scan(&docs).saves.len(), 1);
    assert_eq!(fs::read_to_string(b.join("11.sC2Save")).unwrap(), "B");
    assert_eq!(fs::read_to_string(banks.join("2.SC2Bank")).unwrap(), "B");
    play(&data, &docs, "wol/a");
    assert_eq!(scan(&docs).saves.len(), 13);
    assert!(a.join("13.sC2Save").is_file());
    play(&data, &docs, "wol");
    assert_eq!(scan(&docs).saves.len(), 12);
    assert!(banks.join("original.SC2Bank").is_file());
    // 旧存档没有被淘汰，仍在原版组里；新存的那份也留在改版组里。
    assert_eq!(scan(&data.join("save-games").join(&first)).saves.len(), 13);
    assert!(
        walkdir::WalkDir::new(&data)
            .into_iter()
            .any(|entry| entry.unwrap().file_name() == "1.sC2Save")
    );
}

#[test]
fn failed_state_commit_rolls_back_both_kinds_and_bindings() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    let saves = docs.join("Accounts/1/CN/Saves");
    let banks = docs.join("Accounts/2/EU/Banks");
    write(&saves, "same.SC2Save", "原版");
    write(&banks, "same.SC2Bank", "原版");
    set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    let first = play(&data, &docs, "wol/a");
    save(&saves, 1);
    write(&saves, "same.SC2Save", "A");
    write(&banks, "same.SC2Bank", "A");
    fs::create_dir(data.join("saves/state.json.tmp")).unwrap();
    assert!(ensure_for_slot_paths(&data, &SavesRoots::discover(&docs), "wol", "原版").is_err());
    assert_eq!(fs::read_to_string(saves.join("same.SC2Save")).unwrap(), "A");
    assert!(saves.join("1.sC2Save").is_file());
    assert_eq!(fs::read_to_string(banks.join("same.SC2Bank")).unwrap(), "A");
    assert_eq!(isolation(&data).unwrap().active, Some(first));
    assert_eq!(profile_for(&data, "wol").unwrap(), None);
    fs::remove_dir(data.join("saves/state.json.tmp")).unwrap();
    play(&data, &docs, "wol");
    assert_eq!(
        fs::read_to_string(saves.join("same.SC2Save")).unwrap(),
        "原版"
    );
    assert_eq!(
        fs::read_to_string(banks.join("same.SC2Bank")).unwrap(),
        "原版"
    );
}

#[test]
fn switching_profiles_preserves_all_saves_even_without_banks() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let saves = docs.join("Accounts/1/CN/Saves");
    save(&saves, 1);
    save(&saves, 2);
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let group = play(&data, &docs, "custom/b");
    assert!(scan(&docs).saves.is_empty());
    save(&saves, 3);
    save(&saves, 4);
    leave_custom(&data, &roots).unwrap();
    assert_eq!(scan(&docs).saves.len(), 2);
    // 切走时 3、4 都归档在自定义组里，不会只剩一份。
    let stored = data
        .join("save-games")
        .join(&group)
        .join("Accounts/1/CN/Saves");
    assert!(stored.join("3.sC2Save").is_file());
    assert!(stored.join("4.sC2Save").is_file());
    save(&stored, 5);
    play(&data, &docs, "custom/b");
    assert_eq!(scan(&docs).saves.len(), 3);
    assert!(saves.join("3.sC2Save").is_file());
    assert!(saves.join("4.sC2Save").is_file());
    assert!(saves.join("5.sC2Save").is_file());
    assert!(!stored.join("3.sC2Save").exists());

    save(&saves, 6);
    set_isolation_paths(&data, &roots, false).unwrap();
    assert_eq!(scan(&docs).saves.len(), 4);
    save(&saves, 7);
    set_isolation_paths(&data, &roots, true).unwrap();
    assert_eq!(scan(&docs).saves.len(), 5);
    play(&data, &docs, "custom/b");
    assert_eq!(scan(&docs).saves.len(), 4);
    assert!(saves.join("6.sC2Save").is_file());
}

#[test]
fn empty_save_is_kept_like_any_other_save() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    let saves = docs.join("Saves");
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let first = play(&data, &docs, "wol/a");
    save(&saves, 1);
    write(&saves, "writing.SC2Save", "");
    ensure_for_slot_paths(&data, &roots, "wol/b", "B").unwrap();
    assert_ne!(isolation(&data).unwrap().active, Some(first.clone()));
    let stored = data.join("save-games").join(&first).join("Saves");
    assert!(stored.join("1.sC2Save").is_file());
    assert!(stored.join("writing.SC2Save").is_file());
    assert_eq!(fs::read(stored.join("writing.SC2Save")).unwrap(), b"");
}

#[test]
fn legacy_banks_only_isolation_leaves_all_games_untouched() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    write(&docs.join("Banks"), "old.SC2Bank", "进度");
    write(
        &data.join("saves"),
        "state.json",
        r#"{"enabled":true,"active":"legacy","assignments":{"legacy":"wol/a"}}"#,
    );
    for i in 0..3 {
        save(&docs.join("Saves"), i);
    }
    play(&data, &docs, "custom/b");
    assert!(!docs.join("Banks/old.SC2Bank").exists());
    assert_eq!(fs::read_dir(docs.join("Saves")).unwrap().count(), 3);
}

#[test]
fn update_by_registered_id_keeps_live_save_and_separate_mod_starts_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let library = super::fixture::library_with_custom(
        &data,
        &[
            ("v1", "旧版", Some("Author.A")),
            ("v2", "新版", Some("author.a")),
            ("b", "另一个", None),
        ],
    );
    let activate = |id: &str| play(&data, &docs, &isolation_key(&library, "custom", Some(id)));
    set_isolation_paths(&data, &SavesRoots::discover(&docs), true).unwrap();
    let first = activate("v1");
    let saves = docs.join("Saves");
    save(&saves, 1);
    save(&saves, 2);
    assert_eq!(activate("v2"), first);
    assert!(saves.join("2.sC2Save").is_file());
    assert!(saves.join("1.sC2Save").is_file());
    activate("b");
    assert!(!saves.join("1.sC2Save").exists());
    activate("v2");
    assert!(saves.join("1.sC2Save").is_file());
    assert!(saves.join("2.sC2Save").is_file());
}

#[cfg(windows)]
#[test]
fn locked_second_account_stops_restore_and_preserves_both_accounts() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let a = docs.join("Accounts/1/CN/Banks");
    let b = docs.join("Accounts/2/EU/Banks");
    for dir in [&a, &b] {
        write(dir, "progress.SC2Bank", "备份");
    }
    let roots = SavesRoots::discover(&docs);
    let group = backup_paths(&roots, &data, "测试").unwrap();
    for dir in [&a, &b] {
        write(dir, "progress.SC2Bank", "新进度");
    }
    let held = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(b.join("progress.SC2Bank"))
        .unwrap();
    assert!(restore_paths(&roots, &data, &group).is_err());
    drop(held);
    for dir in [&a, &b] {
        assert_eq!(
            fs::read_to_string(dir.join("progress.SC2Bank")).unwrap(),
            "新进度"
        );
    }
    assert_eq!(backups(&data).unwrap().len(), 1);
}

#[test]
fn invalid_target_cannot_replace_existing_group_or_escape() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let docs = tmp.path().join("docs");
    let banks = docs.join("Accounts/1/CN/Banks");
    write(&banks, "progress.SC2Bank", "原版");
    let roots = SavesRoots::discover(&docs);
    let original = set_isolation_paths(&data, &roots, true)
        .unwrap()
        .active
        .unwrap();
    write(&banks, "progress.SC2Bank", "新进度");
    write(&data.join("saves/bad"), "state.json", "伪造");
    assert!(switch_paths(&data, &roots, "bad").is_err());
    assert!(switch_paths(&data, &roots, "../outside").is_err());
    assert_eq!(
        fs::read_to_string(
            data.join("saves")
                .join(&original)
                .join("Accounts/1/CN/Banks/progress.SC2Bank")
        )
        .unwrap(),
        "原版"
    );
    assert_eq!(
        fs::read_to_string(banks.join("progress.SC2Bank")).unwrap(),
        "新进度"
    );
    assert_eq!(isolation(&data).unwrap().active, Some(original));
}

#[test]
fn missing_one_account_must_not_overwrite_the_previous_group() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    let accounts = docs.join("Accounts");
    for account in ["A", "B"] {
        write(
            &accounts.join(account).join("CN/Banks"),
            "a.SC2Bank",
            account,
        );
    }
    let group = set_isolation_paths(&data, &SavesRoots::discover(&docs), true)
        .unwrap()
        .active
        .unwrap();
    fs::rename(accounts.join("A"), tmp.path().join("offline")).unwrap();
    assert!(
        ensure_for_slot_paths(
            &data,
            &SavesRoots::discover(&docs),
            "custom/another",
            "另一个"
        )
        .is_err()
    );
    assert_eq!(group_files(&data, &group).unwrap().len(), 2);
    assert_eq!(isolation(&data).unwrap().active, Some(group));
    assert_eq!(backups(&data).unwrap().len(), 1);
}

#[test]
fn single_save_group_grows_without_merging_equal_timestamps_or_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let group = play(&data, &docs, "wol/a");
    let paths = [
        "Accounts/1/CN/Saves/Campaign",
        "Accounts/1/CN/Saves/Unsaved/Campaign",
        "Accounts/1/CN/Saves/Checkpoints",
        "Accounts/1/EU/Saves/Campaign",
        "Accounts/2/CN/Saves/Campaign",
    ];
    let name = "same.SC2Save";
    write(&docs.join(paths[0]), name, "旧档");
    play(&data, &docs, "wol/b");
    assert_eq!(scan(&data.join("save-games").join(group)).saves.len(), 1);
    write(&docs.join(paths[0]), name, "B");
    play(&data, &docs, "wol/a");
    let manual = docs.join(paths[0]).join(name);
    assert_eq!(fs::read_to_string(&manual).unwrap(), "旧档");
    let modified = fs::metadata(&manual).unwrap().modified().unwrap();
    for path in &paths[1..] {
        write(&docs.join(path), name, path);
        fs::File::options()
            .write(true)
            .open(docs.join(path).join(name))
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }
    for expected in ["旧档", "覆盖"] {
        play(&data, &docs, "wol/b");
        assert_eq!(scan(&docs).saves.len(), 1);
        assert_eq!(fs::read(&manual).unwrap(), b"B");
        play(&data, &docs, "wol/a");
        assert_eq!(scan(&docs).saves.len(), paths.len());
        assert_eq!(fs::read_to_string(&manual).unwrap(), expected);
        for path in &paths[1..] {
            let file = docs.join(path).join(name);
            assert_eq!(fs::read_to_string(&file).unwrap(), *path);
            assert_eq!(fs::metadata(file).unwrap().modified().unwrap(), modified);
        }
        fs::write(&manual, "覆盖").unwrap();
    }
}

#[cfg(windows)]
#[test]
fn locked_older_save_stops_switch_without_losing_either_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    let data = tmp.path().join("data");
    let roots = SavesRoots::discover(&docs);
    set_isolation_paths(&data, &roots, true).unwrap();
    let first = play(&data, &docs, "wol/a");
    let saves = docs.join("Saves");
    save(&saves, 1);
    save(&saves, 2);
    let held = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(saves.join("1.sC2Save"))
        .unwrap();
    assert!(ensure_for_slot_paths(&data, &roots, "wol/b", "B").is_err());
    drop(held);
    assert_eq!(isolation(&data).unwrap().active, Some(first));
    for i in 1..=2 {
        assert_eq!(
            fs::read_to_string(saves.join(format!("{i}.sC2Save"))).unwrap(),
            "存档"
        );
    }
}
