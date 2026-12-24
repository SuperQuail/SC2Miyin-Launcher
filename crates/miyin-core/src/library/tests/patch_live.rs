//! 只在临时游戏和库里校验已启用战役的补丁状态。
use super::fixture::*;
use crate::library::{ImportMode, Manifest, activate, compose, import, patch};
use std::fs;

#[test]
fn active_patch_refreshes_only_the_selected_custom_without_switching_saves() {
    let mut f = fixture();
    let docs = f.work.path().join("documents");
    let banks = docs.join("Banks");
    fs::create_dir_all(&banks).unwrap();
    f.installation.documents_root = Some(docs);
    let lib = &f.library;
    crate::saves::set_isolation(lib.root(), &banks, true).unwrap();
    let install = |name: &str| {
        let pack = package(
            &f,
            &format!("{name}.zip"),
            name,
            &[&format!("{name}.SC2Map")],
        );
        let v = import(lib, &pack, "custom", ImportMode::Rename).unwrap();
        activate(lib, &f.installation, "custom", Some(&v.id)).unwrap();
        v.id
    };
    let a = install("alpha");
    let b = install("beta");
    fs::create_dir_all(&banks).unwrap();
    fs::write(banks.join("beta.SC2Bank"), "beta progress").unwrap();
    let group = crate::saves::isolation(lib.root()).unwrap().active;
    let overlay = f.work.path().join("extra.SC2Mod");
    fs::write(&overlay, "alpha extra").unwrap();
    let deployed = f.installation.mods_root.join("extra.SC2Mod");
    let target = patch::Target::new(lib, &f.installation, "custom", &a);
    let patch = target.import(&overlay, None, None).unwrap();
    let check = || {
        assert_eq!(fs::read_to_string(&deployed).unwrap(), "alpha extra");
        assert_eq!(lib.index().slots["custom"].active.as_ref(), Some(&b));
        assert_eq!(crate::saves::isolation(lib.root()).unwrap().active, group);
        assert_eq!(
            fs::read_to_string(banks.join("beta.SC2Bank")).unwrap(),
            "beta progress"
        );
        assert!(compose::bindings_of(lib, "custom", &b).is_empty());
    };
    check();
    target
        .configure_binding(&patch.id, Some(false), None)
        .unwrap();
    assert!(!deployed.exists());
    target
        .configure_binding(&patch.id, Some(true), Some(200))
        .unwrap();
    check();
    target.unbind(&patch.id).unwrap();
    assert!(!deployed.exists());
    target.bind(&patch.id).unwrap();
    check();
    assert_eq!(fs::read_to_string(overlay).unwrap(), "alpha extra");
}

#[test]
fn active_patch_conflicting_with_another_owner_preserves_all_originals() {
    let mut f = fixture();
    f.installation.documents_root = None;
    let lib = &f.library;
    let mut ids = Vec::new();
    for name in ["one", "two"] {
        let pack = package(
            &f,
            &format!("{name}.zip"),
            name,
            &[&format!("{name}.SC2Map")],
        );
        let v = import(lib, &pack, "custom", ImportMode::Rename).unwrap();
        activate(lib, &f.installation, "custom", Some(&v.id)).unwrap();
        ids.push(v.id);
    }
    let a = patch::Target::new(lib, &f.installation, "custom", &ids[0]);
    let b = patch::Target::new(lib, &f.installation, "custom", &ids[1]);
    let overlay = f.work.path().join("Shared.SC2Mod");
    fs::write(&overlay, "original").unwrap();
    a.import(&overlay, None, None).unwrap();
    let index = fs::read(lib.index_path()).unwrap();
    let manifest = fs::read(Manifest::path(lib.root())).unwrap();
    let other = f.work.path().join("other");
    fs::create_dir(&other).unwrap();
    let file = other.join("shared.SC2Mod");
    fs::write(&file, "changed").unwrap();
    assert!(
        b.import(&file, None, None)
            .unwrap_err()
            .to_string()
            .contains("正在使用")
    );
    assert_eq!(fs::read(lib.index_path()).unwrap(), index);
    assert_eq!(fs::read(Manifest::path(lib.root())).unwrap(), manifest);
    assert_eq!(
        fs::read_to_string(f.installation.mods_root.join("Shared.SC2Mod")).unwrap(),
        "original"
    );
    assert_eq!(fs::read_to_string(file).unwrap(), "changed");
    assert_eq!(fs::read_dir(lib.patches_dir()).unwrap().count(), 1);
}
