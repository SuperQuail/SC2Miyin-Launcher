//! 导入时保留已经铺进游戏目录的启用状态。

use std::path::Path;

use serde::Serialize;

use crate::sc2::Installation;

use super::install::{AbortOnBusy, BusyDecision, Manifest, Owner};
use super::{ImportMode, Library, Variant, import_named_with_password};

/// 一次导入及其安装结果；覆盖已启用版本时会重新铺盘。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedVariant {
    /// 新建或覆盖后的版本记录。
    pub variant: Variant,
    /// 重新铺盘时产生的提示（例如占用文件被跳过）。
    pub warnings: Vec<String>,
}

/// 导入并在需要时恢复原启用状态。
///
/// 以导入前的安装清单为准：覆盖后沿用了同一个版本目录且该版本原本已铺盘时才重新激活。
/// 重命名导入、未安装版本或原本未启用的版本都不改变游戏目录。
// 参数布局与现有导入 API 一致，另加安装环境与占用文件策略。
#[allow(clippy::too_many_arguments)]
pub fn import_for_installation_with(
    library: &Library,
    installation: &Installation,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
    password: Option<&str>,
    name: Option<&str>,
    decision: &mut dyn BusyDecision,
) -> crate::Result<ImportedVariant> {
    let installed_before: Vec<String> = Manifest::load_migrating(library.root(), installation)
        .files
        .iter()
        .filter_map(|item| match &item.owner {
            Owner::Campaign { slot, variant } if slot == slot_slug => Some(variant.clone()),
            _ => None,
        })
        .collect();

    let variant = import_named_with_password(library, package, slot_slug, mode, password, name)?;
    let warnings = if installed_before.contains(&variant.id) {
        super::activation::activate_with(
            library,
            installation,
            slot_slug,
            Some(&variant.id),
            decision,
        )?
    } else {
        Vec::new()
    };
    // 库里写完、原来装着的也重新铺好了，才是真正可用 —— 100% 在这里报。
    crate::progress::finish();
    Ok(ImportedVariant { variant, warnings })
}

/// 使用默认的占用文件策略执行导入。
pub fn import_for_installation(
    library: &Library,
    installation: &Installation,
    package: &Path,
    slot_slug: &str,
    mode: ImportMode,
    password: Option<&str>,
    name: Option<&str>,
) -> crate::Result<ImportedVariant> {
    import_for_installation_with(
        library,
        installation,
        package,
        slot_slug,
        mode,
        password,
        name,
        &mut AbortOnBusy,
    )
}
