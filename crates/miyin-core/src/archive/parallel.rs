//! 战役 ZIP 和可独立解码的单卷 RAR 按文件分给内置 7-Zip。只写新建的暂存区。

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc;
use std::thread;

use super::{RawEntry, TempDir, checked_entries, extract_files, report_percent, zip_magic};
use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Zip,
    Rar,
    Rar5,
}

impl Format {
    /// 只信包头字段。固实包、分卷包和无法估计字典大小的 RAR5 保持整包解压。
    pub(super) fn from_header(listing: &str) -> Option<Self> {
        let header: HashMap<_, _> = listing
            .lines()
            .take_while(|line| *line != "----------")
            .filter_map(|line| line.split_once(" = "))
            .collect();
        let kind = *header.get("Type")?;
        if kind == "zip"
            && !header.contains_key("Volumes")
            && header.get("Multivolume") != Some(&"+")
        {
            return Some(Self::Zip);
        }
        if *header.get("Solid")? != "-"
            || *header.get("Multivolume")? != "-"
            || *header.get("Volumes")? != "1"
            || header.get("Encrypted").is_some_and(|v| *v != "-")
        {
            return None;
        }
        match kind {
            "Rar" => Some(Self::Rar),
            "Rar5" => {
                // 例如 v6:32M:m0:m3。每个解码进程都可能分配一份字典。
                let dict = header.get("Method")?.split(':').nth(1)?;
                let mib: u32 = dict.strip_suffix('M')?.parse().ok()?;
                (matches!(mib, 1..=32) && header.get("Encrypted") == Some(&"-"))
                    .then_some(Self::Rar5)
            }
            _ => None,
        }
    }

    pub(super) fn switch(self) -> &'static str {
        match self {
            Self::Zip => "-tzip",
            Self::Rar => "-tRar",
            Self::Rar5 => "-tRar5",
        }
    }

    pub(super) fn matches_file(self, path: &Path) -> Result<bool> {
        let ext = path.extension().unwrap_or_default();
        if !ext.eq_ignore_ascii_case("zip") && !ext.eq_ignore_ascii_case("rar") {
            return Ok(false);
        }
        let signature: &[u8] = match self {
            Self::Zip => return zip_magic(path),
            Self::Rar => b"Rar!\x1a\x07\x00",
            Self::Rar5 => b"Rar!\x1a\x07\x01\x00",
        };
        let mut bytes = [0; 8];
        let head = &mut bytes[..signature.len()];
        match fs::File::open(path)?.read_exact(head) {
            Ok(()) => Ok(head == signature),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
}

pub(crate) fn extract_campaign(
    archive: &Path,
    temp: &TempDir,
    password: Option<&str>,
) -> Result<Vec<RawEntry>> {
    let _guard = super::volumes::lock(archive)?;
    let (entries, format) = checked_entries(archive, password)?;
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    if password.is_none()
        && workers > 1
        && let Some(format) = format
        && format.matches_file(archive)?
        && let Some(groups) = batches(&entries, workers, format)
    {
        unpack(archive, temp.path(), &entries, groups, format)?;
    } else {
        extract_files(archive, temp.path(), password, None, report_percent)?;
    }
    Ok(entries)
}

/// 小包不值得多起进程。文件名无法原样写入清单、存在同名覆盖或文件与目录冲突时，
/// 保持原有顺序交给单个 7-Zip 处理。
fn batches(entries: &[RawEntry], workers: usize, format: Format) -> Option<Vec<String>> {
    let mut files: Vec<_> = entries.iter().filter(|entry| !entry.is_dir).collect();
    let bytes = files
        .iter()
        .try_fold(0u64, |sum, entry| sum.checked_add(entry.size))?;
    const MIB: u64 = 1024 * 1024;
    let min_files = if format == Format::Zip { 24 } else { 2 };
    if files.len() < min_files || (files.len() < 1024 && bytes < 32 * MIB) {
        return None;
    }
    // 少量地图不需要起满 8 个进程。每 32 MiB 或 128 份文件分一组。
    let by_size = bytes.div_ceil(32 * MIB).min(8) as usize;
    // RAR 解码器各有独立字典。单个文件占去大半内容时，余下的文件只需少量进程。
    let workers = if format != Format::Zip {
        let rest = bytes - files.iter().map(|entry| entry.size).max()?;
        workers
            .min(6)
            .min(1 + rest.div_ceil(32 * MIB).clamp(1, 5) as usize)
    } else {
        workers
    };
    let workers = workers
        .min(files.len())
        .min(by_size.max(files.len().div_ceil(128)).max(2));
    let mut names = HashMap::with_capacity(entries.len());
    for entry in entries {
        if entry.special || entry.encrypted || entry.name.starts_with('\u{feff}') {
            return None;
        }
        for part in entry.name.split('/') {
            if crate::campaign::sanitize::sanitize_dir_name(part)?.as_str() != part {
                return None;
            }
        }
        if names
            .insert(entry.name.to_lowercase(), entry.is_dir)
            .is_some()
        {
            return None;
        }
    }
    for name in names.keys() {
        if name
            .match_indices('/')
            .any(|(i, _)| names.get(&name[..i]) == Some(&false))
        {
            return None;
        }
    }

    // 大文件优先，每个小文件也算一份打开和落盘的开销。
    files.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.size));
    let mut groups = vec![String::new(); workers];
    let mut loads = vec![0u64; workers];
    for file in files {
        let (i, load) = loads
            .iter_mut()
            .enumerate()
            .min_by_key(|(_, load)| **load)?;
        *load = load.checked_add(file.size)?.checked_add(128 * 1024)?;
        groups[i].push_str(&file.name);
        groups[i].push('\n');
    }
    Some(groups)
}

fn unpack(
    archive: &Path,
    dest: &Path,
    entries: &[RawEntry],
    groups: Vec<String>,
    format: Format,
) -> Result<()> {
    // 清单放在解压目录之外，防止包内同名文件覆盖其它进程的清单。
    let lists = TempDir::new("archive-lists")?;
    for entry in entries.iter().filter(|entry| entry.is_dir) {
        fs::create_dir_all(dest.join(&entry.name))?;
    }
    let count = groups.len();
    thread::scope(|scope| -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let mut tasks = Vec::with_capacity(count);
        for (i, names) in groups.into_iter().enumerate() {
            let list = lists.path().join(format!("{i}.txt"));
            fs::write(&list, names)?;
            let sender = tx.clone();
            tasks.push(thread::Builder::new().spawn_scoped(scope, move || {
                extract_files(archive, dest, None, Some((format, &list)), |percent| {
                    let _ = sender.send((i, percent));
                })
            })?);
        }
        drop(tx);
        // 进度接收器属于发起导入的线程。等所有任务收尾并校验后才报解压完成。
        let mut progress = vec![0u8; count];
        let mut last = 0;
        for (i, percent) in rx {
            progress[i] = percent;
            let average = progress.iter().map(|p| usize::from(*p)).sum::<usize>() / count;
            if average > last && average < 100 {
                last = average;
                report_percent(average as u8);
            }
        }
        for task in tasks {
            task.join()
                .map_err(|_| Error::SevenZip("解压线程异常退出".into()))??;
        }
        Ok(())
    })?;
    verify(dest, entries)?;
    report_percent(100);
    Ok(())
}

/// 7-Zip 的筛选列表没有匹配到文件时也可能返回成功，提交前核对每一份文件。
fn verify(dest: &Path, entries: &[RawEntry]) -> Result<()> {
    let mut expected: HashMap<_, _> = entries
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| (e.name.as_str(), e.size))
        .collect();
    for item in walkdir::WalkDir::new(dest).min_depth(1) {
        let item = item.map_err(std::io::Error::from)?;
        if item.file_type().is_dir() {
            continue;
        }
        let name = item
            .path()
            .strip_prefix(dest)
            .map_err(std::io::Error::other)?
            .to_string_lossy()
            .replace('\\', "/");
        if !item.file_type().is_file()
            || expected.remove(name.as_str())
                != Some(item.metadata().map_err(std::io::Error::from)?.len())
        {
            return Err(Error::SevenZip(format!("解压结果与清单不符：{name}")));
        }
    }
    if let Some(name) = expected.keys().next() {
        return Err(Error::SevenZip(format!("解压后缺少文件：{name}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<RawEntry> {
        (0..32)
            .map(|i| RawEntry {
                name: format!("战役/第 {i} 关.SC2Map"),
                size: 10 * 1024 * 1024,
                is_dir: false,
                encrypted: false,
                special: false,
                unsafe_entry: false,
            })
            .collect()
    }

    #[test]
    fn only_single_non_solid_rar_volumes_with_known_memory_cost_are_split() {
        let rar = "Type = Rar\r\nSolid = -\r\nMultivolume = -\r\nVolumes = 1\r\n";
        let rar5 = format!(
            "{}Encrypted = -\nMethod = v6:32M:m3\n----------\nSolid = +\n",
            rar.replace("Rar", "Rar5")
        );
        assert_eq!(Format::from_header(rar), Some(Format::Rar));
        assert_eq!(Format::from_header(&rar5), Some(Format::Rar5));
        for (from, to) in [
            ("Solid = -", "Solid = +"),
            ("Multivolume = -", "Multivolume = +"),
            ("Volumes = 1", "Volumes = 2"),
            ("Volumes = 1", ""),
            ("Encrypted = -", "Encrypted = +"),
            ("Encrypted = -", ""),
            ("32M", "1G"),
            ("32M", "128M"),
            ("Rar5", "7z"),
        ] {
            assert_eq!(Format::from_header(&rar5.replace(from, to)), None, "{from}");
        }
    }

    #[test]
    fn format_must_agree_with_actual_signature_even_for_mislabeled_files() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("地图.rar");
        for (bytes, format) in [
            (b"Rar!\x1a\x07\x00".as_slice(), Format::Rar),
            (b"Rar!\x1a\x07\x01\x00".as_slice(), Format::Rar5),
            (b"PK\x03\x04".as_slice(), Format::Zip),
        ] {
            fs::write(&path, bytes).unwrap();
            for candidate in [Format::Zip, Format::Rar, Format::Rar5] {
                assert_eq!(candidate.matches_file(&path).unwrap(), format == candidate);
            }
        }
        fs::write(&path, b"MZ...Rar!\x1a\x07\x00").unwrap();
        assert!(!Format::Rar.matches_file(&path).unwrap());
    }

    #[test]
    fn rar_groups_never_include_empty_lists_or_dependent_entries() {
        let mut entries = files();
        entries.truncate(3);
        for entry in &mut entries {
            entry.size = 128 * 1024 * 1024;
        }
        for format in [Format::Rar, Format::Rar5] {
            let lists = batches(&entries, 8, format).unwrap();
            assert_eq!(lists.len(), 3);
            assert!(lists.iter().all(|group| group.lines().count() == 1));
            assert!(batches(&entries[..1], 8, format).is_none());
        }
        for field in [
            "Solid = +",
            "Split Before = +",
            "Split After = +",
            "Copy Link = target",
            "Alternate Stream = +",
            "Encrypted = +",
            "Hard Link = target",
        ] {
            let text = format!("----------\nPath = extra\nSize = 7\n{field}\n");
            let mut unsafe_entries = entries.clone();
            unsafe_entries.extend(crate::archive::parse_listing(&text));
            assert!(
                batches(&unsafe_entries, 8, Format::Rar5).is_none(),
                "{field}"
            );
        }
    }

    #[test]
    fn lists_are_disjoint_and_cover_each_name_once() {
        let entries = files();
        let lists = batches(&entries, 4, Format::Zip).unwrap();
        assert!(lists.iter().all(|list| list.lines().count() == 8));
        let mut names: Vec<_> = lists.iter().flat_map(|list| list.lines()).collect();
        let mut expected: Vec<_> = entries.iter().map(|file| file.name.as_str()).collect();
        names.sort_unstable();
        expected.sort_unstable();
        assert_eq!(names, expected);
    }

    #[test]
    fn scales_workers_for_medium_archives_and_many_small_files() {
        let mut entries = files();
        entries
            .iter_mut()
            .for_each(|item| item.size = 2 * 1024 * 1024);
        assert_eq!(batches(&entries, 8, Format::Zip).unwrap().len(), 2);
        entries.iter_mut().for_each(|item| item.size *= 2);
        assert_eq!(batches(&entries, 8, Format::Zip).unwrap().len(), 4);
        assert_eq!(batches(&entries, 2, Format::Zip).unwrap().len(), 2);
        let small: Vec<_> = (0..1024)
            .map(|i| RawEntry {
                name: format!("{i}.txt"),
                size: 1,
                ..entries[0].clone()
            })
            .collect();
        assert_eq!(batches(&small, 8, Format::Zip).unwrap().len(), 8);
    }

    #[test]
    fn avoids_parallel_writes_for_small_encrypted_special_or_ambiguous_entries() {
        let mut entries = files();
        assert!(batches(&entries[..10], 4, Format::Zip).is_none());
        entries[0].encrypted = true;
        assert!(batches(&entries, 4, Format::Zip).is_none());
        entries[0].encrypted = false;
        entries[0].special = true;
        assert!(batches(&entries, 4, Format::Zip).is_none());
        entries[0].special = false;
        for name in ["战役/第 1 关.sc2map", "战役", "../a", "a\nb", "a?b", "a."] {
            entries[0].name = name.to_owned();
            assert!(batches(&entries, 4, Format::Zip).is_none(), "{name:?}");
        }
        entries.iter_mut().for_each(|e| e.size = 100);
        entries[0].name = "小文件".to_owned();
        assert!(batches(&entries, 4, Format::Zip).is_none());
    }

    #[test]
    fn rejects_missing_extra_or_truncated_output() {
        let dir = tempfile::tempdir().unwrap();
        let mut entry = files().remove(0);
        entry.name = "清单".to_owned();
        entry.size = 3;
        let verify = || verify(dir.path(), std::slice::from_ref(&entry));
        assert!(verify().is_err());
        fs::write(dir.path().join("清单"), b"ab").unwrap();
        assert!(verify().is_err());
        fs::write(dir.path().join("清单"), b"abc").unwrap();
        verify().unwrap();
        fs::write(dir.path().join("额外文件"), b"d").unwrap();
        assert!(verify().is_err());
    }

    #[cfg(windows)]
    #[test]
    fn seven_zip_preserves_empty_dirs_names_and_progress_on_the_caller() {
        use crate::progress;
        use std::cell::RefCell;
        use std::rc::Rc;

        if crate::archive::bundled_for_tests().is_none() {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("source");
        fs::create_dir_all(src.join("空目录")).unwrap();
        fs::create_dir_all(src.join("战役")).unwrap();
        for i in 0..32 {
            fs::write(src.join(format!("战役/第 {i} 关.SC2Map")), [i as u8]).unwrap();
        }
        fs::write(src.join("metadata.txt"), b"version=1").unwrap();
        let zip = temp.path().join("测试包.zip");
        crate::archive::create_zip(&src, &zip).unwrap();
        let (entries, format) = checked_entries(&zip, None).unwrap();
        let mut plan = entries.clone();
        for entry in &mut plan {
            entry.size = 10 * 1024 * 1024;
        }
        let groups = batches(&plan, 4, Format::Zip).unwrap();
        let dest = temp.path().join("out");
        let received = Rc::new(RefCell::new(Vec::new()));
        let reports = received.clone();
        progress::with_reporter(
            move |update| reports.borrow_mut().push(update.percent.unwrap()),
            || unpack(&zip, &dest, &entries, groups, format.unwrap()),
        )
        .unwrap();
        assert!(dest.join("空目录").is_dir());
        for i in 0..32 {
            assert_eq!(
                fs::read(dest.join(format!("战役/第 {i} 关.SC2Map"))).unwrap(),
                [i as u8]
            );
        }
        let reports = received.borrow();
        assert_eq!(reports.last(), Some(&100));
        assert!(reports.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
