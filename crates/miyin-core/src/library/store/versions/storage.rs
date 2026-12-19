//! 本地历史目录。元数据始终放在包目录外，切换只重命名，不复制整个版本。

use super::*;
use tempfile::TempDir;

fn directory(library: &Library, slot: &str, id: &str, kind: &str) -> Result<PathBuf> {
    require_slot(slot)?;
    paths::component(id)?;
    let root = paths::root(library.root())?;
    let relative = format!("{kind}/{slot}/{id}");
    paths::lookup(&root, &relative, true)?;
    Ok(root.join(relative))
}

pub(in crate::library::store) fn archive(
    library: &Library,
    slot: &str,
    old: &Variant,
) -> Result<TempDir> {
    patch::variant_root(library, slot, &old.id)?;
    let parent = directory(library, slot, &old.id, "version-history")?;
    fs::create_dir_all(&parent)?;
    let entry = tempfile::Builder::new().prefix("v-").tempdir_in(parent)?;
    let mut file = fs::File::create_new(entry.path().join("variant.json"))?;
    serde_json::to_writer(&mut file, old)?;
    file.sync_all()?;
    Ok(entry)
}

fn record(parent: &Path, id: &str) -> Result<PathBuf> {
    paths::component(id)?;
    if !id.starts_with("v-") || paths::lookup(parent, id, true)?.is_none() {
        return Err(invalid("历史版本不存在，请刷新后重试。"));
    }
    Ok(parent.join(id))
}

pub(super) fn load(
    library: &Library,
    slot: &str,
    variant_id: &str,
    id: &str,
) -> Result<(Variant, PathBuf)> {
    let parent = directory(library, slot, variant_id, "version-history")?;
    let entry = record(&parent, id)?;
    if paths::lookup(&entry, "variant.json", false)?.is_none()
        || paths::lookup(&entry, "files", true)?.is_none()
    {
        return Err(invalid("历史版本内容不完整，请检查战役库目录。"));
    }
    let saved: Variant = serde_json::from_slice(&fs::read(entry.join("variant.json"))?)?;
    if saved.id != variant_id {
        return Err(invalid("历史版本与所选 Mod 不符，请检查战役库目录。"));
    }
    for path in saved
        .payloads
        .iter()
        .map(|p| p.source.as_str())
        .chain(saved.doc.as_deref())
        .chain(saved.cover.as_deref())
        .chain(saved.main_map.as_deref())
    {
        paths::patch_target(&path.replace('\\', "/"))?;
    }
    Ok((saved, entry))
}

pub(super) fn history(library: &Library, slot: &str, id: &str) -> Result<Vec<VersionRow>> {
    let parent = directory(library, slot, id, "version-history")?;
    let mut rows = Vec::new();
    if parent.try_exists()? {
        for item in fs::read_dir(&parent)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with("v-") {
                let entry = record(&parent, &name)?;
                if paths::lookup(&entry, "files", true)?.is_none() {
                    continue;
                }
                let (variant, _) = load(library, slot, id, &name)?;
                rows.push(row(&variant, name));
            }
        }
    }
    rows.sort_by(|a, b| (b.imported_at, &b.id).cmp(&(a.imported_at, &a.id)));
    Ok(rows)
}

pub(super) fn validate_tree(root: &Path) -> Result<()> {
    for item in walkdir::WalkDir::new(root).follow_links(false) {
        let item = item.map_err(|e| invalid(format!("读取版本目录失败：{e}")))?;
        paths::metadata(item.path())?.ok_or_else(|| invalid("版本文件已变化，请刷新后重试。"))?;
    }
    Ok(())
}

pub(super) fn clean_record(entry: &Path) -> std::io::Result<()> {
    fs::remove_file(entry.join("variant.json"))?;
    fs::remove_dir(entry)
}

pub(super) fn remove_one(
    library: &Library,
    slot: &str,
    variant_id: &str,
    id: &str,
) -> Result<Vec<String>> {
    let parent = directory(library, slot, variant_id, "version-history")?;
    let entry = record(&parent, id)?;
    retire(library, &[entry], || Ok(()))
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
            eprintln!("[miyin] 移除版本目录 {}", from.display());
            fs::rename(from, to)?;
            moved += 1;
        }
        save()
    })();
    if let Err(error) = result {
        for (original, parked) in moves[..moved].iter().rev() {
            if let Err(again) = fs::rename(parked, original) {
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
            "已移出战役库，部分文件仍被占用。请解除占用后清理 {}（{error}）",
            path.display()
        )]),
    }
}
