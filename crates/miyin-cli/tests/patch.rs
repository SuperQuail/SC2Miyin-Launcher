//! Exercise patch authoring through the published binary and its JSON contract.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn patch(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_miyin-cli"))
        .current_dir(root)
        .arg("patch")
        .args(args)
        .output()
        .expect("run CLI")
}

fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON stdout")
}

fn failure(output: Output) {
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn init_preview_export_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let index = root.join("baseline.json");
    fs::create_dir_all(root.join("source/组件")).unwrap();
    fs::create_dir(root.join("patches")).unwrap();
    fs::write(root.join("source/组件/replace.xml"), b"old").unwrap();
    fs::write(root.join("source/组件/delete.xml"), b"gone").unwrap();
    fs::write(root.join("source/组件/ignored.txt"), b"ignored").unwrap();
    fs::write(root.join("source/.miyinignore"), b"*.txt\n").unwrap();
    fs::write(root.join("source/unselected.SC2Map"), b"not selected").unwrap();

    let init = [
        "init",
        "--source",
        "source",
        "--index",
        "baseline.json",
        "--mod-name",
        "演示",
        "--version",
        "1.0.0",
        "--dir",
        "组件",
        "--remap",
        "组件=Mods/Demo.SC2Mod",
    ];
    let report = success(patch(root, &init));
    assert_eq!(report["files"], 2);
    assert_eq!(report["version"], "1.0.0");
    let baseline = fs::read(&index).unwrap();
    failure(patch(root, &init));
    assert_eq!(fs::read(&index).unwrap(), baseline);

    fs::write(root.join("source/组件/replace.xml"), b"replacement").unwrap();
    fs::write(root.join("source/组件/new.xml"), b"new").unwrap();
    fs::remove_file(root.join("source/组件/delete.xml")).unwrap();
    let planned = success(patch(
        root,
        &[
            "preview",
            "--index",
            "baseline.json",
            "--to",
            "1.1.0",
            "--pretty",
        ],
    ));
    assert_eq!(planned["format"], 1);
    assert_eq!(planned["mod_name"], "演示");
    assert_eq!(planned["from_version"], "1.0.0");
    assert_eq!(planned["to_version"], "1.1.0");
    assert_eq!(
        planned["deletes"],
        serde_json::json!(["Mods/Demo.SC2Mod/delete.xml"])
    );
    assert_eq!(planned["writes"].as_array().unwrap().len(), 2);
    assert_eq!(planned["writes"][0]["path"], "Mods/Demo.SC2Mod/new.xml");
    assert_eq!(planned["writes"][0]["size"], 3);
    assert_eq!(
        planned["writes"][0]["sha256"],
        "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437"
    );
    assert_eq!(fs::read(&index).unwrap(), baseline);
    assert_eq!(fs::read_dir(root.join("patches")).unwrap().count(), 0);

    let occupied = root.join("patches/patch-1.0.0-1.1.0.zip");
    fs::write(&occupied, b"existing archive").unwrap();
    let exported = success(patch(
        root,
        &[
            "export",
            "--index",
            "baseline.json",
            "--to",
            "1.1.0",
            "--output-dir",
            "patches",
            "--fast",
        ],
    ));
    assert_eq!(exported["manifest"], planned);
    assert_eq!(fs::read(occupied).unwrap(), b"existing archive");
    let path = Path::new(exported["path"].as_str().unwrap());
    assert!(path.ends_with("patches/patch-1.0.0-1.1.0-2.zip"));
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    let manifest: Value =
        serde_json::from_reader(zip.by_name("miyin-patch.json").unwrap()).unwrap();
    assert_eq!(manifest, planned);
    for (file, expected) in [("new.xml", "new"), ("replace.xml", "replacement")] {
        let mut content = String::new();
        zip.by_name(&format!("payload/Mods/Demo.SC2Mod/{file}"))
            .unwrap()
            .read_to_string(&mut content)
            .unwrap();
        assert_eq!(content, expected);
    }
    let advanced = fs::read(&index).unwrap();
    let next = success(patch(
        root,
        &["preview", "--index", "baseline.json", "--to", "1.2.0"],
    ));
    assert_eq!(next["from_version"], "1.1.0");
    assert_eq!(next["writes"], serde_json::json!([]));
    assert_eq!(next["deletes"], serde_json::json!([]));
    failure(patch(
        root,
        &[
            "export",
            "--index",
            "baseline.json",
            "--to",
            "1.2.0",
            "--output-dir",
            "patches",
        ],
    ));
    assert_eq!(fs::read(index).unwrap(), advanced);
    assert_eq!(fs::read_dir(root.join("patches")).unwrap().count(), 2);
}

#[test]
fn default_selection_and_invalid_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("source")).unwrap();
    fs::write(root.join("source/example.SC2Map"), b"content").unwrap();
    let report = success(patch(
        root,
        &[
            "init",
            "--index",
            "baseline.json",
            "--source",
            "source",
            "--mod-name",
            "Demo",
            "--version",
            "1.0.0",
            "--remap",
            "=Maps/Demo",
        ],
    ));
    assert_eq!(report["files"], 1);
    let index: Value =
        serde_json::from_slice(&fs::read(root.join("baseline.json")).unwrap()).unwrap();
    assert_eq!(
        index["files"]["Maps/Demo/example.SC2Map"]["source_path"],
        "example.SC2Map"
    );
    failure(patch(
        root,
        &["preview", "--index", "missing.json", "--to", "1.1.0"],
    ));
    failure(patch(
        root,
        &["preview", "--index", "baseline.json", "--to", "1.0.0"],
    ));
    failure(patch(root, &["preview", "--index", "--to", "1.1.0"]));
    failure(patch(
        root,
        &["export", "--index", "baseline.json", "--to", "1.1.0"],
    ));
    let help = patch(root, &["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("patch init"));
}
