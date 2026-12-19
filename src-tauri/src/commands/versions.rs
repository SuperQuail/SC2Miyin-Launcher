//! 单张战役卡片的版本列表、预览与变更。

use crate::{AppState, require_installation};
use miyin_core::library::versions::{self, Action, Preview, Versions};
use std::path::Path;
use tauri::State;

/// 查询可切换的版本。
#[tauri::command(async)]
pub(crate) fn list_variant_versions(
    slot: String,
    variant_id: String,
    state: State<'_, AppState>,
) -> Result<Versions, String> {
    versions::list(&state.library, &slot, &variant_id).map_err(|e| e.to_string())
}

/// 核对更新包的身份和基线版本。
#[tauri::command(async)]
pub(crate) fn preview_variant_version(
    slot: String,
    variant_id: String,
    path: String,
    target_version: Option<String>,
    state: State<'_, AppState>,
) -> Result<Preview, String> {
    versions::preview_selected(
        &state.library,
        &slot,
        &variant_id,
        Path::new(&path),
        target_version.as_deref(),
    )
    .map_err(|e| e.to_string())
}

/// 停用、替换或删除当前版本时关闭它的控制面板。
#[tauri::command(async)]
pub(crate) fn manage_variant_version(
    slot: String,
    variant_id: String,
    expected: String,
    action: Action,
    path: Option<String>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let installation = require_installation(&state)?;
    if !matches!(action, Action::Delete { .. }) {
        state.companion.stop(&app, &slot, &variant_id);
    }
    versions::manage(
        &state.library,
        &installation,
        &slot,
        &variant_id,
        &expected,
        action,
        path.as_deref().map(Path::new),
    )
    .map_err(|e| e.to_string())
}
