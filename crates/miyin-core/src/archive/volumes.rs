//! Resolve a local volume family before handing its entry point to 7-Zip.
use crate::error::{Error, Result};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File},
    hash::{Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    Number,
    Part,
    Zip,
    Rar,
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Family {
    base: String,
    kind: Kind,
    width: usize,
}

fn parse(name: &str) -> Option<(Family, u32)> {
    let name = name.to_ascii_lowercase();
    let (base, kind, digits) = if let Some((base, num)) = name
        .strip_suffix(".rar")
        .and_then(|s| s.rsplit_once(".part"))
    {
        (base, Kind::Part, num)
    } else {
        let (base, ext) = name.rsplit_once('.')?;
        match ext {
            "zip" => (base, Kind::Zip, "00"),
            "rar" => (base, Kind::Rar, "00"),
            _ if ext.starts_with('z') && ext.len() >= 3 => (base, Kind::Zip, &ext[1..]),
            _ if ext.starts_with('r') && ext.len() >= 3 => (base, Kind::Rar, &ext[1..]),
            _ if (base.ends_with(".7z") || base.ends_with(".zip")) && ext.len() >= 3 => {
                (base, Kind::Number, ext)
            }
            _ => return None,
        }
    };
    if base.is_empty() || digits.len() > 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut n = digits.parse::<u32>().ok()?;
    if kind == Kind::Rar && !name.ends_with(".rar") {
        n += 1;
    }
    if n == 0 && !name.ends_with(".zip") && !(kind == Kind::Rar && name.ends_with(".rar")) {
        return None;
    }
    let width = match kind {
        Kind::Part | Kind::Number => digits.len(),
        _ => 2,
    };
    Some((
        Family {
            base: base.into(),
            kind,
            width,
        },
        n,
    ))
}

impl Family {
    fn name(&self, n: u32) -> String {
        let base = &self.base;
        let w = self.width;
        match self.kind {
            Kind::Number => format!("{base}.{n:0w$}"),
            Kind::Part => format!("{base}.part{n:0w$}.rar"),
            Kind::Zip if n == 0 => format!("{base}.zip"),
            Kind::Zip => format!("{base}.z{n:02}"),
            Kind::Rar if n == 0 => format!("{base}.rar"),
            Kind::Rar => format!("{base}.r{:02}", n - 1),
        }
    }
    fn first(&self) -> u32 {
        u32::from(matches!(self.kind, Kind::Number | Kind::Part))
    }
}

// Ordinary archives may coexist with similarly named volumes.
fn standalone(path: &Path, kind: Kind) -> bool {
    let mut buf = [0; 32];
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    if file.read_exact(&mut buf).is_err() {
        return false;
    }
    match kind {
        Kind::Zip => buf.starts_with(b"PK\x03\x04"),
        Kind::Part | Kind::Rar if buf.starts_with(b"Rar!\x1a\x07\x00") => buf[10] & 1 == 0,
        Kind::Part | Kind::Rar if buf.starts_with(b"Rar!\x1a\x07\x01\x00") => {
            // RAR5 main block: skip size, type, block flags and optional extra area size.
            let mut pos = 12;
            let mut vint = || {
                let first = *buf.get(pos)?;
                while *buf.get(pos)? & 128 != 0 {
                    pos += 1
                }
                pos += 1;
                Some(first)
            };
            let flags = (|| {
                vint()?;
                if vint()? != 1 {
                    return None;
                }
                if vint()? & 1 != 0 {
                    vint()?;
                }
                vint()
            })();
            flags.is_some_and(|f| f & 1 == 0)
        }
        _ => false,
    }
}

#[derive(serde::Serialize, Debug)]
pub struct Group {
    pub path: PathBuf,
    pub count: usize,
    pub bytes: u64,
    pub stamp: String,
    pub error: Option<String>,
    #[serde(skip)]
    files: Vec<PathBuf>,
}

fn single(path: &Path) -> Group {
    Group {
        path: path.into(),
        count: 0,
        bytes: 0,
        stamp: String::new(),
        error: None,
        files: vec![],
    }
}

fn resolve(path: &Path) -> Group {
    let Some((mut family, index)) = path.file_name().and_then(|s| s.to_str()).and_then(parse)
    else {
        return single(path);
    };
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
        let mut group = single(path);
        group.error = Some("请选择实际压缩包，分卷不能使用链接。".into());
        return group;
    }
    if path.is_dir() || (index == 0 || family.kind == Kind::Part) && standalone(path, family.kind) {
        return single(path);
    }
    if matches!(family.kind, Kind::Part | Kind::Number) && index >= 10 {
        for w in 1..family.width {
            let mut other = family.clone();
            other.width = w;
            if dir.join(other.name(1)).exists() && !dir.join(family.name(1)).exists() {
                family = other;
                break;
            }
        }
    }
    let first = family.first();
    let mut display = family.clone();
    if let Some(base) = path
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.get(..family.base.len()))
    {
        display.base = base.into();
    }
    let mut group = single(&dir.join(display.name(first)));
    let mut parts = BTreeMap::new();
    let mut stamp = std::collections::hash_map::DefaultHasher::new();
    let Ok(entries) = fs::read_dir(dir) else {
        group.error = Some("无法读取分卷所在目录".into());
        return group;
    };
    for item in entries.flatten() {
        let name = item.file_name().to_string_lossy().to_ascii_lowercase();
        let Some((other, n)) = parse(&name) else {
            continue;
        };
        if other.base != family.base || other.kind != family.kind || family.name(n) != name {
            continue;
        }
        let p = item.path();
        let Ok(meta) = p.symlink_metadata() else {
            continue;
        };
        if !meta.is_file() || crate::safety::ensure_within(dir, &p).is_err() {
            group.error = Some(format!("分卷不是目录内的普通文件：{name}"));
            continue;
        }
        if (n == 0 || family.kind == Kind::Part) && standalone(&p, family.kind) {
            continue;
        }
        if meta.len() == 0 {
            group.error = Some(format!("分卷为空，请等待下载完成：{name}"))
        }
        if n == first {
            group.path = p.clone()
        }
        group.bytes += meta.len();
        parts.insert(
            n,
            (p, meta.len(), meta.modified().ok(), meta.created().ok()),
        );
    }
    if index == 0
        && parts.len() == 1
        && parts.contains_key(&0)
        && group.error.is_none()
        && !dir.join(family.name(1)).exists()
    {
        return single(path);
    }
    let mut missing = vec![];
    let mut next = first;
    for (n, data) in parts {
        while next < n && missing.len() < 8 {
            missing.push(display.name(next));
            next += 1
        }
        next = n + 1;
        data.hash(&mut stamp);
        group.files.push(data.0);
    }
    group.count = group.files.len();
    group.stamp = stamp.finish().to_string();
    if group.count == 0 && group.error.is_none() {
        missing.push(display.name(first))
    }
    if group.error.is_none() && !missing.is_empty() {
        group.error = Some(format!("缺少分卷：{}", missing.join("、")))
    }
    group
}

pub fn groups(paths: Vec<PathBuf>) -> Vec<Group> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in paths {
        if seen.contains(&path) {
            continue;
        }
        let group = resolve(&path);
        if !group.stamp.is_empty() && !seen.insert(group.path.clone()) {
            continue;
        }
        seen.extend(group.files.iter().cloned());
        out.push(group);
    }
    out
}

pub(crate) fn lock(path: &Path) -> Result<Vec<File>> {
    let group = resolve(path);
    if let Some(msg) = group.error {
        return Err(Error::PackageRejected(msg));
    }
    group
        .files
        .iter()
        .map(|p| {
            let mut opts = File::options();
            opts.read(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                opts.share_mode(1);
            }
            opts.open(p).map_err(|_| {
                Error::PackageRejected(format!("分卷正在下载、被占用或已移走：{}", p.display()))
            })
        })
        .collect()
}

pub(crate) fn numbered_entry(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .and_then(parse)
        .is_some_and(|(f, n)| f.kind == Kind::Number && n == 1)
}

pub(crate) fn split_zip(path: &Path) -> bool {
    let Some((family, index)) = path.file_name().and_then(|s| s.to_str()).and_then(parse) else {
        return false;
    };
    (family.kind == Kind::Zip
        && index == 0
        && !standalone(path, Kind::Zip)
        && path.with_file_name(family.name(1)).is_file())
        || (family.kind == Kind::Number && family.base.ends_with(".zip"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaps_empty_parts_and_mixed_selection() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name| dir.path().join(name);
        let a = path("a.zip.001");
        let b = path("a.zip.002");
        let c = path("a.zip.003");
        let other = path("other.zip");
        fs::write(&a, b"head").unwrap();
        fs::write(&c, b"end").unwrap();
        fs::write(&other, b"single").unwrap();
        assert!(resolve(&c).error.unwrap().contains("a.zip.002"));
        fs::write(&b, b"").unwrap();
        assert!(lock(&a).is_err());
        fs::write(&b, b"mid").unwrap();
        let result = groups(vec![c.clone(), other.clone(), a.clone(), b.clone(), c]);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].path, a);
        assert_eq!(result[0].bytes, 10);
        assert_eq!(result[1].path, other);
        assert!(result[0].error.is_none());
        fs::write(&b, b"changed").unwrap();
        assert_ne!(result[0].stamp, resolve(&a).stamp);
    }

    #[test]
    fn families() {
        let d = tempfile::tempdir().unwrap();
        for (first, last) in [
            ("a.7z.001", "a.7z.002"),
            ("b.zip.001", "b.zip.002"),
            ("c.part01.rar", "c.part02.rar"),
            ("short.part1.rar", "short.part2.rar"),
            ("d.zip", "d.z01"),
            ("e.rar", "e.r00"),
        ] {
            let a = d.path().join(first);
            let b = d.path().join(last);
            fs::write(&b, b"b").unwrap();
            assert!(resolve(&b).error.unwrap().contains(first));
            fs::write(&a, b"a").unwrap();
            let g = groups(vec![b, a.clone()]);
            assert_eq!(g.len(), 1);
            assert_eq!(g[0].path, a);
            assert_eq!(g[0].count, 2);
        }
        assert!(parse("other.001").is_none());
    }
}
