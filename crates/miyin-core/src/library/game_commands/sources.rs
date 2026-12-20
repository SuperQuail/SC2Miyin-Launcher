//! 只检查合成清单中的载荷。目录和 MPQ 共享同一份脚本、语言表白名单。
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;

use super::{GameCommands, MAX_COMMANDS, galaxy, hints, paths};
use crate::campaign::metadata::decode_text;
use crate::campaign_hotkeys::mpq::{Archive, MAX_MEMBER};
use crate::library::compose::{ComposedFile, Layer};
use crate::library::{Library, PANEL_DATA_DIR};

const MAX_PACKAGES: usize = 256;
const MAX_SCRIPTS: usize = 64;
const MAX_ENTRIES: usize = 32768;
const MAX_TOTAL: usize = 128 << 20;
const TABLES: [&str; 3] = [
    "zhCN.SC2Data/LocalizedData/GameStrings.txt",
    "enUS.SC2Data/LocalizedData/GameStrings.txt",
    "Base.SC2Data/LocalizedData/GameStrings.txt",
];

#[derive(Serialize)]
struct Stamp(u64, SystemTime, Option<SystemTime>);

fn stamp(meta: &fs::Metadata) -> Option<Stamp> {
    Some(Stamp(
        meta.len(),
        meta.modified().ok()?,
        meta.created().ok(),
    ))
}

#[derive(Serialize)]
pub(super) struct Package {
    root: PathBuf,
    map: bool,
    archive: Option<Stamp>,
    members: BTreeMap<String, Stamp>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    selected: BTreeMap<String, (PathBuf, String)>,
}

fn script(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    if name == "mapscript.galaxy" {
        return true;
    }
    let Some(lib) = name
        .strip_prefix("lib")
        .and_then(|s| s.strip_suffix(".galaxy"))
    else {
        return false;
    };
    // Blizzard 公共库有自己的作弊窗口和调试聊天事件，随模组重新打包也不收录。
    !lib.is_empty()
        && !lib.ends_with("_h")
        && lib.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(
            lib,
            "ntve" | "camp" | "wolc" | "wcmi" | "wcui" | "lbty" | "swarm" | "void" | "voidlib"
        )
}

fn script_dir(path: &str) -> bool {
    matches!(
        path,
        "" | "base.sc2data" | "triggerlibs" | "base.sc2data/triggerlibs"
    )
}

// 根已经过版本/补丁校验。逐层拒绝链接、盘符、设备名与 ..，包括索引中手改的路径。
fn checked(root: &Path, relative: &str) -> Option<(PathBuf, fs::Metadata)> {
    let mut path = root.to_owned();
    let mut last = None;
    for part in relative.split('/') {
        paths::component(part).ok()?;
        if part.eq_ignore_ascii_case(PANEL_DATA_DIR) {
            return None;
        }
        path.push(part);
        last = paths::metadata(&path).ok()?;
        last.as_ref()?;
    }
    Some((path, last?))
}

fn package(
    lib: &Library,
    slot: &str,
    id: &str,
    root: &Path,
    file: ComposedFile,
) -> Option<Package> {
    let (base, safe) = match file.layer {
        Layer::Campaign => (lib.slot_dir(slot).join(id), root.to_owned()),
        Layer::Patch { id, .. } => {
            paths::component(&id).ok()?;
            let (safe, meta) = checked(lib.root(), &format!("patches/{id}"))?;
            if !meta.is_dir() {
                return None;
            }
            (lib.patch_dir(&id), safe)
        }
    };
    let relative = file
        .source
        .strip_prefix(&base)
        .ok()?
        .to_str()?
        .replace('\\', "/");
    let (root, meta) = checked(&safe, &relative)?;
    let ext = root.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "sc2map" | "sc2mod" | "sc2campaign")
        || file.expanded != meta.is_dir()
    {
        return None;
    }
    Some(Package {
        root,
        map: ext == "sc2map",
        archive: if meta.is_file() {
            Some(stamp(&meta)?)
        } else {
            None
        },
        members: BTreeMap::new(),
        selected: BTreeMap::new(),
    })
}

fn loose(pkg: &mut Package, left: &mut usize, partial: &mut bool) -> Option<()> {
    let mut dirs = vec![String::new()];
    while let Some(dir) = dirs.pop() {
        let folder = if dir.is_empty() {
            pkg.root.clone()
        } else {
            checked(&pkg.root, &dir)?.0
        };
        let scripts = script_dir(&dir.to_ascii_lowercase());
        for entry in fs::read_dir(folder).ok()? {
            *left = left.checked_sub(1)?;
            let entry = entry.ok()?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let relative = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            let lower = relative.to_ascii_lowercase();
            let folder = script_dir(&lower)
                || matches!(
                    lower.as_str(),
                    "zhcn.sc2data"
                        | "enus.sc2data"
                        | "zhcn.sc2data/localizeddata"
                        | "enus.sc2data/localizeddata"
                        | "base.sc2data/localizeddata"
                );
            if !(folder
                || (scripts && script(&name))
                || TABLES
                    .iter()
                    .any(|table| relative.eq_ignore_ascii_case(table)))
            {
                continue;
            }
            let meta = entry.metadata().ok()?;
            if crate::safety::is_link(&meta) || meta.is_dir() != folder {
                *partial = true;
            } else if folder {
                dirs.push(relative);
            } else if meta.is_file() {
                pkg.members.insert(relative, stamp(&meta)?);
            }
        }
    }
    Some(())
}

// 保留原来的脚本与语言表白名单，只替换每个文件的实际读取来源。
fn merged(
    lib: &Library,
    pkg: &mut Package,
    tree: super::compose::Tree,
    left: &mut usize,
) -> Option<()> {
    for member in tree.entries.into_values().filter(|m| !m.dir) {
        let path = member.relative;
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", &path));
        let allowed = script_dir(&dir.to_ascii_lowercase()) && script(name)
            || TABLES.iter().any(|table| path.eq_ignore_ascii_case(table));
        if !allowed {
            continue;
        }
        *left = left.checked_sub(1)?;
        let source = member
            .source
            .strip_prefix(lib.root())
            .ok()?
            .to_str()?
            .replace('\\', "/");
        let (_, meta) = checked(lib.root(), &source)?;
        pkg.members.insert(path.clone(), stamp(&meta)?);
        pkg.selected.insert(path, (lib.root().to_owned(), source));
    }
    Some(())
}

pub(super) fn inventory(
    lib: &Library,
    slot: &str,
    id: &str,
    root: &Path,
    mut files: Vec<ComposedFile>,
    partial: &mut bool,
) -> Vec<Package> {
    // 先处理模组公共指令，让大包的前几张地图不会耗尽所有预算。
    files.sort_by_key(|file| {
        file.source
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("sc2map"))
    });
    *partial |= files.len() > MAX_PACKAGES;
    let mut left = MAX_ENTRIES;
    let mut result = Vec::new();
    for mut file in files.into_iter().take(MAX_PACKAGES) {
        let tree = file.tree.take();
        if let Some(mut pkg) = package(lib, slot, id, root, file) {
            let scanned = match tree {
                Some(tree) => merged(lib, &mut pkg, tree, &mut left),
                None if pkg.archive.is_none() => loose(&mut pkg, &mut left, partial),
                None => Some(()),
            };
            *partial |= scanned.is_none();
            result.push(pkg);
        } else {
            *partial = true;
        }
    }
    result
}

struct Reader<'a> {
    pkg: &'a Package,
    archive: Option<Archive>,
    remaining: &'a mut usize,
    partial: &'a mut bool,
}

impl Reader<'_> {
    fn read(&mut self, name: &str) -> Option<String> {
        if *self.remaining == 0 {
            *self.partial = true;
            return None;
        }
        let data = if let Some(mpq) = self.archive.as_mut() {
            match mpq.read(&name.replace('/', "\\")) {
                Ok(data) => data?,
                Err(_) => {
                    *self.partial = true;
                    return None;
                }
            }
        } else {
            let (name, stamp) = self
                .pkg
                .members
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))?;
            let limit = MAX_MEMBER.min(*self.remaining);
            let mut data = Vec::new();
            let (root, source) = self
                .pkg
                .selected
                .get(name)
                .map_or((&self.pkg.root, name), |(root, source)| (root, source));
            if stamp.0 > limit as u64
                || !checked(root, source).is_some_and(|(path, meta)| {
                    meta.is_file()
                        && fs::File::open(path)
                            .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut data))
                            .is_ok()
                })
            {
                *self.partial = true;
                return None;
            }
            data
        };
        if data.len() > *self.remaining || data.len() > MAX_MEMBER {
            *self.remaining = 0;
            *self.partial = true;
            return None;
        }
        *self.remaining -= data.len();
        Some(decode_text(&data))
    }

    fn scripts(&mut self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        if self.archive.is_some() {
            names.insert("MapScript.galaxy".to_string());
            if let Some(list) = self.read("(listfile)") {
                for (i, line) in list.lines().enumerate() {
                    if i >= MAX_ENTRIES || names.len() >= MAX_SCRIPTS {
                        *self.partial = true;
                        break;
                    }
                    if line.len() > 320 {
                        continue;
                    }
                    let path = line.trim().replace('\\', "/");
                    let (dir, name) = path.rsplit_once('/').unwrap_or(("", &path));
                    if script_dir(&dir.to_ascii_lowercase())
                        && script(name)
                        && !path.eq_ignore_ascii_case("MapScript.galaxy")
                    {
                        names.insert(path);
                    }
                }
            } else {
                // 没有文件清单时仍能按固定名称读地图脚本，但无法枚举自定义库。
                *self.partial = true;
            }
        } else {
            for path in self
                .pkg
                .members
                .keys()
                .filter(|p| p.to_ascii_lowercase().ends_with(".galaxy"))
            {
                if names.len() == MAX_SCRIPTS {
                    *self.partial = true;
                    break;
                }
                names.insert(path.clone());
            }
        }
        names
    }
}

pub(super) fn scan(packages: Vec<Package>, mut partial: bool) -> GameCommands {
    let mut remaining = MAX_TOTAL;
    let mut commands = Vec::new();
    let mut help = hints::Help::default();
    for pkg in packages {
        if !matches!(paths::metadata(&pkg.root), Ok(Some(meta)) if meta.is_file() == pkg.archive.is_some())
        {
            partial = true;
            continue;
        }
        let archive = if pkg.archive.is_some() {
            let Ok(archive) = Archive::open(&pkg.root) else {
                partial = true;
                continue;
            };
            Some(archive)
        } else {
            None
        };
        let mut reader = Reader {
            pkg: &pkg,
            archive,
            remaining: &mut remaining,
            partial: &mut partial,
        };
        let mut tables = None;
        for name in reader.scripts() {
            let Some(code) = reader.read(&name) else {
                continue;
            };
            if !code.contains("TriggerAddEventChatMessage") {
                continue;
            }
            let texts = tables.get_or_insert_with(|| {
                TABLES
                    .iter()
                    .filter_map(|table| reader.read(table))
                    .collect::<Vec<_>>()
            });
            let scope = if pkg.map {
                hints::map_name(texts, &pkg.root)
            } else {
                String::new()
            };
            galaxy::parse(
                &code,
                &scope,
                texts,
                &mut help,
                &mut commands,
                reader.partial,
            );
            if commands.len() >= MAX_COMMANDS {
                break;
            }
        }
        if commands.len() >= MAX_COMMANDS || remaining == 0 {
            partial = true;
            break;
        }
    }
    help.apply(&mut commands);
    GameCommands { commands, partial }
}
