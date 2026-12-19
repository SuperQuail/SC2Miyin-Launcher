//! 快捷键页读写真实文件的边界。这里只创建临时的账号和离线目录。

use std::fs;
use std::path::{Path, PathBuf};

use miyin_core::hotkeys::{self, Entry};

fn profile(root: &Path, account: &str, keys: &str) -> PathBuf {
    let folder = root.join("Accounts").join(account).join("Hotkeys");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("相同文件名.SC2Hotkeys");
    fs::write(&path, format!("\u{feff}[Settings]\r\nAllowSetConflicts=1\r\n; 原样保留\r\n[Commands]\r\nFire/Test={keys}\r\n")).unwrap();
    path
}

fn change(value: &str) -> Entry {
    Entry {
        section: "commands".into(),
        id: "Fire/Test".into(),
        value: value.into(),
    }
}

fn load(path: &Path) -> Vec<Entry> {
    hotkeys::parse(&hotkeys::read(path).unwrap())
}

#[test]
fn restore_is_profile_specific_and_reversible_byte_for_byte() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let backups = root.join("backup");
    let a = profile(root, "11", "Q,E");
    let b = profile(root, "22", "T,Y");
    let original = fs::read(&a).unwrap();
    let snapshot = load(&a);
    let (next, _) = hotkeys::update(root, &a, &snapshot, &[change("T,Y")], &backups).unwrap();
    let saved = fs::read(&a).unwrap();
    assert_eq!(saved, fs::read(&b).unwrap());
    assert!(hotkeys::restore_last(root, &b, &next, &backups).is_err());
    assert!(hotkeys::restore_last(root, &a, &snapshot, &backups).is_err());
    let restored = hotkeys::restore_last(root, &a, &next, &backups).unwrap();
    assert_eq!(restored, snapshot);
    assert_eq!(fs::read(&a).unwrap(), original);
    assert_eq!(fs::read(&b).unwrap(), saved);
    hotkeys::restore_last(root, &a, &restored, &backups).unwrap();
    assert_eq!(fs::read(&a).unwrap(), saved);
}

#[test]
fn restore_rejects_altered_backup_and_edits_outside_the_entry_list() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let backups = root.join("backup");
    let a = profile(root, "11", "Q,E");
    let (next, backup) = hotkeys::update(root, &a, &load(&a), &[change("X")], &backups).unwrap();
    let text = fs::read_to_string(&a).unwrap();
    let external = format!("{text}; changed\r\n");
    fs::write(&a, &external).unwrap();
    assert!(hotkeys::restore_last(root, &a, &next, &backups).is_err());
    assert_eq!(fs::read_to_string(&a).unwrap(), external);
    fs::write(&a, &text).unwrap();
    fs::write(backup, "garbage").unwrap();
    assert!(hotkeys::restore_last(root, &a, &next, &backups).is_err());
    assert_eq!(fs::read_to_string(&a).unwrap(), text);
}

#[test]
fn refuses_wrong_account_or_stale_snapshot_without_creating_backup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let a = profile(root, "11", "Q,E");
    let b = profile(root, "22", "T,Y");
    let original = fs::read(&b).unwrap();
    let backups = root.join("backup");
    let expected = load(&a);
    let changes = [change("Control+J,E,R")];
    assert!(hotkeys::update(root, &b, &expected, &changes, &backups).is_err());
    assert_eq!(fs::read(&b).unwrap(), original);
    profile(root, "11", "Z,Y");
    assert!(hotkeys::update(root, &a, &expected, &changes, &backups).is_err());
    assert_eq!(load(&a)[1], change("Z,Y"));
    assert!(!backups.exists());
}

#[test]
fn preserves_bom_comments_alternates_and_distinct_backups_on_reload() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let a = profile(root, "11", "Q,E");
    let b = profile(root, "22", "T,Y");
    let backups = root.join("backup");
    let before = fs::read_to_string(&a).unwrap();
    let changes = [change("Control+J,E,R")];
    let (saved, first) = hotkeys::update(root, &a, &load(&a), &changes, &backups).unwrap();
    assert_eq!(saved, load(&a));
    assert_eq!(
        fs::read_to_string(&a).unwrap(),
        before.replace("Q,E", "Control+J,E,R")
    );
    let (_, second) = hotkeys::update(root, &b, &load(&b), &[change("")], &backups).unwrap();
    assert_ne!(first, second);
    assert_eq!(fs::read_to_string(first).unwrap(), before);
    assert_eq!(load(&second)[1], change("T,Y"));
    assert_eq!(load(&b)[1], change(""));
}

#[test]
fn interrupted_backup_or_invalid_change_keeps_the_original_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let a = profile(root, "11", "Q,E");
    let original = fs::read(&a).unwrap();
    let backups = root.join("backup");
    let expected = load(&a);
    let settings = expected[0].clone();
    for entry in [settings, change("Q\r\nOther/Unit=E")] {
        assert!(hotkeys::update(root, &a, &expected, &[entry], &backups).is_err());
    }
    assert!(!backups.exists());
    fs::write(&backups, "同名文件挡住备份目录").unwrap();
    assert!(hotkeys::update(root, &a, &expected, &[change("B")], &backups).is_err());
    assert_eq!(fs::read(&a).unwrap(), original);
}
