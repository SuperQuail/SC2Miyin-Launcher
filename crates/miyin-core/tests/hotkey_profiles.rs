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
