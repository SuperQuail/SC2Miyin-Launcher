//! 版本管理页的随包文本与游戏指令。
use miyin_core::library::{AuthorNote, GameCommands};
use tauri::State;

use crate::AppState;

/// 仅读取当前版本的说明，前端不能指定文件路径。
#[tauri::command(async)]
pub(crate) fn variant_author_notes(
    slot: String,
    variant_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<AuthorNote>, String> {
    state
        .library
        .variant_author_notes(&slot, &variant_id)
        .map_err(|error| error.to_string())
}

/// 在阻塞线程池读取当前版本和有效补丁，前端不能指定文件路径。
#[tauri::command(async)]
pub(crate) async fn variant_game_commands(
    slot: String,
    variant_id: String,
    refresh: bool,
    state: State<'_, AppState>,
) -> Result<GameCommands, String> {
    let library = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || {
        library.variant_game_commands(&slot, &variant_id, refresh)
    })
    .await
    .map_err(|_| "游戏指令读取中断，请重新扫描。".to_string())?
    .map_err(|error| error.to_string())
}
