//! 热键档：列出、读取、按行写回。
//!
//! 写回前自动备份到数据根 `backup/hotkeys/<毫秒>/`；目标路径限定在
//! `Documents/StarCraft II/Accounts/*/Hotkeys` 与 `Documents/StarCraft II/Hotkeys` 内。

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::STANDARD};
use miyin_core::campaign_hotkeys::{self, art};
use miyin_core::hotkeys;
use miyin_core::library::activation;
use tauri::State;

use crate::AppState;

#[derive(Default)]
pub(crate) struct HotkeyAssets(Mutex<art::Assets>);

impl HotkeyAssets {
    fn load(
        &self,
        state: &State<'_, AppState>,
    ) -> Result<std::sync::MutexGuard<'_, art::Assets>, String> {
        let root = crate::require_installation(state)
            .ok()
            .map(|game| game.root);
        let mut assets = self.0.lock().map_err(crate::lock_error)?;
        assets.set_installation(root.as_deref());
        Ok(assets)
    }
}

/// 读取游戏自带的全局键。缺少游戏资源时由界面提供常用键。
#[tauri::command(async)]
pub(crate) fn hotkey_defaults(
    state: State<'_, AppState>,
    resources: State<'_, HotkeyAssets>,
) -> Result<Vec<art::GlobalKey>, String> {
    Ok(resources.load(&state)?.defaults().to_vec())
}

/// 仅允许请求当前库中某个版本或基础游戏的单位、按钮 ID。
#[tauri::command(async)]
pub(crate) fn hotkey_icons(
    state: State<'_, AppState>,
    resources: State<'_, HotkeyAssets>,
    items: Vec<art::IconRequest>,
    slot: Option<String>,
    variant_id: Option<String>,
) -> Result<Vec<Option<String>>, String> {
    if items.is_empty() || items.len() > 48 {
        return Err("每次可读取 1 到 48 个图标".into());
    }
    let root = match (slot, variant_id) {
        (Some(slot), Some(id)) => Some(campaign_root(&state, &slot, &id)?),
        (None, None) => None,
        _ => return Err("战役版本不完整".into()),
    };
    let images = resources.load(&state)?.icons(root.as_deref(), &items);
    Ok(images
        .into_iter()
        .map(|png| png.map(|data| format!("data:image/png;base64,{}", STANDARD.encode(data))))
        .collect())
}

/// 离开页面就释放游戏索引和战役包句柄。
#[tauri::command(async)]
pub(crate) fn release_hotkey_assets(resources: State<'_, HotkeyAssets>) -> Result<(), String> {
    *resources.0.lock().map_err(crate::lock_error)? = art::Assets::default();
    Ok(())
}

fn campaign_root(
    state: &State<'_, AppState>,
    slot: &str,
    variant_id: &str,
) -> Result<PathBuf, String> {
    let variant = state
        .library
        .variant(slot, variant_id)
        .ok_or_else(|| "未找到战役版本".to_string())?;
    let root = state.library.slot_dir(slot).join(&variant.id);
    if !root.is_dir() {
        return Err(format!("战役目录不存在：{}", root.display()));
    }
    Ok(root)
}

fn documents(state: &State<'_, AppState>) -> Result<PathBuf, String> {
    let installation = state
        .installation
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    installation
        .and_then(|installation| installation.documents_root)
        .ok_or_else(|| "未找到星际争霸 II 用户文档目录".to_string())
}

/// 列出所有账号与离线目录下的 `.SC2Hotkeys`。
#[tauri::command(async)]
pub(crate) fn list_hotkey_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<hotkeys::Profile>, String> {
    let documents = documents(&state)?;
    hotkeys::scan(&documents).map_err(|error| error.to_string())
}

/// 解析一个热键档，按文件顺序返回所有条目。
#[tauri::command(async)]
pub(crate) fn read_hotkey_profile(
    path: String,
    state: State<'_, AppState>,
) -> Result<Vec<hotkeys::Entry>, String> {
    let documents = documents(&state)?;
    let path = PathBuf::from(path);
    hotkeys::validate(&documents, &path).map_err(|error| error.to_string())?;
    let text = hotkeys::read(&path).map_err(|error| error.to_string())?;
    Ok(hotkeys::parse(&text))
}

/// 解析某个已安装战役自带的默认热键（`GameHotkeys.txt`）。
#[tauri::command(async)]
pub(crate) fn list_campaign_hotkeys(
    slot: String,
    variant_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<hotkeys::CampaignEntry>, String> {
    let root = campaign_root(&state, &slot, &variant_id)?;
    hotkeys::campaign_entries(&root).map_err(|error| error.to_string())
}

/// 按单位归组解析战役命令卡与默认键。
#[tauri::command(async)]
pub(crate) fn list_campaign_units(
    slot: String,
    variant_id: String,
    mode: Option<String>,
    state: State<'_, AppState>,
    resources: State<'_, HotkeyAssets>,
) -> Result<Vec<campaign_hotkeys::CampaignUnit>, String> {
    let root = campaign_root(&state, &slot, &variant_id)?;
    let cache = state.library.root().join("cache");
    let mut units = if mode.as_deref() == Some("refresh") {
        resources
            .0
            .lock()
            .map_err(crate::lock_error)?
            .clear_campaign();
        campaign_hotkeys::rebuild_campaign_units(&root, &cache)
    } else {
        campaign_hotkeys::campaign_units_cached(&root, &cache)
    }
    .map_err(|error| error.to_string())?;
    Ok(if mode.as_deref() == Some("preload") {
        Vec::new()
    } else {
        resources.load(&state)?.resolve_positions(&mut units);
        units
    })
}

/// 修改战役默认热键：只改 `Button/Hotkey/<按钮>` 行，写前逐个文件备份。
#[tauri::command(async)]
pub(crate) fn update_campaign_hotkeys(
    slot: String,
    variant_id: String,
    changes: Vec<hotkeys::CampaignEntry>,
    state: State<'_, AppState>,
) -> Result<Vec<hotkeys::CampaignEntry>, String> {
    let root = campaign_root(&state, &slot, &variant_id)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    let backup_root = state
        .library
        .root()
        .join("backup")
        .join("campaign-hotkeys")
        .join(stamp.to_string());
    let changed_files = hotkeys::campaign_apply(&root, &changes, &backup_root)
        .map_err(|error| error.to_string())?;

    // 战役正在游戏目录里启用时，把改动同步到那份副本，避免「保存了但游戏里没变」。
    let installation = state
        .installation
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    if let Some(installation) = installation {
        let active = activation::enabled_variants(&state.library, &installation)
            .iter()
            .any(|(enabled_slot, enabled_variant)| {
                enabled_slot == &slot && enabled_variant == &variant_id
            });
        if active {
            for file in &changed_files {
                let source = root.join(file);
                let target = installation.root.join(file);
                if !source.is_file() || !target.is_file() {
                    continue;
                }
                let backup = backup_root.join("game").join(file);
                if let Some(parent) = backup.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }
                std::fs::copy(&target, &backup).map_err(|error| error.to_string())?;
                std::fs::copy(&source, &target).map_err(|error| error.to_string())?;
            }
        }
    }

    hotkeys::campaign_entries(&root).map_err(|error| error.to_string())
}

/// 仅恢复所选热键档上次保存前的副本，恢复前另存当前版本。
#[tauri::command(async)]
pub(crate) fn restore_hotkey_profile(
    path: String,
    expected: Vec<hotkeys::Entry>,
    state: State<'_, AppState>,
) -> Result<Vec<hotkeys::Entry>, String> {
    let documents = documents(&state)?;
    let backup_root = state.library.root().join("backup").join("hotkeys");
    hotkeys::restore_last(&documents, &PathBuf::from(path), &expected, &backup_root)
        .map_err(|error| error.to_string())
}

/// 只改点名的条目；其余行原样保留，写前备份。
#[tauri::command(async)]
pub(crate) fn update_hotkey_profile(
    path: String,
    changes: Vec<hotkeys::Entry>,
    expected: Vec<hotkeys::Entry>,
    state: State<'_, AppState>,
) -> Result<Vec<hotkeys::Entry>, String> {
    let documents = documents(&state)?;
    let path = PathBuf::from(path);
    let backup_root = state.library.root().join("backup").join("hotkeys");
    hotkeys::update(&documents, &path, &expected, &changes, &backup_root)
        .map(|(entries, _)| entries)
        .map_err(|error| error.to_string())
}
