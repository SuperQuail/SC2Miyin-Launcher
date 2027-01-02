//! 管理员助手中的增量补丁操作。此处沿用助手的来源路径白名单。

use miyin_core::library::incremental_patch as patch;
use serde_json::Value;

use super::{Context, source, text};
use crate::commands::patch::incremental::ConfirmedPatch;

pub(super) fn run(op: &str, args: &Value, context: &Context) -> Result<Value, String> {
    match op {
        "apply_incremental_patch" => {
            let path = source(args, "path")?;
            let confirmed: ConfirmedPatch =
                serde_json::from_value(args.get("confirmed").cloned().unwrap_or(Value::Null))
                    .map_err(|error| format!("增量补丁确认参数无效：{error}"))?;
            confirmed.apply(&context.library, &path)?;
        }
        "rollback_incremental_patch" | "delete_incremental_patch_backup" => {
            let slot = text(args, "slot")?;
            let variant = text(args, "variantId")?;
            let backup = text(args, "backupId")?;
            if op == "rollback_incremental_patch" {
                patch::restore_for_installation(
                    &context.library,
                    Some(&context.installation),
                    &slot,
                    &variant,
                    &backup,
                )
            } else {
                patch::delete_backup(&context.library, &slot, &variant, &backup)
            }
            .map_err(|error| error.to_string())?;
        }
        _ => return Err(format!("未知操作：{op}")),
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::super::{OPS, known};

    #[test]
    fn whitelist_is_exactly_the_game_and_library_writes() {
        let expected = [
            "activate",
            "deactivate_all",
            "clear_maps_and_mods",
            "disable_deploy_conflicts",
            "import_package",
            "update_variant",
            "update_variant_from_package",
            "delete_variant",
            "manage_variant_version",
            "import_patch",
            "bind_patch",
            "unbind_patch",
            "configure_patch",
            "update_patch",
            "delete_patch",
            "apply_incremental_patch",
            "rollback_incremental_patch",
            "delete_incremental_patch_backup",
            "mods_import",
            "mods_edit",
            "mods_remove",
            "mods_set_enabled",
            "mods_sync",
            "merge_apply",
        ];
        assert_eq!(OPS, expected, "白名单必须与设计文档 §3 一字不差");

        // 这些留在 UI 进程：存档 / 导出 / config / network，以及只读的启动与合并查询
        for gone in [
            "saves_backup",
            "saves_restore",
            "saves_set_isolation",
            "saves_switch",
            "export_variant",
            "export_patch",
            "set_network_settings",
            "merge_status",
            "launch_game",
            "import_mod",
            "inspect_incremental_patch",
            "preview_incremental_patch",
            "list_incremental_patch_backups",
            "list_variant_versions",
            "preview_variant_version",
            "remove_mod",
        ] {
            assert!(!known(gone), "{gone} 不该由提权助手执行");
        }
    }
}
