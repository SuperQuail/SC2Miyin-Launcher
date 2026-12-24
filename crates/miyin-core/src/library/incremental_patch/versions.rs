//! 从已核验的增量路由构建独立版本，写入与原目录完全分离。

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use super::{PatchEntry, PatchPreview, Variant, invalid, package, paths, plan, transaction};
use crate::error::Result;
use crate::library::PANEL_DATA_DIR;

pub(in crate::library) fn version_update(
    source: &Path,
    old: &Variant,
    root: &Path,
    target_version: Option<&str>,
    output: Option<(&Path, &mut Variant)>,
) -> Result<Option<PatchPreview>> {
    let Some(package) = package::open(source)? else {
        return Ok(None);
    };
    let route = plan(&package, old, root, target_version)?;
    if let Some((staged, next)) = output {
        // 先写补丁，校验聚合包所有中间步骤。不会写入稍后共享的未改动载荷。
        package.stage(route.route, staged)?;
        complete_tree(root, staged, &route.preview.entries)?;
        transaction::refresh(next, staged, &route.preview.entries)?;
        next.version = Some(route.preview.target_version.clone());
    }
    Ok(Some(route.preview))
}

pub(super) fn complete_tree(root: &Path, staged: &Path, entries: &[PatchEntry]) -> Result<()> {
    let changed: HashSet<_> = entries.iter().map(|e| e.path.as_str()).collect();
    let walker = walkdir::WalkDir::new(root)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_entry(|item| {
            item.depth() != 1 || !item.file_name().eq_ignore_ascii_case(PANEL_DATA_DIR)
        });
    for item in walker {
        let item = item.map_err(|e| invalid(format!("读取原版本失败：{e}")))?;
        let source = item.path();
        let relative = source
            .strip_prefix(root)
            .map_err(|_| invalid("原版本路径无效"))?;
        let key = relative
            .to_str()
            .ok_or_else(|| invalid("原版本文件名无效"))?
            .replace('\\', "/");
        paths::patch_target(&key)?;
        let info =
            paths::metadata(source)?.ok_or_else(|| invalid("原版本文件已变化，请重新预览。"))?;
        let dest = staged.join(relative);
        if info.is_dir() {
            fs::create_dir_all(dest)?;
        } else if !changed.contains(key.as_str()) {
            if dest.try_exists()? {
                return Err(invalid(format!("更新包路径冲突：{key}")));
            }
            // 仅复用未变的游戏载荷。面板、脚本与说明独立复制，文件系统不支持硬链接时也复制。
            if crate::campaign::package::payload_root(relative).is_none()
                || fs::hard_link(source, &dest).is_err()
            {
                fs::copy(source, dest)?;
            }
        }
    }
    Ok(())
}
