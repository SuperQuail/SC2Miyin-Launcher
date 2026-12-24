//! 启动时的安装识别与自动挂载。全程使用独立的临时游戏目录。

use super::*;
use miyin_core::library::Manifest;
use std::fs;

#[test]
fn bootstrap_reports_corrupt_manifest_before_mounting() {
    let temp = tempfile::tempdir().unwrap();
    let paths = DataPaths::new(temp.path().join("data"));
    paths.ensure().unwrap();
    let game = temp.path().join("游戏");
    fs::create_dir(&game).unwrap();
    fs::write(game.join("StarCraft II.exe"), b"fixture").unwrap();
    let mut installation = resolve_installation(Some(&game)).unwrap();
    let docs = temp.path().join("docs");
    installation.documents_root = Some(docs.clone());
    installation.banks_root = Some(docs.join("Banks"));
    installation.arcade_banks_root = Some(docs.join("ArcadeBanks"));
    installation.user_maps_root = Some(docs.join("Maps"));
    assert_eq!(
        installation.root,
        miyin_core::safety::resolve(&game).unwrap()
    );

    let file = Manifest::path(&paths.root);
    fs::write(&file, b"{broken").unwrap();
    let state = AppState::bootstrap(installation, paths, temp.path().join("config.json"));
    let warnings = state.mount_warnings.lock().unwrap();
    assert!(warnings.iter().any(|line| line.contains("安装记录损坏")));
    assert_eq!(
        fs::read(file.with_extension("json.corrupt")).unwrap(),
        b"{broken"
    );
}

#[test]
fn bootstrap_reports_a_deferred_snapshot_after_explicit_opt_in() {
    let temp = tempfile::tempdir().unwrap();
    let paths = DataPaths::new(temp.path().join("data"));
    paths.ensure().unwrap();
    let game = temp.path().join("game");
    fs::create_dir(&game).unwrap();
    fs::write(game.join("StarCraft II.exe"), b"fixture").unwrap();
    let mut installation = resolve_installation(Some(&game)).unwrap();
    let roots = miyin_core::saves::SavesRoots::discover(&temp.path().join("docs"));
    miyin_core::saves::set_isolation_paths(&paths.root, &roots, true).unwrap();
    installation.documents_root = None;
    installation.banks_root = None;
    installation.user_maps_root = None;
    installation.arcade_banks_root = None;
    let state = AppState::bootstrap(installation, paths.clone(), temp.path().join("config.json"));
    assert!(
        state
            .mount_warnings
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("存档隔离"))
    );
    let initial = miyin_core::saves::isolation(&paths.root).unwrap();
    assert!(initial.enabled && initial.manage_saves && initial.active.is_none());
}
