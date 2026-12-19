//! 普通补丁写操作。导入与目标挂载一并重放，不依赖提权进程的返回值。

use miyin_core::library::{Library, patch};
use serde_json::Value;

use super::{optional_text, source, text, value};

pub(super) fn run(
    op: &str,
    args: &Value,
    library: &Library,
    installation: &miyin_core::sc2::Installation,
) -> Result<Value, String> {
    if op == "import_patch" {
        return value(
            patch::Target::new(
                library,
                installation,
                &text(args, "slot")?,
                &text(args, "variant")?,
            )
            .import(
                &source(args, "path")?,
                optional_text(args, "password").as_deref(),
                optional_text(args, "name").as_deref(),
            ),
        );
    }
    let id = text(args, "patchId")?;
    match op {
        "delete_patch" => value(patch::remove_patch(library, &id)),
        "update_patch" => {
            let changes = serde_json::from_value(args["changes"].clone())
                .map_err(|error| format!("补丁属性无效：{error}"))?;
            value(patch::update_patch(library, &id, changes))
        }
        "bind_patch" | "unbind_patch" | "configure_patch" => {
            let slot = text(args, "slot")?;
            let variant = text(args, "variant")?;
            let target = patch::Target::new(library, installation, &slot, &variant);
            match op {
                "bind_patch" => value(target.bind(&id)),
                "unbind_patch" => value(target.unbind(&id)),
                _ => value(
                    target.configure_binding(
                        &id,
                        serde_json::from_value(args["enabled"].clone())
                            .map_err(|_| "补丁开关无效")?,
                        serde_json::from_value(args["priority"].clone())
                            .map_err(|_| "补丁优先级无效")?,
                    ),
                ),
            }
        }
        _ => Err(format!("未知操作：{op}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DATA_DIR_NAME, run};
    use miyin_core::library::{Library, Variant};
    use serde_json::json;

    #[test]
    fn worker_replays_scoped_import_configuration_and_removal() {
        let work = tempfile::tempdir().unwrap();
        let game = work.path().join("StarCraft II");
        std::fs::create_dir(&game).unwrap();
        std::fs::write(game.join("StarCraft II.exe"), b"").unwrap();
        let data = work.path().join(DATA_DIR_NAME);
        let library = Library::new(&data);
        let mut index = library.index();
        for id in ["A", "B"] {
            index
                .slots
                .entry("wol".into())
                .or_default()
                .variants
                .push(Variant {
                    id: id.into(),
                    ..Default::default()
                });
        }
        library.save_index(&index).unwrap();
        let path = work.path().join("test.SC2Mod");
        std::fs::write(&path, b"test").unwrap();
        let mut args =
            json!({"gameRoot":game,"dataRoot":data,"path":path,"slot":"wol","name":"覆盖层"});
        assert!(run("import_patch", &args).is_err());
        args["variant"] = json!("A");
        let result = run("import_patch", &args).unwrap();
        assert_eq!(result["name"], "覆盖层");
        let index = library.index();
        assert!(index.bindings["wol/A"][0].enabled);
        assert!(!index.bindings.contains_key("wol/B"));
        args["patchId"] = result["id"].clone();
        args["enabled"] = json!(false);
        args["priority"] = json!(532);
        run("configure_patch", &args).unwrap();
        args["changes"] = json!({"name":"新名称"});
        run("update_patch", &args).unwrap();
        args["variant"] = json!("B");
        run("bind_patch", &args).unwrap();
        assert!(run("delete_patch", &args).is_err());
        run("unbind_patch", &args).unwrap();
        let index = library.index();
        assert!(!index.bindings["wol/A"][0].enabled);
        assert_eq!(index.bindings["wol/A"][0].priority, 532);
        assert_eq!(index.patches.values().next().unwrap().name, "新名称");
        assert!(index.bindings.get("wol/B").is_none_or(Vec::is_empty));
    }
}
