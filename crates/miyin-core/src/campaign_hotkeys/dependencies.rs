//! 按地图解析 DocumentInfo 依赖。包内路径与游戏资源分别索引，不在磁盘上拼接作者提供的路径。
use quick_xml::{Reader, events::Event};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use whiteout::casc::Storage;

use super::{
    art,
    cache::Table,
    catalog::{self, Catalog, Kind},
    group_of,
    selection::Triggers,
    sources,
};
use crate::error::{Error, Result};

pub(super) type Names = HashMap<String, String>;

#[derive(Default)]
pub(super) struct Package {
    pub path: String,
    pub group: String,
    pub game: bool,
    pub deps: Vec<String>,
    pub incomplete: bool,
    pub catalog: Catalog,
    pub units: Names,
    pub buttons: Names,
    pub keys: Names,
    pub globals: Names,
    pub triggers: Triggers,
}

fn normalized(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}
fn reference(value: &str) -> String {
    let value = normalized(value);
    let path = value
        .rsplit("file:")
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    if art::relative(&path) && sources::is_archive(Path::new(&path)) {
        path
    } else {
        String::new()
    }
}

pub(super) fn dependencies(text: &str) -> Option<Vec<String>> {
    let mut reader = Reader::from_str(text);
    let mut deps = Vec::new();
    let mut inside = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) if tag.name().as_ref() == b"Dependencies" => inside = true,
            Event::End(tag) if tag.name().as_ref() == b"Dependencies" => inside = false,
            Event::Start(tag) if inside && tag.name().as_ref() == b"Value" => {
                let value = reader.read_text(tag.name()).ok()?;
                let value = quick_xml::escape::unescape(&value).ok()?;
                if !value.trim().is_empty() {
                    deps.push(reference(&value));
                }
            }
            Event::Empty(tag) if inside && tag.name().as_ref() == b"Value" => {
                if let Some(v) = super::attr(&tag, b"value") {
                    deps.push(reference(&v))
                }
            }
            Event::Eof => return (!inside).then_some(deps),
            _ => {}
        }
    }
}

/// 部分发布包仅留有带 H2CS 头的依赖清单。只接受以 NUL 分隔的 file: 路径。
pub(super) fn header(text: &str) -> Vec<String> {
    if !text.starts_with("H2CS") {
        return Vec::new();
    }
    text.split('\0')
        .filter(|v| v.contains("file:"))
        .map(reference)
        .filter(|p| !p.is_empty())
        .take(256)
        .collect()
}

pub(super) fn keys(text: &str) -> (Names, Names) {
    let mut commands = Names::new();
    let mut globals = Names::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((name, v)) = line.trim().split_once('=') else {
            continue;
        };
        let (map, id) = if let Some(id) = name.strip_prefix("Button/Hotkey/") {
            (&mut commands, id)
        } else if let Some(id) = name.strip_prefix("UI/Hotkey/") {
            (&mut globals, id)
        } else {
            continue;
        };
        if id.is_empty() || id.contains('/') || sources::other_layout(id) {
            continue;
        }
        map.insert(
            id.trim().into(),
            v.split("///").next().unwrap_or_default().trim().into(),
        );
    }
    (commands, globals)
}

fn package_path(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|p| sources::is_archive(p))
        .unwrap_or(Path::new(""))
        .to_owned()
}

pub(super) fn packages(
    tables: Vec<(PathBuf, Table)>,
    locale: &str,
) -> Result<BTreeMap<String, Arc<Package>>> {
    let mut grouped = BTreeMap::<PathBuf, Vec<(PathBuf, Table)>>::new();
    for (path, table) in tables {
        grouped
            .entry(package_path(&path))
            .or_default()
            .push((path, table));
    }
    let mut result = BTreeMap::new();
    let mut error = None;
    for (root, mut rows) in grouped {
        let mut pkg = Package {
            path: root.to_string_lossy().replace('\\', "/"),
            group: group_of(&root),
            ..Package::default()
        };
        let mut includes = Vec::new();
        let mut doc = false;
        for (_, t) in &rows {
            match t {
                Table::Document(_) => doc = true,
                Table::Includes(list) => includes.extend(list.iter().map(|s| normalized(s))),
                _ => {}
            }
        }
        // 先读取通用表，再应用 GameData.xml 点名的扩展；本地化只在本层内选优先级。
        rows.sort_by_cached_key(|(p, _)| {
            let path = normalized(&p.to_string_lossy());
            let rank = if path.contains(&format!("{locale}.sc2data/")) {
                3
            } else if path.contains("enus.sc2data/") {
                2
            } else if path.contains("base.sc2data/") {
                1
            } else {
                0
            };
            let order = includes
                .iter()
                .position(|s| path.ends_with(s))
                .map_or(0, |i| i + 1);
            (order, rank, path)
        });
        for (p, table) in rows {
            if matches!(table, Table::Keys(..) | Table::Names(..)) {
                let language = p.ancestors().filter_map(Path::file_name).find_map(|s| {
                    s.to_string_lossy()
                        .to_ascii_lowercase()
                        .strip_suffix(".sc2data")
                        .map(str::to_string)
                });
                if language.is_some_and(|lang| lang != "base" && lang != "enus" && lang != locale) {
                    continue;
                }
            }
            match table {
                Table::Keys(keys, globals) => {
                    pkg.keys.extend(keys);
                    pkg.globals.extend(globals);
                }
                Table::Names(units, buttons) => {
                    pkg.units.extend(units);
                    pkg.buttons.extend(buttons);
                }
                Table::Document(deps) => pkg.deps = deps,
                Table::Header(deps) if !doc => pkg.deps = deps,
                Table::Catalog(nodes) => pkg.catalog.extend(nodes),
                Table::Extra(nodes)
                    if includes
                        .iter()
                        .any(|s| normalized(&p.to_string_lossy()).ends_with(&format!("/{s}"))) =>
                {
                    pkg.catalog.extend(nodes)
                }
                Table::Script(triggers) => pkg.triggers.extend(triggers),
                Table::Invalid(message) => {
                    pkg.incomplete = true;
                    error.get_or_insert(Error::Parse(message));
                }
                _ => {}
            }
        }
        let key = normalized(&pkg.path);
        if result.contains_key(&key) {
            return Err(Error::Parse(format!("地图或模组路径重复：{}", pkg.path)));
        }
        result.insert(key, Arc::new(pkg));
    }
    if let Some(e) = error
        && !result
            .values()
            .any(|p| p.catalog.ids(Kind::Unit).next().is_some())
    {
        return Err(e);
    }
    Ok(result)
}

// 游戏的标准资料片没有单独的 DocumentInfo。只沿所声明的资料片向前加载，
// 不能把对战、合作或更新的剧情资料一并套到每一张战役卡上。
fn stock(path: &str) -> &'static [&'static str] {
    match path {
        "mods/liberty.sc2mod" => &["mods/core.sc2mod"],
        "mods/swarm.sc2mod" => &["mods/liberty.sc2mod"],
        "mods/void.sc2mod" => &["mods/swarm.sc2mod"],
        "mods/libertymulti.sc2mod" | "campaigns/liberty.sc2campaign" => &["mods/liberty.sc2mod"],
        "mods/swarmmulti.sc2mod" => &["mods/swarm.sc2mod"],
        "mods/voidmulti.sc2mod" => &["mods/void.sc2mod"],
        "campaigns/swarm.sc2campaign" => &["mods/swarm.sc2mod", "campaigns/liberty.sc2campaign"],
        "campaigns/void.sc2campaign" => &["mods/void.sc2mod", "campaigns/swarm.sc2campaign"],
        "campaigns/libertystory.sc2campaign" => &["campaigns/liberty.sc2campaign"],
        "campaigns/swarmstory.sc2campaign" => &["campaigns/swarm.sc2campaign"],
        "campaigns/voidstory.sc2campaign"
        | "mods/novastoryassets.sc2mod"
        | "mods/starcoop/starcoop.sc2mod" => &["campaigns/void.sc2campaign"],
        _ => &[],
    }
}

#[derive(Default)]
pub(super) struct GameLayers(RefCell<HashMap<String, Option<Arc<Package>>>>);
impl GameLayers {
    pub fn get(&self, storage: &Storage, path: &str, locale: &str) -> Option<Arc<Package>> {
        if let Some(pkg) = self.0.borrow().get(path) {
            return pkg.clone();
        }
        if !art::relative(path) || self.0.borrow().len() >= 96 {
            return None;
        }
        let pkg = read_game(storage, path, locale).map(Arc::new);
        self.0.borrow_mut().insert(path.into(), pkg.clone());
        pkg
    }
}

fn read_game(storage: &Storage, path: &str, locale: &str) -> Option<Package> {
    let read = |file: &str| {
        let p = format!("{path}/{file}");
        if storage.file_size(&p)? > super::mpq::MAX_MEMBER as u64 {
            return None;
        }
        let bytes = storage.read_file(&p)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    let mut pkg = Package {
        path: path.into(),
        game: true,
        group: "游戏".into(),
        ..Package::default()
    };
    let mut found = false;
    if let Some(text) = read("documentinfo") {
        found = true;
        if let Some(deps) = dependencies(&text) {
            pkg.deps = deps
        } else {
            pkg.incomplete = true;
        }
    } else {
        pkg.deps = stock(path).iter().map(|s| s.to_string()).collect();
    }
    let mut files = sources::CATALOGS
        .iter()
        .map(|name| format!("gamedata/{}", name.to_ascii_lowercase()))
        .collect::<Vec<_>>();
    if let Some(xml) = read("base.sc2data/gamedata.xml") {
        for name in art::includes(xml.as_bytes()) {
            let name = normalized(&name);
            if !files.contains(&name) {
                files.push(name)
            }
        }
    }
    for name in files {
        if let Some(text) = read(&format!("base.sc2data/{name}")) {
            found = true;
            if let Some(rows) = catalog::parse(&text) {
                pkg.catalog.extend(rows)
            } else {
                pkg.incomplete = true;
            }
        }
    }
    for loc in ["base", "enus", locale] {
        if let Some(text) = read(&format!("{loc}.sc2data/localizeddata/gamehotkeys.txt")) {
            found = true;
            let (commands, globals) = keys(&text);
            pkg.keys.extend(commands);
            pkg.globals.extend(globals);
        }
        if let Some(text) = read(&format!("{loc}.sc2data/localizeddata/gamestrings.txt")) {
            let (units, buttons) = super::names(&text);
            pkg.units.extend(units);
            pkg.buttons.extend(buttons);
        }
    }
    found.then_some(pkg)
}

type Packages = BTreeMap<String, Arc<Package>>;
fn local<'a>(all: &'a Packages, dep: &str) -> Option<&'a Arc<Package>> {
    if dep.is_empty() {
        return None;
    }
    if let Some(p) = all.get(dep) {
        return Some(p);
    }
    let suffix = format!("/{dep}");
    let mut matches = all.iter().filter(|(p, _)| p.ends_with(&suffix));
    if let Some((_, p)) = matches.next() {
        return matches.next().is_none().then_some(p);
    }
    // CCM 的 Mods 前缀有时在导入时才补上。只允许唯一匹配，多个同名文件不猜。
    let bare = dep
        .strip_prefix("mods/")
        .or_else(|| dep.strip_prefix("campaigns/"))
        .unwrap_or(dep);
    let mut matches = all
        .iter()
        .filter(|(p, _)| p.as_str() == bare || p.ends_with(&format!("/{bare}")));
    let (_, p) = matches.next()?;
    matches.next().is_none().then_some(p)
}

#[derive(Default)]
pub(super) struct Context {
    pub layers: Vec<Arc<Package>>,
    pub incomplete: bool,
    stack: HashSet<String>,
}

impl Context {
    fn visit(
        &mut self,
        pkg: Arc<Package>,
        all: &Packages,
        game: &impl Fn(&str) -> Option<Arc<Package>>,
    ) {
        if self.layers.iter().any(|p| Arc::ptr_eq(p, &pkg)) {
            return;
        }
        if self.stack.len() >= 48 || !self.stack.insert(pkg.path.clone()) {
            self.incomplete = true;
            return;
        }
        self.incomplete |= pkg.incomplete;
        for dep in &pkg.deps {
            let next = local(all, dep).cloned().or_else(|| game(dep));
            if let Some(p) = next {
                self.visit(p, all, game)
            } else {
                self.incomplete = true
            }
        }
        self.stack.remove(&pkg.path);
        self.layers.push(pkg);
    }
}

/// 每张地图各自装载。独立的模组包以依赖图的末端为入口，不把兄弟模组合成一个环境。
pub(super) fn contexts(
    all: &Packages,
    game: impl Fn(&str) -> Option<Arc<Package>>,
) -> Vec<Context> {
    let mut roots: Vec<_> = all
        .iter()
        .filter(|(k, _)| k.ends_with(".sc2map"))
        .map(|(_, p)| p)
        .collect();
    let referenced: BTreeSet<_> = all
        .values()
        .flat_map(|p| &p.deps)
        .filter_map(|dep| local(all, dep))
        .map(|p| &p.path)
        .collect();
    if roots.is_empty()
        || roots
            .iter()
            .all(|p| p.deps.is_empty() && p.catalog.ids(Kind::Unit).next().is_none())
    {
        roots.extend(
            all.iter()
                .filter(|(k, p)| {
                    !k.is_empty() && !k.ends_with(".sc2map") && !referenced.contains(&p.path)
                })
                .map(|(_, p)| p),
        );
    }
    if roots.is_empty() {
        roots.extend(all.values())
    }
    roots
        .into_iter()
        .map(|root| {
            let mut ctx = Context::default();
            if let Some(core) = game("mods/core.sc2mod") {
                ctx.visit(core, all, &game)
            }
            if let Some(common) = all.get("") {
                ctx.visit(common.clone(), all, &game);
            }
            if let Some(parent) = Path::new(&root.path)
                .ancestors()
                .skip(1)
                .find(|p| sources::is_archive(p))
                && let Some(p) = all.get(&normalized(&parent.to_string_lossy()))
            {
                ctx.visit(p.clone(), all, &game)
            }
            ctx.visit(root.clone(), all, &game);
            // 先装载基础表。在各层内部保留依赖声明顺序及地图最后覆盖的语义。
            ctx.layers.sort_by_key(|layer| !layer.game);
            ctx
        })
        .collect()
}
