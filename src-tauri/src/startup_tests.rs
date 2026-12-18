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
    let installation = resolve_installation(Some(&game)).unwrap();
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
