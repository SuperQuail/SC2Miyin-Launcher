//! 已安装战役的命令索引。命中时只核对文件清单，变化时复用未变文件的解析结果。

use super::{
    CampaignUnit, Kind, Units, assemble, buttons, group_of, layouts, read_strings, selection,
    sources,
};
use crate::error::{Error, Result};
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
    Keys(Vec<(String, String)>),
    Names(HashMap<String, String>, HashMap<String, String>),
    Buttons(Vec<(String, buttons::Button)>),
    Units(Units),
    Restricted(selection::Restrictions),
    Invalid(String),
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}

type Files = BTreeMap<PathBuf, Stamp>;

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

fn parse(root: &Path, path: &Path, remaining: &AtomicUsize) -> Result<Part> {
    let (sources, issue) = sources::read_file(root, path, false, remaining)?;
    let mut size = 0;
    let mut tables = Vec::new();
    for s in sources {
        size += s.len();
        let text = s.body();
        let table = match s.kind {
            Kind::Keys => Table::Keys(
                sources::entries(std::slice::from_ref(&s))
                    .into_iter()
                    .map(|r| (r.button, r.key))
                    .collect(),
            ),
            Kind::Strings => {
                let (units, buttons) = read_strings(std::slice::from_ref(&s));
                Table::Names(units, buttons)
            }
            Kind::Buttons => Table::Buttons(buttons::parse(text).unwrap_or_default()),
            Kind::Abilities => Table::Restricted(selection::Restrictions::parse(text)),
            Kind::Units => match layouts::parse(text, &group_of(&s.path), &s.path) {
                Ok(rows) => Table::Units(rows),
                Err(e) => Table::Invalid(e.to_string()),
            },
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
fn collect(root: &Path, files: &Files, previous: Option<Snapshot<Parts>>) -> Result<Parts> {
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
            result.push((path.clone(), parse(root, path, &remaining)?));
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

pub(super) fn load(root: &Path, cache: Option<&Path>, force: bool) -> Result<Vec<CampaignUnit>> {
    // 同一战役的后台预读与前台读取共用一次解析。目录版本随解析规则变化。
    static LOCKS: [Mutex<()>; 16] = [const { Mutex::new(()) }; 16];
    let id = Sha256::digest(root.as_os_str().as_encoded_bytes());
    let _lock = cache.map(|_| {
        LOCKS[usize::from(id[0]) % LOCKS.len()]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    });
    let index = cache.map(|base| {
        base.join("campaign-hotkeys-v3")
            .join(format!("{id:x}.json"))
    });
    let files = inventory(root)?;
    if !force
        && let Some(index) = index.as_deref()
        && let Some(snapshot) = read(index)
        && snapshot.files == files
    {
        return Ok(snapshot.data);
    }
    let pieces = index.as_ref().map(|p| p.with_extension("parts"));
    let old = pieces.as_deref().filter(|_| !force).and_then(read);
    let parts = collect(root, &files, old)?;
    let issue = parts.values().find_map(|p| p.issue.as_deref());
    if let Some(message) = issue
        && !parts
            .values()
            .flat_map(|p| &p.tables)
            .any(|(_, t)| matches!(t, Table::Units(_) | Table::Invalid(_)))
    {
        return Err(Error::Parse(message.to_string()));
    }
    // 临时读错的成员下次重试。缓存不可写或已损坏时，仍正常返回本轮的结果。
    let ready = issue.is_none();
    if let Some(file) = pieces.as_deref() {
        let _ = write(file, &files, &parts);
    }
    let mut tables: Vec<_> = parts.into_values().flat_map(|p| p.tables).collect();
    tables.sort_by_cached_key(|(p, _)| (sources::priority(p), p.clone()));
    let units = assemble(tables.into_iter().map(|(_, t)| t))?;
    if let Some(file) = index
        && ready
    {
        let _ = write(&file, &files, &units);
    }
    Ok(units)
}
