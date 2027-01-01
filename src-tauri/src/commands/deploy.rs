//! 部署冲突检查与清空游戏目录 Maps / Mods 的命令层。

use tauri::State;

use miyin_core::library;

use crate::{AppState, require_installation};

/// 部署前的快速冲突检查：目标路径被其他已启用 Mod 占用，或已有未托管文件。
///
/// **只读**，只比较路径与文件是否存在，不读取包内文件内容。
#[tauri::command(async)]
pub(crate) fn deployment_conflicts(
    slot: String,
    variant_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<miyin_core::library::DeployConflict>, String> {
    let installation = require_installation(&state)?;
    library::deployment_conflicts(&state.library, &installation, &slot, &variant_id)
        .map_err(|error| error.to_string())
}

/// 停用与本次部署目标冲突的已启用 Mod（只撤下其文件，不删除 Mod 内容）。
#[tauri::command(async)]
pub(crate) fn disable_deploy_conflicts(
    slot: String,
    variant_id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let installation = require_installation(&state)?;
    state.companion.stop_all(&app);
    crate::commands::progress::begin_indeterminate(&app);
    let report = crate::commands::progress::emitter(app.clone());
    let result = miyin_core::progress::with_reporter(report, || {
        library::disable_conflicting_mods(
            &state.library,
            &installation,
            &slot,
            &variant_id,
            &mut crate::platform::AskOnBusy,
        )
    });
    match result {
        Ok(warnings) => {
            crate::commands::progress::finish(&app);
            Ok(warnings)
        }
        Err(error) => Err(error.to_string()),
    }
}

/// 清空游戏目录的 `Maps` 与 `Mods` 文件夹：`mode` 为 `recycle` 移入回收站，`delete` 直接删除。
#[tauri::command(async)]
pub(crate) fn clear_maps_and_mods(
    mode: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let installation = require_installation(&state)?;
    let mode = library::ClearMode::parse(&mode).map_err(|error| error.to_string())?;
    state.companion.stop_all(&app);
    crate::commands::progress::begin_indeterminate(&app);
    let report = crate::commands::progress::emitter(app.clone());
    let result = miyin_core::progress::with_reporter(report, || {
        library::clear_maps_and_mods(&state.library, &installation, mode)
    });
    match result {
        Ok(warnings) => {
            crate::commands::progress::finish(&app);
            Ok(warnings)
        }
        Err(error) => Err(error.to_string()),
    }
}
