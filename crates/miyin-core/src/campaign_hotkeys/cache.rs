//! 已安装战役的命令索引。命中时只核对文件清单，变化时复用未变文件的解析结果。

use super::{
    CampaignUnit,
    art::Assets,
    catalog::{self, Node},
    dependencies, layouts,
    selection::Triggers,
    sources::{self, Kind},
};
use crate::error::{Error, Result};
use crate::library::compose::ComposedFile;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::SystemTime;

#[derive(Serialize, Deserialize)]
pub(super) enum Table {
    Keys(dependencies::Names, dependencies::Names),
    Names(HashMap<String, String>, HashMap<String, String>),
    Catalog(Vec<Node>),
    Extra(Vec<Node>),
    Document(Vec<String>),
    Header(Vec<String>),
    Includes(Vec<String>),
    Script(Triggers),
    Invalid(String),
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Stamp {
    source: PathBuf,
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

pub(super) type Files = BTreeMap<PathBuf, Stamp>;

#[derive(Serialize, Deserialize)]
struct Part {
    size: usize,
    tables: Vec<(PathBuf, Table)>,
    issue: Option<String>,
}

type Parts = BTreeMap<PathBuf, Part>;

#[derive(Serialize, Deserialize)]
struct Snapshot<T> {
    files: Files,
    data: T,
}

fn inventory(root: &Path) -> Result<Files> {
    if !root.is_dir() {
        return Err(Error::Parse(format!("战役目录不存在：{}", root.display())));
    }
    let files = Mutex::new(Ok(Files::new()));
    let record = |entry: std::result::Result<ignore::DirEntry, ignore::Error>| -> Result<()> {
        let map_error = |e: ignore::Error| Error::Parse(format!("读取战役目录失败：{e}"));
        let entry = entry.map_err(map_error)?;
        if !entry.file_type().is_some_and(|t| t.is_file()) || !sources::relevant(entry.path()) {
            return Ok(());
        }
        let info = entry.metadata().map_err(map_error)?;
        let path = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| Error::UnresolvablePath(entry.path().to_owned()))?;
        let stamp = Stamp {
            source: entry.path().to_owned(),
            length: info.len(),
            modified: info.modified()?,
            created: info.created().ok(),
        };
        if let Ok(map) = files.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            map.insert(path.to_owned(), stamp);
        }
        Ok(())
    };
    // 散装模组可有数百个小目录。保留隐藏目录，不能依据仓库忽略规则漏掉表。
    ignore::WalkBuilder::new(root)
        .standard_filters(false)
        .max_depth(Some(13))
        .threads(4)
        .build_parallel()
        .run(|| {
            Box::new(|entry| match record(entry) {
                Ok(()) => ignore::WalkState::Continue,
                Err(error) => {
                    *files.lock().unwrap_or_else(|e| e.into_inner()) = Err(error);
                    ignore::WalkState::Quit
                }
            })
        });
    files.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// 使用合成清单里的逻辑目标名。不能把磁盘目录名当作地图依赖名。
pub(super) fn composed(data: &Path, items: Vec<ComposedFile>) -> Result<Files> {
    let mut files = Files::new();
    let mut add = |path: PathBuf, file: PathBuf| -> Result<()> {
        if !sources::relevant(&path) {
            return Ok(());
        }
        let info = file.symlink_metadata()?;
        if !info.is_file() || crate::safety::is_link(&info) || !file.starts_with(data) {
            return Err(Error::UnresolvablePath(file));
        }
        files.insert(
            path,
            Stamp {
                source: file,
                length: info.len(),
                modified: info.modified()?,
                created: info.created().ok(),
            },
        );
        Ok(())
    };
    let canonical = data.canonicalize()?;
    for item in items {
        let target = Path::new(&item.target);
        if !sources::is_archive(target) {
            continue;
        }
        if !item.source.canonicalize()?.starts_with(&canonical)
            || item
                .source
                .components()
                .any(|p| p == std::path::Component::ParentDir)
        {
            return Err(Error::UnresolvablePath(item.source));
        }
        if let Some(tree) = item.tree {
            for member in tree.entries.into_values().filter(|m| !m.dir) {
                add(target.join(member.relative), member.source)?;
            }
        } else if item.expanded {
            for (relative, stamp) in inventory(&item.source)? {
                add(target.join(relative), stamp.source)?;
            }
        } else {
            add(target.to_owned(), item.source)?
        }
    }
    Ok(files)
}

fn parse(file: &Path, path: &Path, remaining: &AtomicUsize) -> Result<Part> {
    let (sources, issue) = sources::read_file(file, path, false, remaining)?;
    let mut size = 0;
    let mut tables = Vec::new();
    for s in sources {
        size += s.len();
        let text = s.body();
        let invalid = || Table::Invalid(format!("{} 的数据表格式错误", s.path.display()));
        let table = match s.kind {
            Kind::Keys => {
                let (keys, globals) = dependencies::keys(text);
                Table::Keys(keys, globals)
            }
            Kind::Strings => {
                let (units, buttons) = super::names(text);
                Table::Names(units, buttons)
            }
            Kind::Document => dependencies::dependencies(text)
                .map(Table::Document)
                .unwrap_or_else(invalid),
            Kind::Header => Table::Header(dependencies::header(text)),
            Kind::Script => Table::Script(Triggers::parse(text)),
            Kind::Includes => Table::Includes(super::art::includes(text.as_bytes())),
            Kind::Catalog => catalog::parse(text)
                .map(Table::Catalog)
                .unwrap_or_else(invalid),
            Kind::Extra => {
                if !text.contains("<Catalog") {
                    continue;
                }
                Table::Extra(catalog::parse(text).unwrap_or_default())
            }
        };
        tables.push((s.path, table));
    }
    Ok(Part {
        size,
        tables,
        issue,
    })
}

// 只分发实际变更的文件。解析并发，合并仍按原有的语言、模组和相对路径顺序。
fn collect(files: &Files, previous: Option<Snapshot<Parts>>) -> Result<Parts> {
    let remaining = AtomicUsize::new(sources::MAX_TOTAL);
    let mut parts = Parts::new();
    if let Some(snapshot) = previous {
        for (path, part) in snapshot.data {
            if files.contains_key(&path)
                && files.get(&path) == snapshot.files.get(&path)
                && part.issue.is_none()
            {
                sources::reserve(&remaining, part.size)?;
                parts.insert(path, part);
            }
        }
    }
    let pending: Vec<_> = files.keys().filter(|p| !parts.contains_key(*p)).collect();
    let next = AtomicUsize::new(0);
    let worker = || -> Result<Vec<_>> {
        let mut result = Vec::new();
        while let Some(&path) = pending.get(next.fetch_add(1, Ordering::Relaxed)) {
            result.push((path.clone(), parse(&files[path].source, path, &remaining)?));
        }
        Ok(result)
    };
    let count = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4)
        .min(pending.len());
    std::thread::scope(|scope| -> Result<()> {
        let mut handles = Vec::new();
        for _ in 1..count {
            if let Ok(handle) = std::thread::Builder::new().spawn_scoped(scope, worker) {
                handles.push(handle);
            }
        }
        parts.extend(worker()?);
        for handle in handles {
            parts.extend(
                handle
                    .join()
                    .map_err(|_| Error::Parse("读取命令卡的线程中断".into()))??,
            );
        }
        Ok(())
    })?;
    Ok(parts)
}

fn read<T: DeserializeOwned>(file: &Path) -> Option<Snapshot<T>> {
    let meta = file.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > sources::MAX_TOTAL as u64 {
        return None;
    }
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn write(file: &Path, files: &Files, data: &impl Serialize) -> Result<()> {
    let dir = file
        .parent()
        .ok_or_else(|| Error::UnresolvablePath(file.to_owned()))?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut writer = BufWriter::new(tmp.as_file_mut());
    #[derive(Serialize)]
    struct Borrowed<'a, T> {
        files: &'a Files,
        data: &'a T,
    }
    serde_json::to_writer(&mut writer, &Borrowed { files, data })?;
    writer.flush()?;
    drop(writer);
    tmp.persist(file).map_err(|e| Error::Io(e.error))?;
    Ok(())
}

pub(super) fn load(
    root: &Path,
    cache: Option<&Path>,
    force: bool,
    assets: Option<&Assets>,
    composed: Option<Files>,
) -> Result<Vec<CampaignUnit>> {
    // 同一战役的后台预读与前台读取共用一次解析。目录版本随解析规则变化。
    static LOCKS: [Mutex<()>; 16] = [const { Mutex::new(()) }; 16];
    let mut hash = Sha256::new();
    hash.update(root.as_os_str().as_encoded_bytes());
    if let Some(a) = assets {
        hash.update(a.fingerprint());
    }
    let id = hash.finalize();
    let _lock = cache.map(|_| {
        LOCKS[usize::from(id[0]) % LOCKS.len()]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    });
    let index = cache.map(|base| {
        base.join("campaign-hotkeys-v5")
            .join(format!("{id:x}.json"))
    });
    let files = match composed {
        Some(files) => files,
        None => inventory(root)?,
    };
    if !force
        && let Some(index) = index.as_deref()
        && let Some(snapshot) = read(index)
        && snapshot.files == files
    {
        return Ok(snapshot.data);
    }
    let pieces = index.as_ref().map(|p| p.with_extension("parts"));
    let old = pieces.as_deref().filter(|_| !force).and_then(read);
    let parts = collect(&files, old)?;
    let issue = parts.values().find_map(|p| p.issue.as_deref());
    if let Some(message) = issue
        && !parts
            .values()
            .flat_map(|p| &p.tables)
            .any(|(_, t)| matches!(t, Table::Catalog(_) | Table::Invalid(_)))
    {
        return Err(Error::Parse(message.to_string()));
    }
    // 临时读错的成员下次重试。缓存不可写或已损坏时，仍正常返回本轮的结果。
    let ready = issue.is_none();
    if let Some(file) = pieces.as_deref() {
        let _ = write(file, &files, &parts);
    }
    let mut tables = Vec::new();
    for (path, part) in parts {
        tables.extend(part.tables);
        if let Some(message) = part.issue {
            tables.push((path, Table::Invalid(message)))
        }
    }
    let packages = dependencies::packages(tables, assets.map_or("zhcn", Assets::locale))?;
    let contexts = dependencies::contexts(&packages, |p| assets.and_then(|a| a.package(p)));
    let units = layouts::assemble(contexts, assets.map_or(&[], Assets::defaults))?;
    if let Some(file) = index
        && ready
    {
        let _ = write(&file, &files, &units);
    }
    Ok(units)
}
