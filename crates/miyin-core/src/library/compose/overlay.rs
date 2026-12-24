//! 展开地图和模组的逐文件合成。仅记录来源，安装时只复制各路径的胜出文件。
use super::{ComposedFile, Layer};
use crate::error::{Error, Result};
use crate::library::incremental_patch::paths;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct Member {
    pub(crate) relative: String,
    pub(crate) source: PathBuf,
    pub(crate) dir: bool,
    pub(crate) layer: Layer,
    bytes: u64,
}

impl Member {
    pub(super) fn preview(&self, root: &str) -> ComposedFile {
        ComposedFile {
            target: format!("{root}/{}", self.relative),
            source: self.source.clone(),
            expanded: false,
            layer: self.layer.clone(),
            tree: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Tree {
    pub(crate) entries: BTreeMap<String, Member>,
    pub(super) overridden: Vec<Member>,
}

impl Tree {
    fn add(&mut self, data: &Path, item: &ComposedFile) -> Result<()> {
        let source = &item.source;
        let name = source
            .strip_prefix(data)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| Error::UnresolvablePath(source.clone()))?
            .replace('\\', "/");
        if !item.expanded || paths::lookup(data, &name, true)?.is_none() {
            return Err(Error::PackageRejected(format!(
                "{} 需要展开目录 {}。请选择含该目录的 Mod，封装文件无法逐文件覆盖。",
                item.layer.label(),
                item.target
            )));
        }
        let mut files = 0;
        for entry in walkdir::WalkDir::new(source)
            .follow_root_links(false)
            .min_depth(1)
        {
            let entry = entry.map_err(std::io::Error::from)?;
            let path = entry.path();
            // Windows 目录枚举已经附带属性，沿用同一份元数据，避免逐个重开文件。
            let meta = entry.metadata().map_err(std::io::Error::from)?;
            if crate::safety::is_link(&meta) || (!meta.is_file() && !meta.is_dir()) {
                return Err(Error::PackageRejected(format!(
                    "补丁路径包含链接或特殊文件：{}",
                    path.display()
                )));
            }
            let raw = path
                .strip_prefix(source)
                .ok()
                .and_then(Path::to_str)
                .ok_or_else(|| Error::UnresolvablePath(path.to_owned()))?
                .replace('\\', "/");
            paths::patch_target(&raw)?;
            let key = raw.to_lowercase();
            let relative = if let Some(prev) = self.entries.get(&key) {
                if prev.dir != meta.is_dir() || prev.layer == item.layer {
                    return Err(Error::PackageRejected(format!(
                        "补丁路径重名或文件与目录冲突：{}/{}",
                        item.target, raw
                    )));
                }
                if prev.dir {
                    continue;
                }
                self.overridden.push(prev.clone());
                prev.relative.clone()
            } else if let Some((parent, file)) = raw.rsplit_once('/') {
                // 保留原目录大小写，新文件也放到同一目录。
                let parent = self
                    .entries
                    .get(&parent.to_lowercase())
                    .filter(|p| p.dir)
                    .ok_or_else(|| Error::UnresolvablePath(path.to_owned()))?;
                format!("{}/{file}", parent.relative)
            } else {
                raw
            };
            files += usize::from(meta.is_file());
            self.entries.insert(
                key,
                Member {
                    relative,
                    source: entry.into_path(),
                    dir: meta.is_dir(),
                    layer: item.layer.clone(),
                    bytes: meta.len(),
                },
            );
        }
        if files == 0 {
            return Err(Error::PackageRejected(format!(
                "目录 {} 中没有可用文件，请检查原版和补丁。",
                item.target
            )));
        }
        Ok(())
    }

    /// 没有挂载时，从同一棵树被覆盖的成员里取回原文件，无需再次扫描本体。
    pub(crate) fn sources<'a>(&'a self, base_only: Option<&Path>) -> BTreeMap<&'a str, &'a Path> {
        self.entries
            .values()
            .chain(self.overridden.iter().filter(|_| base_only.is_some()))
            .filter(|m| base_only.is_none_or(|root| m.source.starts_with(root)))
            .filter(|m| !m.dir)
            .map(|m| (m.relative.as_str(), m.source.as_path()))
            .collect()
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.entries
            .values()
            .filter(|m| !m.dir)
            .map(|m| m.bytes)
            .sum()
    }

    pub(crate) fn copy_to(&self, staged: &Path, mut created: impl FnMut(&Path)) -> Result<()> {
        std::fs::create_dir_all(staged)?;
        let mut files = Vec::new();
        for member in self.entries.values() {
            let relative = Path::new(&member.relative);
            let to = staged.join(relative);
            if member.dir {
                std::fs::create_dir_all(&to)?;
                created(relative);
            } else {
                files.push((member.source.clone(), to));
            }
        }
        for batch in files.chunks_mut(512) {
            crate::platform::copy_batch(batch)?;
        }
        Ok(())
    }
}

pub(super) fn apply(
    data: &Path,
    placed: &mut BTreeMap<String, ComposedFile>,
    mut incoming: BTreeMap<String, ComposedFile>,
) -> Result<()> {
    // 同一补丁的不同组件互不重叠。每一层完成后再处理下一优先级。
    let mut jobs: Vec<_> = placed
        .iter_mut()
        .filter_map(|(key, base)| incoming.remove(key).map(|item| (base, item)))
        .collect();
    if let Some(item) = incoming.values().next() {
        return Err(Error::PackageRejected(format!(
            "当前 Mod 未提供 {}，请检查目标 Mod 和模组挂载设置。",
            item.target
        )));
    }
    crate::platform::process_batch(&mut jobs, |(base, item)| {
        if base.tree.is_none() {
            let mut tree = Tree::default();
            tree.add(data, base)?;
            base.tree = Some(tree);
        }
        if let Some(tree) = &mut base.tree {
            tree.add(data, item)?;
        }
        Ok(())
    })
}
