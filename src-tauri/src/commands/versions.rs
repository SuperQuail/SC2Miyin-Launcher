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
    password: Option<String>,
    state: State<'_, AppState>,
) -> Result<Preview, String> {
    versions::preview_selected_with_password(
        &state.library,
        &slot,
        &variant_id,
        Path::new(&path),
        target_version.as_deref(),
        password.as_deref(),
    )
    .map_err(|e| match e {
        miyin_core::Error::PasswordRequired(_) => "VERSION_PASSWORD".into(),
        _ => e.to_string(),
    })
}

/// 停用、替换或删除当前版本时关闭它的控制面板。
#[tauri::command(async)]
pub(crate) fn manage_variant_version(
    slot: String,
    variant_id: String,
    expected: String,
    action: Action,
    path: Option<String>,
    password: Option<String>,
    app: tauri::AppHandle,
) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let state = app.state::<AppState>();
    let installation = require_installation(&state)?;
    if !matches!(action, Action::Delete { .. }) {
        state.companion.stop(&app, &slot, &variant_id);
    }
    let report = crate::commands::progress::emitter(app.clone());
    let result = miyin_core::progress::with_reporter(report, || {
        versions::manage_with_password(
            &state.library,
            &installation,
            &slot,
            &variant_id,
            &expected,
            action,
            (path.as_deref().map(Path::new), password.as_deref()),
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
