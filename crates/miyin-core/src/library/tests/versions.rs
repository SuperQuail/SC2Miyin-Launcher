//! 版本管理的完整包、任意切换与删除。只在临时库和模拟安装上运行。

use super::fixture::*;
use crate::library::{
    self, Binding, ImportMode, PANEL_DATA_DIR, binding_key, import,
    versions::{self, Action},
};
use std::fs;
use std::path::{Path, PathBuf};

fn package_for(f: &Fixture, version: &str, id: &str, slot: &str) -> PathBuf {
    build_zip(
        f.work.path(),
        &format!("{version}-{slot}-{id}.zip"),
        &[
            (
                "metadata.txt",
                &format!("title=测试改版\nid={id}\ncampaign={slot}\nversion={version}\n"),
            ),
            ("maps/mission.SC2Map", version),
            (&format!("manual-{version}.pdf"), version),
        ],
    )
}

fn setup() -> (Fixture, String) {
    let mut f = fixture();
    f.installation.documents_root = None;
    let v = import(
        &f.library,
        &package_for(&f, "1.0", "abc", "wol"),
        "wol",
        ImportMode::Rename,
    )
    .unwrap();
    (f, v.id)
}

pub(super) fn manage(
    f: &Fixture,
    id: &str,
    action: Action,
    path: Option<&Path>,
) -> crate::Result<Vec<String>> {
    let previous = versions::list(&f.library, "wol", id)?.current.id;
    versions::manage(
        &f.library,
        &f.installation,
        "wol",
        id,
        &previous,
        action,
        path,
    )
}

fn update(f: &Fixture, id: &str, version: &str) {
    let path = package_for(f, version, "abc", "wol");
    let preview = versions::preview(&f.library, "wol", id, &path).unwrap();
    assert!(!preview.incremental);
    manage(f, id, Action::Import { preview }, Some(&path)).unwrap();
}

pub(super) fn history_id(f: &Fixture, id: &str, version: &str) -> String {
    versions::list(&f.library, "wol", id)
        .unwrap()
        .history
        .into_iter()
        .find(|entry| entry.version.as_deref() == Some(version))
        .unwrap()
        .id
}

#[test]
fn full_versions_keep_one_card_and_follow_documents_bindings_panel_and_save_group() {
    let (f, id) = setup();
    let lib = &f.library;
    let root = lib.slot_dir("wol").join(&id);
    let marker = root.join(PANEL_DATA_DIR).join("settings");
    fs::write(&marker, "keep").unwrap();
    let key = binding_key("wol", &id);
    let mut index = lib.index();
    index.bindings.insert(
        key.clone(),
        vec![Binding {
            patch_id: "local".into(),
            enabled: false,
            priority: 24,
        }],
    );
    lib.save_index(&index).unwrap();
    update(&f, &id, "2.0");
    update(&f, &id, "3.0");
    for version in ["1.0", "3.0", "2.0", "1.0"] {
        manage(
            &f,
            &id,
            Action::Switch {
                id: history_id(&f, &id, version),
            },
            None,
        )
        .unwrap();
        assert_eq!(versions::list(lib, "wol", &id).unwrap().history.len(), 2);
        assert_eq!(slot(&f, "wol").variants.len(), 1);
        assert_eq!(
            fs::read_to_string(root.join("maps/mission.SC2Map")).unwrap(),
            version
        );
        assert_eq!(lib.doc_bytes("wol", &id).unwrap(), version.as_bytes());
        assert_eq!(lib.index().bindings[&key][0].priority, 24);
        assert_eq!(
            crate::saves::isolation_key(lib, "wol", Some(&id)),
            "wol/abc"
        );
        assert_eq!(fs::read_to_string(&marker).unwrap(), "keep");
    }
    assert!(manage(&f, &id, Action::DeleteLast, None).is_err());
    manage(
        &f,
        &id,
        Action::Delete {
            id: history_id(&f, &id, "3.0"),
        },
        None,
    )
    .unwrap();
    manage(
        &f,
        &id,
        Action::DeleteCurrent {
            replacement: history_id(&f, &id, "2.0"),
        },
        None,
    )
    .unwrap();
    let versions = versions::list(lib, "wol", &id).unwrap();
    assert!(versions.history.is_empty());
    assert_eq!(versions.current.version.as_deref(), Some("2.0"));
    manage(&f, &id, Action::DeleteLast, None).unwrap();
    assert!(!root.exists());
    assert!(lib.variant("wol", &id).is_none());
    assert!(!lib.index().bindings.contains_key(&key));
}

#[test]
fn rejects_wrong_package_stale_confirmation_and_traversal() {
    let (f, id) = setup();
    for (version, registration, slug) in [
        ("2.0", "different", "wol"),
        ("2.0", "abc", "hots"),
        ("1.0", "abc", "wol"),
    ] {
        let path = package_for(&f, version, registration, slug);
        assert!(versions::preview(&f.library, "wol", &id, &path).is_err());
    }
    let conflict = package_for(&f, "2.0", "other", "wol");
    assert!(import(&f.library, &conflict, "wol", ImportMode::Overwrite).is_err());
    let before = versions::list(&f.library, "wol", &id).unwrap().current.id;
    let path = package_for(&f, "2.0", "abc", "wol");
    let preview = versions::preview(&f.library, "wol", &id, &path).unwrap();
    let replaced = package_for(&f, "3.0", "abc", "wol");
    assert!(manage(&f, &id, Action::Import { preview }, Some(&replaced)).is_err());
    update(&f, &id, "2.0");
    let valid = history_id(&f, &id, "1.0");
    assert!(
        versions::manage(
            &f.library,
            &f.installation,
            "wol",
            &id,
            &before,
            Action::Delete { id: valid },
            None
        )
        .is_err()
    );
    for path in ["../", "v-../../campaigns", "C:/", "v-..\\other"] {
        assert!(manage(&f, &id, Action::Delete { id: path.into() }, None).is_err());
    }
    assert_eq!(
        versions::list(&f.library, "wol", &id)
            .unwrap()
            .history
            .len(),
        1
    );
}

#[test]
fn direct_removal_clears_only_this_card_including_old_incremental_backups() {
    let (f, id) = setup();
    let lib = &f.library;
    let duplicate = import(
        lib,
        &package_for(&f, "1.0", "other", "wol"),
        "wol",
        ImportMode::Rename,
    )
    .unwrap();
    let path = package_for(&f, "2.0", "abc", "wol");
    library::import_for_installation(
        lib,
        &f.installation,
        &path,
        "wol",
        ImportMode::Overwrite,
        None,
        None,
    )
    .unwrap();
    assert_eq!(versions::list(lib, "wol", &id).unwrap().history.len(), 1);
    let backup = lib.root().join("version-backups/wol").join(&id);
    fs::create_dir_all(&backup).unwrap();
    fs::write(backup.join("legacy"), "legacy").unwrap();
    let history = lib.root().join("version-history/wol").join(&id);
    let sentinel = lib.root().join("saves/keep");
    fs::create_dir_all(sentinel.parent().unwrap()).unwrap();
    fs::write(&sentinel, "player").unwrap();
    library::remove_variant(lib, &f.installation, "wol", &id).unwrap();
    assert!(!backup.exists() && !history.exists());
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "player");
    assert_eq!(lib.doc_bytes("wol", &duplicate.id).unwrap(), b"1.0");
}

#[test]
fn failed_index_save_restores_current_history_and_whole_card() {
    let (f, id) = setup();
    update(&f, &id, "2.0");
    let lib = &f.library;
    let old = history_id(&f, &id, "1.0");
    fs::create_dir(lib.index_path().with_extension("tmp")).unwrap();
    assert!(manage(&f, &id, Action::Switch { id: old.clone() }, None).is_err());
    assert!(
        manage(
            &f,
            &id,
            Action::DeleteCurrent {
                replacement: old.clone()
            },
            None
        )
        .is_err()
    );
    assert!(library::remove_variant(lib, &f.installation, "wol", &id).is_err());
    assert_eq!(lib.doc_bytes("wol", &id).unwrap(), b"2.0");
    assert_eq!(history_id(&f, &id, "1.0"), old);
    assert_eq!(versions::list(lib, "wol", &id).unwrap().history.len(), 1);
}

#[test]
fn active_full_update_switch_and_delete_keep_selected_mod_installed() {
    let (f, id) = setup();
    library::activate(&f.library, &f.installation, "wol", Some(&id)).unwrap();
    let assert_live = |version: &str| {
        assert_eq!(slot(&f, "wol").active.as_deref(), Some(id.as_str()));
        assert_eq!(
            versions::list(&f.library, "wol", &id)
                .unwrap()
                .current
                .version
                .as_deref(),
            Some(version)
        );
        assert_eq!(
            fs::read_to_string(f.installation.campaign_maps_root.join("mission.SC2Map")).unwrap(),
            version
        );
    };
    assert_live("1.0");
    update(&f, &id, "2.0");
    assert_live("2.0");
    manage(
        &f,
        &id,
        Action::Switch {
            id: history_id(&f, &id, "1.0"),
        },
        None,
    )
    .unwrap();
    assert_live("1.0");
    manage(
        &f,
        &id,
        Action::DeleteCurrent {
            replacement: history_id(&f, &id, "2.0"),
        },
        None,
    )
    .unwrap();
    assert_live("2.0");
    assert!(
        versions::list(&f.library, "wol", &id)
            .unwrap()
            .history
            .is_empty()
    );
}

#[cfg(windows)]
#[test]
fn busy_index_does_not_consume_history() {
    use std::os::windows::fs::OpenOptionsExt;
    let (f, id) = setup();
    update(&f, &id, "2.0");
    let old = history_id(&f, &id, "1.0");
    let _held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(f.library.index_path())
        .unwrap();
    assert!(manage(&f, &id, Action::Switch { id: old.clone() }, None).is_err());
    assert_eq!(history_id(&f, &id, "1.0"), old);
    assert_eq!(f.library.doc_bytes("wol", &id).unwrap(), b"2.0");
}

#[test]
fn incomplete_replacement_cannot_discard_the_current_version() {
    let (f, id) = setup();
    update(&f, &id, "2.0");
    let old = history_id(&f, &id, "1.0");
    let entry = f
        .library
        .root()
        .join("version-history/wol")
        .join(&id)
        .join(&old);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(entry.join("files.json")).unwrap()).unwrap();
    let hash = manifest["restore"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["path"] == "maps/mission.SC2Map")
        .unwrap()["sha256"]
        .as_str()
        .unwrap()
        .to_string();
    let blob = entry
        .parent()
        .unwrap()
        .join("blobs")
        .join(&hash[..2])
        .join(&hash[2..]);
    fs::remove_file(blob).unwrap();
    assert!(
        manage(
            &f,
            &id,
            Action::DeleteCurrent {
                replacement: old.clone()
            },
            None
        )
        .is_err()
    );
    assert_eq!(f.library.doc_bytes("wol", &id).unwrap(), b"2.0");
    assert_eq!(history_id(&f, &id, "1.0"), old);
}

#[test]
fn legacy_full_history_directories_remain_switchable() {
    let (f, id) = setup();
    update(&f, &id, "2.0");
    let entry = f
        .library
        .root()
        .join("version-history/wol")
        .join(&id)
        .join(history_id(&f, &id, "1.0"));
    let variant_json = fs::read(entry.join("variant.json")).unwrap();
    let legacy = entry.parent().unwrap().join("v-legacy");
    fs::create_dir_all(legacy.join("files/maps")).unwrap();
    fs::write(legacy.join("variant.json"), &variant_json).unwrap();
    fs::write(legacy.join("files/maps/mission.SC2Map"), "1.0").unwrap();
    fs::write(legacy.join("files/manual-1.0.pdf"), "1.0").unwrap();
    let list = versions::list(&f.library, "wol", &id).unwrap();
    assert!(list.history.iter().any(|row| row.id == "v-legacy"));
    manage(
        &f,
        &id,
        Action::Switch {
            id: "v-legacy".into(),
        },
        None,
    )
    .unwrap();
    let root = f.library.slot_dir("wol").join(&id);
    assert_eq!(
        fs::read_to_string(root.join("maps/mission.SC2Map")).unwrap(),
        "1.0"
    );
    assert!(!legacy.exists());
}

#[test]
fn deactivate_then_switch_keeps_both_versions() {
    let (f, id) = setup();
    update(&f, &id, "2.0");
    library::activate(&f.library, &f.installation, "wol", Some(&id)).unwrap();
    let old = history_id(&f, &id, "1.0");
    manage(&f, &id, Action::Deactivate, None).unwrap();
    assert!(
        !f.installation
            .campaign_maps_root
            .join("mission.SC2Map")
            .exists()
    );
    assert!(slot(&f, "wol").active.is_none());
    manage(&f, &id, Action::Switch { id: old }, None).unwrap();
    assert_eq!(
        versions::list(&f.library, "wol", &id)
            .unwrap()
            .current
            .version
            .as_deref(),
        Some("1.0")
    );
    history_id(&f, &id, "2.0");
}

#[test]
fn deactivate_one_custom_does_not_stop_the_other() {
    let f = fixture();
    let install = |name: &str| {
        let pack = package(
            &f,
            &format!("{name}.zip"),
            name,
            &[&format!("{name}.SC2Map")],
        );
        let v = import(&f.library, &pack, "custom", ImportMode::Rename).unwrap();
        library::activate(&f.library, &f.installation, "custom", Some(&v.id)).unwrap();
        v.id
    };
    let a = install("one");
    let b = install("two");
    let current = versions::list(&f.library, "custom", &a).unwrap().current;
    let stop = |expected: &str| {
        versions::manage(
            &f.library,
            &f.installation,
            "custom",
            &a,
            expected,
            Action::Deactivate,
            None,
        )
    };
    assert!(stop("stale").is_err());
    assert_eq!(
        library::activation::enabled_variants(&f.library, &f.installation).len(),
        2
    );
    stop(&current.id).unwrap();
    assert!(stop(&current.id).is_err());
    assert_eq!(slot(&f, "custom").active, Some(b.clone()));
    assert_eq!(
        library::activation::enabled_variants(&f.library, &f.installation),
        vec![("custom".to_owned(), b)]
    );
    assert_eq!(slot(&f, "custom").variants.len(), 2);
}

#[test]
fn active_index_write_failure_preserves_installed_files_and_saved_history() {
    let (f, id) = setup();
    update(&f, &id, "2.0");
    library::activate(&f.library, &f.installation, "wol", Some(&id)).unwrap();
    let old = history_id(&f, &id, "1.0");
    let lib = &f.library;
    let manifest = library::Manifest::path(lib.root());
    let before = fs::read(&manifest).unwrap();
    let index = fs::read(lib.index_path()).unwrap();
    fs::create_dir(lib.index_path().with_extension("tmp")).unwrap();
    let err = manage(&f, &id, Action::Switch { id: old.clone() }, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("已恢复更新前的游戏文件"), "{err}");
    assert_eq!(fs::read(manifest).unwrap(), before);
    assert_eq!(fs::read(lib.index_path()).unwrap(), index);
    assert_eq!(
        fs::read(f.installation.campaign_maps_root.join("mission.SC2Map")).unwrap(),
        b"2.0"
    );
    assert_eq!(lib.doc_bytes("wol", &id).unwrap(), b"2.0");
    assert_eq!(history_id(&f, &id, "1.0"), old);
    assert_eq!(versions::list(lib, "wol", &id).unwrap().history.len(), 1);
}

#[test]
fn split_full_version_and_overlay() {
    let (f, id) = setup();
    let split = |path: PathBuf| {
        for (i, chunk) in fs::read(&path).unwrap().chunks(100).enumerate() {
            fs::write(path.with_extension(format!("zip.{:03}", i + 1)), chunk).unwrap();
        }
        crate::archive::volumes::groups(vec![path.with_extension("zip.002")])
            .remove(0)
            .path
    };
    let path = split(package_for(&f, "2.0", "abc", "wol"));
    let preview = versions::preview(&f.library, "wol", &id, &path).unwrap();
    manage(&f, &id, Action::Import { preview }, Some(&path)).unwrap();
    let list = versions::list(&f.library, "wol", &id).unwrap();
    assert_eq!(list.current.version.as_deref(), Some("2.0"));
    manage(
        &f,
        &id,
        Action::Switch {
            id: list.history[0].id.clone(),
        },
        None,
    )
    .unwrap();
    let overlay = split(build_zip(
        f.work.path(),
        "patch.zip",
        &[("Mods/Test.SC2Mod", "patch")],
    ));
    let p = library::patch::import_patch_for(&f.library, &overlay, None, "wol", &id, None).unwrap();
    assert!(
        library::compose::bindings_of(&f.library, "wol", &id)
            .iter()
            .any(|(b, _)| b.patch_id == p.id && b.enabled)
    );
}

#[test]
fn encrypted_split_full_update() {
    let f = fixture();
    let base = encrypted_package(&f, "secret.zip", "sample-password", "测试改版");
    let (other, other_id) = {
        let mut other = fixture();
        other.installation.documents_root = None;
        let v = import(
            &other.library,
            &package_for(&other, "2.0", "abc", "wol"),
            "wol",
            ImportMode::Rename,
        )
        .unwrap();
        (other, v.id)
    };
    for (i, chunk) in fs::read(&base).unwrap().chunks(128).enumerate() {
        fs::write(base.with_extension(format!("zip.{:03}", i + 1)), chunk).unwrap();
    }
    let path = base.with_extension("zip.001");
    let preview = |pw| {
        versions::preview_selected_with_password(&other.library, "wol", &other_id, &path, None, pw)
    };
    assert!(matches!(
        preview(Some("bad")),
        Err(crate::Error::PasswordRequired(_))
    ));
    let password = Some("sample-password");
    let action = Action::Import {
        preview: preview(password).unwrap(),
    };
    let expected = versions::list(&other.library, "wol", &other_id)
        .unwrap()
        .current
        .id;
    versions::manage_with_password(
        &other.library,
        &other.installation,
        "wol",
        &other_id,
        &expected,
        action,
        (Some(&path), password),
    )
    .unwrap();
    assert_eq!(
        versions::list(&other.library, "wol", &other_id)
            .unwrap()
            .current
            .version
            .as_deref(),
        Some("1.0")
    );
}
