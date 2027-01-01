//! 玩家增量补丁与版本备份的命令适配层。

use std::path::Path;

use miyin_core::library::{Library, incremental_patch as patch};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

#[derive(Serialize)]
pub(crate) struct ImportTargets {
    #[serde(flatten)]
    package: patch::PatchPackage,
    targets: Vec<patch::PatchTarget>,
}

/// 仅识别增量补丁。返回空时调用方继续常规包预检流程。
#[tauri::command(async)]
pub(crate) fn inspect_incremental_patch(
    path: String,
    state: State<'_, AppState>,
) -> Result<Option<ImportTargets>, String> {
    patch::targets(&state.library, Path::new(&path))
        .map(|found| found.map(|(package, targets)| ImportTargets { package, targets }))
        .map_err(|error| error.to_string())
}

#[derive(Serialize)]
pub(crate) struct ImportPreview {
    from_version: String,
    to_version: String,
    write_count: usize,
    delete_count: usize,
    backup_bytes: u64,
}

/// 计算从当前版本到指定目标版本的文件变更及备份体积。
#[tauri::command(async)]
pub(crate) fn preview_incremental_patch(
    path: String,
    slot: String,
    variant_id: String,
    target_version: String,
    state: State<'_, AppState>,
) -> Result<ImportPreview, String> {
    let preview = patch::preview(
        &state.library,
        Path::new(&path),
        &slot,
        &variant_id,
        Some(&target_version),
    )
    .map_err(|error| error.to_string())?;
    let delete_count = preview
        .entries
        .iter()
        .filter(|entry| entry.action == patch::PatchAction::Delete)
        .count();
    Ok(ImportPreview {
        from_version: preview.from_version,
        to_version: preview.target_version,
        write_count: preview.entries.len() - delete_count,
        delete_count,
        backup_bytes: preview.existing_bytes,
    })
}

/// 普通命令和管理员助手使用同一份已确认的预览参数。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConfirmedPatch {
    slot: String,
    variant_id: String,
    target_version: String,
    expected_from: String,
    expected_backup_bytes: u64,
    keep_backup: bool,
}

impl ConfirmedPatch {
    /// 按已确认的参数应用。基线版本或备份体积发生变化时，要求重新预览。
    pub(crate) fn apply(self, library: &Library, path: &Path) -> Result<(), String> {
        let choice = if self.keep_backup {
            patch::BackupChoice::Retain
        } else {
            patch::BackupChoice::Discard
        };
        patch::apply_checked(
            library,
            path,
            &self.slot,
            &self.variant_id,
            Some(&self.target_version),
            Some(choice),
            |preview| {
                if preview.from_version != self.expected_from
                    || preview.existing_bytes != self.expected_backup_bytes
                {
                    return Err(miyin_core::Error::PackageRejected(
                        "当前版本或备份体积已变化，请重新预览补丁。".into(),
                    ));
                }
                Ok(())
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }
}

/// 应用预览并更新库中的版本记录。
#[tauri::command(async)]
pub(crate) fn apply_incremental_patch(
    path: String,
    confirmed: ConfirmedPatch,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    crate::commands::progress::begin_indeterminate(&app);
    let report = crate::commands::progress::emitter(app.clone());
    let result = miyin_core::progress::with_reporter(report, || {
        confirmed.apply(&state.library, Path::new(&path))
    });
    match result {
        Ok(()) => {
            crate::commands::progress::finish(&app);
            Ok(())
        }
        Err(error) => Err(error),
    }
}

#[derive(Serialize)]
pub(crate) struct BackupRow {
    #[serde(flatten)]
    backup: patch::VersionBackup,
    slot: String,
    variant_id: String,
    variant_name: String,
    can_rollback: bool,
}

/// 查询单个改版或整个战役库的版本备份。
#[tauri::command(async)]
pub(crate) fn list_incremental_patch_backups(
    slot: Option<String>,
    variant_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<BackupRow>, String> {
    let mut rows = Vec::new();
    for (slug, entry) in state.library.index().slots {
        if slot.as_ref().is_some_and(|slot| slot != &slug) {
            continue;
        }
        for variant in entry.variants {
            if variant_id.as_ref().is_some_and(|id| id != &variant.id) {
                continue;
            }
            let backups = patch::list_backups(&state.library, &slug, &variant.id)
                .map_err(|error| error.to_string())?;
            rows.extend(backups.into_iter().map(|backup| BackupRow {
                can_rollback: variant.version.as_deref() == Some(backup.to_version.as_str()),
                slot: slug.clone(),
                variant_id: variant.id.clone(),
                variant_name: variant.name.clone(),
                backup,
            }));
        }
    }
    rows.sort_by_key(|item| std::cmp::Reverse(item.backup.created_at));
    Ok(rows)
}

/// 使用备份将改版恢复到更新前的状态。
#[tauri::command(async)]
pub(crate) fn rollback_incremental_patch(
    slot: String,
    variant_id: String,
    backup_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    patch::restore_for_installation(
        &state.library,
        Some(&crate::require_installation(&state)?),
        &slot,
        &variant_id,
        &backup_id,
    )
    .map_err(|error| error.to_string())
}

/// 删除一份保留的版本备份。
#[tauri::command(async)]
pub(crate) fn delete_incremental_patch_backup(
    slot: String,
    variant_id: String,
    backup_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    patch::delete_backup(&state.library, &slot, &variant_id, &backup_id)
        .map_err(|error| error.to_string())
}
