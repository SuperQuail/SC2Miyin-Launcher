//! 历史条目的清理与回收：删除记录、整组移除、目录校验与共享内容垃圾回收。

use super::*;

pub(crate) fn validate_tree(root: &Path) -> Result<()> {
    for item in walkdir::WalkDir::new(root).follow_links(false) {
        let item = item.map_err(|e| invalid(format!("读取版本目录失败：{e}")))?;
        paths::metadata(item.path())?.ok_or_else(|| invalid("版本文件已变化，请刷新后重试。"))?;
    }
    Ok(())
}
pub(crate) fn clean_record(entry: &Path) -> std::io::Result<()> {
    for name in ["variant.json", MANIFEST] {
        match fs::remove_file(entry.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    fs::remove_dir(entry)
}
pub(super) fn collect_garbage_at(parent: &Path) -> Result<()> {
    let blobs = parent.join(BLOBS);
    if paths::metadata(&blobs)?.is_none() {
        return Ok(());
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for item in fs::read_dir(parent)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.starts_with("v-") {
            continue;
        }
        let entry = parent.join(&name);
        match read_manifest(&entry) {
            Ok(Some(Manifest::Delta(delta))) => {
                used.extend(delta.restore.into_iter().map(|file| file.sha256));
            }
            Ok(Some(Manifest::Snapshot(snapshot))) => {
                used.extend(snapshot.files.into_iter().map(|file| file.sha256));
            }
            _ => {}
        }
    }
    for bucket in fs::read_dir(&blobs)? {
        let bucket = bucket?;
        if !bucket.file_type()?.is_dir() {
            continue;
        }
        let prefix = bucket.file_name().to_string_lossy().into_owned();
        for item in fs::read_dir(bucket.path())? {
            let item = item?;
            let hash = format!("{prefix}{}", item.file_name().to_string_lossy());
            if !used.contains(&hash) {
                fs::remove_file(item.path())?;
            }
        }
        if fs::read_dir(bucket.path())?.next().is_none() {
            fs::remove_dir(bucket.path())?;
        }
    }
    if fs::read_dir(&blobs)?.next().is_none() {
        fs::remove_dir(&blobs)?;
    }
    Ok(())
}
/// 删除不再被任何历史版本引用的共享内容，并清理空目录。
pub(crate) fn collect_garbage(library: &Library, slot: &str, variant_id: &str) -> Result<()> {
    let parent = directory(library, slot, variant_id, "version-history")?;
    collect_garbage_at(&parent)
}
pub(crate) fn remove_one(
    library: &Library,
    slot: &str,
    variant_id: &str,
    id: &str,
) -> Result<Vec<String>> {
    let parent = directory(library, slot, variant_id, "version-history")?;
    let entry = record(&parent, id)?;
    let mut warnings = retire(library, &[entry], || Ok(()))?;
    if let Err(error) = collect_garbage(library, slot, variant_id) {
        warnings.push(format!("共享历史内容清理失败：{error}"));
    }
    Ok(warnings)
}
pub(in crate::library::store) fn remove_all(
    library: &Library,
    slot: &str,
    id: &str,
    save: impl FnOnce() -> Result<()>,
) -> Result<Vec<String>> {
    retire(
        library,
        &[
            directory(library, slot, id, "campaigns")?,
            directory(library, slot, id, "version-history")?,
            directory(library, slot, id, "version-backups")?,
        ],
        save,
    )
}
// 将整组目录撤到同卷暂存区，索引写入失败时仍可原样放回。
fn retire(
    library: &Library,
    dirs: &[PathBuf],
    save: impl FnOnce() -> Result<()>,
) -> Result<Vec<String>> {
    let mut trash = tempfile::Builder::new()
        .prefix(".removed-versions-")
        .tempdir_in(library.root())?;
    let mut moves = Vec::new();
    for (i, dir) in dirs.iter().enumerate() {
        if dir.try_exists()? {
            validate_tree(dir)?;
            moves.push((dir, trash.path().join(i.to_string())));
        }
    }
    trash.disable_cleanup(true);
    let mut moved = 0;
    let result = (|| -> Result<()> {
        for (from, to) in &moves {
            crate::platform::rename_locked_or_retry(from, to)?;
            moved += 1;
        }
        save()
    })();
    if let Err(error) = result {
        for (original, parked) in moves[..moved].iter().rev() {
            if let Err(again) = crate::platform::rename_locked_or_retry(parked, original) {
                return Err(Error::ManifestMismatch(format!(
                    "删除失败（{error}），恢复失败（{again}）。请保留并检查 {}",
                    trash.path().display()
                )));
            }
        }
        trash.disable_cleanup(false);
        return Err(error);
    }
    let path = trash.path().to_path_buf();
    trash.disable_cleanup(false);
    match trash.close() {
        Ok(()) => Ok(Vec::new()),
        Err(error) => Ok(vec![format!(
            "已移出战役库，部分文件仍被占用。请先关闭可能占用这些文件的程序（星际争霸 II 游戏、战役自带的独立外置启动器），待其完全退出后清理 {}（{error}）",
            path.display()
        )]),
    }
}
