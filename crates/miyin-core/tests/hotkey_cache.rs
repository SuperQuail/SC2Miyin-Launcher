//! 使用独立的库和缓存目录，验证跨次读取、增量刷新以及损坏降级。
use miyin_core::campaign_hotkeys::{campaign_units, campaign_units_cached, rebuild_campaign_units};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn fixture(dir: &Path) -> (PathBuf, PathBuf) {
    let root = dir.join("战役").join("Core.SC2Mod");
    let cache = dir.join("data/cache");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("UnitData.xml"),r#"<Catalog><CUnit id="Unit"><LayoutButtons Face="Heal" Type="AbilCmd"/></CUnit></Catalog>"#).unwrap();
    fs::write(root.join("GameHotkeys.txt"), "Button/Hotkey/Heal=Q").unwrap();
    (root, cache)
}

fn cache_file(dir: &Path, extension: &str) -> PathBuf {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .flatten()
        .find(|e| e.path().extension().is_some_and(|v| v == extension))
        .unwrap()
        .into_path()
}

#[test]
fn cache_tracks_changed_added_and_removed_tables_and_can_be_rebuilt() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = fixture(tmp.path());
    let first = campaign_units_cached(&root, &cache).unwrap();
    assert_eq!(first, campaign_units(&root).unwrap());
    let path = cache_file(&cache, "json");
    let stamp = path.metadata().unwrap().modified().unwrap();
    let read = || campaign_units_cached(&root, &cache).unwrap();
    fs::write(root.join("irrelevant.bin"), "ignored").unwrap();
    assert_eq!(read(), first);
    assert_eq!(path.metadata().unwrap().modified().unwrap(), stamp);
    fs::write(root.join("GameHotkeys.txt"), "Button/Hotkey/Heal=Control+R").unwrap();
    assert_eq!(read()[0].commands[0].key, "Control+R");
    fs::write(
        root.join("ButtonData.xml"),
        r#"<Catalog><CButton id="Heal" Hotkey="K"/></Catalog>"#,
    )
    .unwrap();
    assert_eq!(read()[0].commands[0].key, "K");
    fs::rename(root.join("ButtonData.xml"), root.join("saved.txt")).unwrap();
    assert_eq!(read()[0].commands[0].key, "Control+R");
    let file = root.join("GameHotkeys.txt");
    let when = file.metadata().unwrap().modified().unwrap();
    fs::write(&file, "Button/Hotkey/Heal=Control+J").unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(file)
        .unwrap()
        .set_modified(when)
        .unwrap();
    assert_eq!(
        rebuild_campaign_units(&root, &cache).unwrap()[0].commands[0].key,
        "Control+J"
    );
    assert_eq!(read(), campaign_units(&root).unwrap());
    fs::rename(root.join("UnitData.xml"), root.join("inactive.txt")).unwrap();
    assert!(read().is_empty());
}

#[test]
fn broken_cache_or_read_only_location_never_blocks_the_page() {
    let tmp = tempfile::tempdir().unwrap();
    let (root, cache) = fixture(tmp.path());
    let first = campaign_units_cached(&root, &cache).unwrap();
    for ext in ["json", "parts"] {
        fs::write(cache_file(&cache, ext), "{").unwrap();
    }
    assert_eq!(campaign_units_cached(&root, &cache).unwrap(), first);
    let blocked = tmp.path().join("file");
    fs::write(&blocked, "unwritable directory").unwrap();
    assert_eq!(campaign_units_cached(&root, &blocked).unwrap(), first);
    assert_eq!(fs::read_to_string(blocked).unwrap(), "unwritable directory");
}

#[test]
fn same_names_in_different_campaigns_and_simultaneous_preload_are_isolated() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, cache) = fixture(&tmp.path().join("A"));
    let (b, _) = fixture(&tmp.path().join("B"));
    fs::write(b.join("GameHotkeys.txt"), "Button/Hotkey/Heal=W").unwrap();
    std::thread::scope(|scope| {
        let mut requests = Vec::new();
        for (root, expected) in [(&a, "Q"), (&b, "W"), (&a, "Q"), (&b, "W")] {
            let cache = &cache;
            requests.push(scope.spawn(move || {
                assert_eq!(
                    campaign_units_cached(root, cache).unwrap()[0].commands[0].key,
                    expected
                )
            }));
        }
        for request in requests {
            request.join().unwrap();
        }
    });
}
