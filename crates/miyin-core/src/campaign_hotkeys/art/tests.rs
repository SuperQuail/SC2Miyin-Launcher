use std::{fs, path::Path};

use super::{Assets, IconKind, IconRequest};

fn pack(root: &Path, group: &str, color: [u8; 3]) {
    let path = root.join(format!("{group}.SC2Mod/Base.SC2Data"));
    fs::create_dir_all(path.join("GameData")).unwrap();
    fs::write(
        path.join("GameData.xml"),
        r#"<Includes><Catalog path="GameData\Custom.xml"/></Includes>"#,
    )
    .unwrap();
    fs::write(path.join("GameData/Custom.xml"), r#"<Catalog>
        <CActorMissile id="UnitActor" unitName="Pilot"><UnitIcon value="Assets\Pilot.tga"/></CActorMissile>
        <CActorUnit id="Landing" unitName="Dropship" parent="Base"/>
        <CActorUnit id="Base"><UnitIcon value="Assets\Pilot.tga"/></CActorUnit>
        <CButton id="Recruit"><Icon value="Assets\Pilot.tga"/></CButton>
        <CAbilTrain id="Train"><InfoArray><Button DefaultButtonFace="Recruit"/><Unit value="RecruitPilot"/></InfoArray></CAbilTrain>
        <CUnit id="PilotVariant"><LeaderAlias value="Pilot"/></CUnit>
        <CUnit id="ElitePilotBurrowed"><AIEvaluateAlias value="Pilot"/></CUnit>
        <CUnit id="Unrelated"><AIEvaluateAlias value="Pilot"/></CUnit>
        <CButton id="Cross"><Icon value="..\Other.SC2Mod\Assets\Pilot.tga"/></CButton>
    </Catalog>"#).unwrap();
    let art = path.parent().unwrap().join("Assets");
    fs::create_dir_all(&art).unwrap();
    let mut data = vec![0; 18];
    data[2] = 2;
    data[12] = 2;
    data[14] = 2;
    data[16] = 24;
    data.extend(color.repeat(4));
    fs::write(art.join("Pilot.tga"), data).unwrap();
}

fn unit(group: &str, id: &str) -> IconRequest {
    IconRequest {
        kind: IconKind::Unit,
        id: id.into(),
        group: Some(group.into()),
    }
}

#[test]
fn package_has_priority_and_derived_art_stays_with_its_version() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    pack(first.path(), "Fleet", [12, 110, 20]);
    pack(first.path(), "Other", [180, 120, 20]);
    pack(second.path(), "Fleet", [50, 20, 100]);
    let mut assets = Assets::default();
    let list = [
        "Pilot",
        "PilotFlying",
        "Dropship",
        "RecruitPilot",
        "PilotVariant",
        "ElitePilotBurrowed",
    ]
    .map(|name| unit("Fleet", name));
    let icons = assets.icons(Some(first.path()), &list);
    let image = icons[0].as_ref().unwrap();
    assert!(image.starts_with(b"\x89PNG"));
    assert!(icons.iter().all(|img| img == &icons[0]));
    let other = assets.icons(Some(first.path()), &[unit("Other", "Pilot")]);
    assert_ne!(icons[0], other[0]);
    let next = assets.icons(Some(second.path()), &list);
    assert_ne!(icons[0], next[0]);
    assert_eq!(assets.icons(None, &list), vec![None; list.len()]);
    assets.clear_campaign();
    assert_eq!(assets.icons(Some(first.path()), &list), icons);
}

#[test]
fn never_returns_arbitrary_files_or_unrelated_ai_aliases() {
    let root = tempfile::tempdir().unwrap();
    pack(root.path(), "Other", [0, 0, 0]);
    let mut assets = Assets::default();
    assert!(assets.defaults().is_empty());
    let icons = assets.icons(
        Some(root.path()),
        &[
            unit("Other", "Unrelated"),
            unit("Other", "../Other.SC2Mod/Assets/Pilot.tga"),
            IconRequest {
                kind: IconKind::Button,
                ..unit("Other", "Cross")
            },
        ],
    );
    assert_eq!(icons, vec![None; 3]);
}
