//! 目录版与 MPQ 版战役通过相同的包内路径查找。只读取所选版本，不访问游戏的活动副本。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use super::super::{
    group_of,
    mpq::{Archive, MAX_MEMBER},
    sources,
};
use super::catalog::{Catalog, includes, relative};

enum Files {
    Packed(Archive),
    Loose(HashMap<String, PathBuf>),
}

impl Files {
    fn open(path: &Path) -> Option<Self> {
        if path.is_file() {
            return Archive::open(path).ok().map(Self::Packed);
        }
        // 索引实际文件名，以兼容大小写敏感的卷。跳过指向包外的链接。
        let mut names = HashMap::new();
        for file in WalkDir::new(path).max_depth(12).into_iter().flatten() {
            if !file.file_type().is_file() {
                continue;
            }
            let name = file
                .path()
                .strip_prefix(path)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase();
            if name.ends_with(".xml") || super::texture_path(&name) {
                names.insert(name, file.into_path());
            }
        }
        Some(Self::Loose(names))
    }

    fn read(&mut self, path: &str) -> Option<Vec<u8>> {
        if !relative(path) {
            return None;
        }
        match self {
            Self::Packed(archive) => archive.read(&path.replace('/', "\\")).ok().flatten(),
            Self::Loose(names) => {
                let file = names.get(&path.to_ascii_lowercase())?;
                let meta = file.symlink_metadata().ok()?;
                if !meta.is_file() || meta.len() > MAX_MEMBER as u64 {
                    return None;
                }
                std::fs::read(file).ok()
            }
        }
    }
}

pub(super) struct Package {
    pub group: String,
    pub catalog: Catalog,
    files: Files,
}

impl Package {
    fn load(path: &Path, remaining: &mut usize) -> Option<Self> {
        let mut files = Files::open(path)?;
        let mut catalog = Catalog::default();
        let mut paths = vec![
            "GameData/ActorData.xml".into(),
            "GameData/ButtonData.xml".into(),
            "GameData/AbilData.xml".into(),
            "GameData/UnitData.xml".into(),
        ];
        if let Some(xml) = files.read("Base.SC2Data/GameData.xml") {
            *remaining = remaining.checked_sub(xml.len())?;
            paths.extend(includes(&xml));
        }
        for path in paths {
            if let Some(xml) = files.read(&format!("Base.SC2Data/{path}")) {
                *remaining = remaining.checked_sub(xml.len())?;
                catalog.extend(&xml);
            }
        }
        Some(Self {
            group: group_of(path),
            files,
            catalog,
        })
    }

    pub fn texture(&mut self, path: &str) -> Option<Vec<u8>> {
        self.files
            .read(path)
            .or_else(|| self.files.read(&format!("Base.SC2Assets/{path}")))
            .or_else(|| self.files.read(&format!("Base.SC2Data/{path}")))
    }
}

pub(super) fn load(root: &Path) -> Vec<Package> {
    let mut paths = WalkDir::new(root)
        .max_depth(13)
        .into_iter()
        .filter_entry(|item| {
            item.depth() == 0 || !sources::is_archive(item.path().parent().unwrap_or(root))
        })
        .flatten()
        .filter(|item| !item.file_type().is_symlink() && sources::is_archive(item.path()))
        .map(|item| item.into_path())
        .collect::<Vec<_>>();
    paths.sort_by_key(|p| sources::priority(p));
    if paths.is_empty() {
        paths.push(root.to_path_buf());
    }
    let mut remaining = sources::MAX_TOTAL;
    paths
        .iter()
        .take(256)
        .filter_map(|path| Package::load(path, &mut remaining))
        .collect()
}
