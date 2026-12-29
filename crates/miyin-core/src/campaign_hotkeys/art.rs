//! 快捷键页资源。使用本地安装的 CASC 和当前战役，不下载、不提取到游戏目录。
//! 外部只能请求单位 ID 或按钮 ID，不能指定文件名。图标缺失不影响读写热键档。

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use whiteout::casc::Storage;

use catalog::Catalog;
pub(super) use catalog::{includes, relative};
pub use globals::GlobalKey;
use packages::Package;

mod catalog;
mod globals;
mod packages;
#[cfg(test)]
mod tests;
mod thumbnail;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconKind {
    Unit,
    Button,
}

#[derive(Deserialize)]
pub struct IconRequest {
    pub kind: IconKind,
    pub id: String,
    pub group: Option<String>,
}

// 后加载的资料片覆盖公共定义。大部分贴图（含后续资料片的单位）在 Liberty 资源卷。
const MODULES: &[&str] = &[
    "mods/core.sc2mod",
    "mods/liberty.sc2mod",
    "campaigns/liberty.sc2campaign",
    "mods/swarm.sc2mod",
    "campaigns/swarm.sc2campaign",
    "mods/void.sc2mod",
    "campaigns/void.sc2campaign",
    "mods/novastoryassets.sc2mod",
    "mods/missionpacks/novacampaign.sc2mod",
    "mods/starcoop/starcoop.sc2mod",
    "mods/starcoop/commanders/egonstetmann.sc2mod",
    "mods/starcoop/commanders/arcturusmengsk.sc2mod",
    "mods/libertymulti.sc2mod",
    "mods/swarmmulti.sc2mod",
    "mods/voidmulti.sc2mod",
];

struct Game {
    storage: Storage,
    layers: super::dependencies::GameLayers,
    catalog: OnceCell<Catalog>,
    defaults: OnceCell<Vec<GlobalKey>>,
}

impl Game {
    fn catalog(&self) -> &Catalog {
        self.catalog.get_or_init(|| {
            let mut catalog = Catalog::default();
            for module in MODULES {
                for name in ["actordata", "buttondata"] {
                    let path = format!("{module}/base.sc2data/gamedata/{name}.xml");
                    if let Some(bytes) = self.storage.read_file(&path) {
                        catalog.extend(&bytes);
                    }
                }
            }
            catalog
        })
    }

    fn texture(&self, path: &str) -> Option<Vec<u8>> {
        std::iter::once(&"mods/liberty.sc2mod")
            .chain(
                MODULES
                    .iter()
                    .filter(|module| **module != "mods/liberty.sc2mod"),
            )
            .find_map(|module| {
                let file = format!("{module}/base.sc2assets/{path}");
                if self.storage.file_size(&file)? > 2 << 20 {
                    return None;
                }
                thumbnail::png(&self.storage.read_file(&file)?, path)
            })
    }
}

fn texture_path(path: &str) -> bool {
    (path.ends_with(".dds") || path.ends_with(".png") || path.ends_with(".tga"))
        && catalog::relative(path)
}

/// 随安装目录失效，最多保留一个战役的包表。原版查询不加载战役。
#[derive(Default)]
pub struct Assets {
    installation: Option<PathBuf>,
    locale: String,
    build: String,
    game: Option<Game>,
    campaign: Option<(PathBuf, Vec<Package>)>,
}

impl Assets {
    pub fn set_installation(&mut self, root: Option<&Path>) {
        let build = root
            .and_then(|p| std::fs::metadata(p.join(".build.info")).ok())
            .and_then(|m| m.modified().ok())
            .map(|t| format!("{t:?}"))
            .unwrap_or_default();
        if self.installation.as_deref() == root && self.build == build {
            return;
        }
        self.installation = root.map(Path::to_owned);
        self.build = build;
        self.game = root
            .and_then(Path::to_str)
            .and_then(|path| Storage::open(path, None))
            .map(|storage| Game {
                storage,
                layers: Default::default(),
                catalog: OnceCell::new(),
                defaults: OnceCell::new(),
            });
    }

    pub fn defaults(&self) -> &[GlobalKey] {
        self.game.as_ref().map_or(&[], |game| {
            game.defaults
                .get_or_init(|| globals::read(&game.storage, self.locale()))
                .as_slice()
        })
    }

    pub fn clear_campaign(&mut self) {
        self.campaign = None;
    }

    /// 数据语言决定同一层使用哪份默认键，切换语言时丢弃旧表。
    pub fn set_locale(&mut self, locale: &str) {
        let locale = locale.to_ascii_lowercase();
        if self.locale != locale
            && locale.len() == 4
            && locale.bytes().all(|b| b.is_ascii_alphabetic())
        {
            self.locale = locale;
            if let Some(game) = &mut self.game {
                game.layers = Default::default();
                game.defaults.take();
            }
        }
    }

    pub(super) fn locale(&self) -> &str {
        if self.locale.is_empty() {
            "zhcn"
        } else {
            &self.locale
        }
    }

    pub(super) fn package(
        &self,
        path: &str,
    ) -> Option<std::sync::Arc<super::dependencies::Package>> {
        let game = self.game.as_ref()?;
        game.layers.get(&game.storage, path, self.locale())
    }

    pub(super) fn fingerprint(&self) -> String {
        format!(
            "{:?}:{}:{}:{}",
            self.installation,
            self.build,
            self.locale(),
            self.game.is_some()
        )
    }

    /// 读取独立副本的实际生效命令卡，不写入战役或游戏资源。
    pub fn campaign_units(&self, root: &Path) -> crate::error::Result<Vec<super::CampaignUnit>> {
        super::cache::load(root, None, false, Some(self), None)
    }

    /// 按当前版本的挂载选择和补丁优先级读取，缓存不含玩家热键档。
    pub fn variant_units(
        &self,
        lib: &crate::library::Library,
        slot: &str,
        id: &str,
        refresh: bool,
    ) -> crate::error::Result<Vec<super::CampaignUnit>> {
        use crate::library::{compose, require_slot};
        let variant = lib
            .variant(slot, id)
            .ok_or_else(|| crate::error::Error::CampaignNotFound(id.into()))?;
        let sub = variant
            .target_sub
            .as_deref()
            .or_else(|| require_slot(slot).ok()?.sub_directory());
        let root = lib.slot_dir(slot).join(&variant.id);
        let plan = compose::compose(lib, slot, &variant, sub)?;
        let files = super::cache::composed(lib.root(), plan.files)?;
        super::cache::load(
            &root,
            Some(&lib.root().join("cache")),
            refresh,
            Some(self),
            Some(files),
        )
    }

    pub fn icons(&mut self, root: Option<&Path>, requests: &[IconRequest]) -> Vec<Option<Vec<u8>>> {
        let packages = if let Some(root) = root {
            if self.campaign.as_ref().is_none_or(|entry| entry.0 != root) {
                self.campaign = Some((root.to_owned(), packages::load(root)));
            }
            self.campaign
                .as_mut()
                .map(|(_, entries)| entries.as_mut_slice())
                .unwrap_or_default()
        } else {
            &mut []
        };
        requests
            .iter()
            .map(|request| lookup(self.game.as_ref(), packages, request))
            .collect()
    }
}

fn lookup(game: Option<&Game>, packages: &mut [Package], request: &IconRequest) -> Option<Vec<u8>> {
    let id = request.id.trim().to_ascii_lowercase();
    if id.is_empty() || id.len() > 192 || id.contains(['/', '\\', ':', '\0']) {
        return None;
    }
    let preferred = |p: &&Package| Some(&p.group) == request.group.as_ref();
    let mut layers = packages
        .iter()
        .filter(preferred)
        .chain(packages.iter().filter(|p| !preferred(p)))
        .map(|p| &p.catalog)
        .collect::<Vec<_>>();
    layers.extend(game.map(Game::catalog));
    let mut paths = Vec::new();
    let other = if request.kind == IconKind::Unit {
        IconKind::Button
    } else {
        IconKind::Unit
    };
    // 许多训练按钮和被训练单位共用 ID。没有头像时可以使用同 ID 的按钮图。
    let base = if request.kind == IconKind::Unit {
        catalog::appearance(&id)
    } else {
        &id
    };
    let alias = (request.kind == IconKind::Unit)
        .then(|| {
            layers
                .iter()
                .find_map(|c| c.aliases.get(&id).map(String::as_str))
        })
        .flatten();
    let original = if request.kind == IconKind::Unit {
        layers
            .iter()
            .find_map(|c| c.base_units.get(&id).map(String::as_str))
    } else {
        None
    };
    for name in std::iter::once(id.as_str())
        .chain((base != id).then_some(base))
        .chain(alias)
        .chain(original)
    {
        for kind in [request.kind, other] {
            if let Some(path) = catalog::icon(&layers, kind, name) {
                paths.push(path);
            }
        }
        if request.kind == IconKind::Unit {
            if let Some(path) = layers.iter().find_map(|layer| {
                catalog::icon(&layers, IconKind::Button, layer.unit_buttons.get(name)?)
            }) {
                paths.push(path);
            }
        }
    }
    for race in ["terran", "protoss", "zerg"] {
        for kind in ["unit", "building"] {
            paths.push(format!("assets/textures/btn-{kind}-{race}-{base}.dds"));
        }
    }
    for path in paths.iter().filter(|p| texture_path(p)) {
        for local in [true, false] {
            for package in packages.iter_mut() {
                if (Some(&package.group) == request.group.as_ref()) != local {
                    continue;
                }
                if let Some(png) = package
                    .texture(path)
                    .and_then(|bytes| thumbnail::png(&bytes, path))
                {
                    return Some(png);
                }
            }
        }
        if let Some(png) = game.and_then(|game| game.texture(path)) {
            return Some(png);
        }
    }
    None
}
