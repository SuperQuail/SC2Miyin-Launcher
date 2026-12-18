//! **统一安装引擎**：所有往游戏目录写东西的操作都走这里。
//!
//! 为什么要有这一层：原来战役和独立模组各有一套安装代码、各写一份清单
//! （`active.json` / `mods-active.json`），于是：
//!
//! - 两边会**互相打架**：战役铺了 `Mods/Alenger/`，独立模组也想铺同一个位置，
//!   谁后写谁赢，两份清单还各说各话
//! - **回滚对不上**：撤战役不知道独立模组放过什么，反之亦然
//! - 同一件事要维护两遍 —— 前两个 bug 就是两条路各错了一遍
//!
//! 现在统一成一条流水线：
//!
//! `@text
//! 谁要装什么  ->  攒一份 Plan  ->  Manifest::apply() 执行
//! `@
//!
//! 白名单校验、备份还原、记账、回滚加起来只有这一份实现。

mod decision;
mod fresh;
mod fsops;
mod transaction;
mod uninstall;
use transaction::Changes;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::safety;
use crate::sc2::Installation;
pub use decision::{AbortOnBusy, BusyDecision, SkipOnBusy};
use decision::{as_busy, busy_reason, is_busy, skipped};
use fsops::{copy_entry, path_bytes, resolve, source_key};
use uninstall::{remove_installed, restore_backup};

/// 清单文件的格式版本。
const MANIFEST_VERSION: u32 = 1;

/// **谁**要往游戏目录里装东西。
///
/// 记账和回滚都按它来分 —— 「撤掉这个战役」不该连别人装的模组一起撤掉。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Owner {
    /// 某个战役的某个版本。
    Campaign { slot: String, variant: String },
    /// 一个独立模组。
    Mod { id: String },
}

impl Owner {
    /// 清单与备份目录里用的短标识。
    pub fn key(&self) -> String {
        match self {
            Self::Campaign { slot, variant } => format!("campaign-{slot}-{variant}"),
            Self::Mod { id } => format!("mod-{id}"),
        }
    }

    /// 界面上的说法。
    pub fn label(&self) -> String {
        match self {
            Self::Campaign { slot, .. } => format!("战役 {slot}"),
            Self::Mod { id } => format!("模组 {id}"),
        }
    }
}

/// 一条安装项：把 `source` 放到游戏目录的 `target`。
#[derive(Debug, Clone)]
pub struct Item {
    pub source: PathBuf,
    /// 相对**游戏根目录**的路径，用 `/` 分隔。
    pub target: String,
}

/// 一份安装计划。
#[derive(Debug, Clone)]
pub struct Plan {
    pub owner: Owner,
    pub items: Vec<Item>,
}

impl Plan {
    /// 建一份空计划。
    pub fn new(owner: Owner) -> Self {
        Self {
            owner,
            items: Vec::new(),
        }
    }

    /// 加一条（目标用 `/` 分隔的相对路径）。
    pub fn push(&mut self, source: impl Into<PathBuf>, target: impl Into<String>) {
        self.items.push(Item {
            source: source.into(),
            target: target.into(),
        });
    }

    /// 有没有内容。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// 预演里的一条：一个会被动到的目标。
#[derive(Debug, Clone, Serialize)]
pub struct PreviewEntry {
    /// 相对游戏根目录，`/` 分隔。
    pub target: String,
    /// 这个位置现在多大（不存在就是 0）。
    pub existing_bytes: u64,
    /// 我们准备放进去的多大。
    pub incoming_bytes: u64,
    /// 现在归谁（别人占着才是 `Some`）。
    pub owner: Option<Owner>,
}

/// 铺盘前的**预演**：会把游戏目录改成什么样。
///
/// 一个字都不写盘。这是导入 / 启用确认框要显示的内容 —— 用户先看见要动哪些文件
/// 再决定，也是"落点不限制"的安全感来源。
#[derive(Debug, Clone, Default, Serialize)]
pub struct Preview {
    /// 目标原本不存在。
    pub add: Vec<PreviewEntry>,
    /// 目标存在（官方文件、用户自己放的、或我们上次装的），**会先备份再覆盖**。
    pub overwrite: Vec<PreviewEntry>,
    /// 目标现在归**别人** —— 覆盖会从对方账上转过来。
    pub takeover: Vec<PreviewEntry>,
    /// 我们上次装的、这次不要了：会被删掉（删之前同样备份）。
    pub delete: Vec<String>,
    /// 要拷进游戏目录的总字节。
    pub bytes: u64,
}

impl Preview {
    /// 一共要动几个位置（不含"我们自己的东西被删掉"）。
    pub fn touched(&self) -> usize {
        self.add.len() + self.overwrite.len() + self.takeover.len()
    }
}

/// 清单里的一条记录：游戏目录里某个位置是我们放的。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    /// 相对游戏根目录，`/` 分隔。
    pub target: String,
    pub owner: Owner,
    /// 装之前那个位置原本有东西的话，原件备份在哪（相对 `data/backup`）。
    #[serde(default)]
    pub backup: Option<String>,
    /// 内容是从库里哪个文件/目录拷来的。
    ///
    /// 记它是为了能反查「库里这份东西装到游戏目录之后在哪」——
    /// 打开地图时必须用**游戏目录里那一份**，见 `Manifest::target_of`。
    #[serde(default)]
    pub source: Option<String>,
}

/// 安装清单：游戏目录里现在有哪些是我们放的。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    pub files: Vec<Installed>,
    /// 安装时**由我们新建**的目录（相对游戏根，`/` 分隔）。
    ///
    /// 撤装时只对记过的目录试 `remove_dir`：空就一起收掉（游戏会把空模组目录当成坏包），
    /// 里面还有别人的东西就留着。用户自己建的目录不在账上，永远不会被删。
    #[serde(default)]
    pub dirs: Vec<String>,
}

fn default_version() -> u32 {
    MANIFEST_VERSION
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: MANIFEST_VERSION,
            files: Vec::new(),
            dirs: Vec::new(),
        }
    }
}

impl Manifest {
    /// 读清单。文件不在就当空 —— 大不了下次重装，不能让界面起不来。
    ///
    /// 读坏了则**留证据**（改名成 .corrupt）：直接当空清单的话，我们铺进
    /// 游戏目录的那些文件就再也没人认领了，删不掉也还原不回去。
    pub fn load(data: &Path) -> Self {
        let path = Self::path(data);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str(&text) {
            Ok(manifest) => manifest,
            Err(_) => {
                let _ = std::fs::rename(&path, path.with_extension("json.corrupt"));
                Self::default()
            }
        }
    }

    /// **清单健康检查**：读坏了就给一句人话，**一个字节都不写**。
    ///
    /// 为什么要单独一个：[`load`](Self::load) 遇到坏文件会把它改名成 `.corrupt`
    /// 再当空清单 —— 那时文件已经不在原位，界面看到的只是「什么都没装」。
    /// 这个函数给界面一个**事先**的确认（R9：账本坏了 ≠ 磁盘上是空的）。
    /// 返回 `None` = 文件不在（没装过）或者读得出来。
    pub fn health(data: &Path) -> Option<String> {
        let path = Self::path(data);
        if !path.is_file() {
            return None;
        }
        let broken = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<Self>(&text)
                .err()
                .map(|error| error.to_string()),
            Err(error) => Some(error.to_string()),
        };
        broken.map(|why| {
            format!(
                "安装记录损坏，已按空清单处理：游戏目录中由启动器放置的文件可能暂时无人认领（{why}）。原文件：{}",
                path.display()
            )
        })
    }

    /// 清单文件在哪。
    pub fn path(data: &Path) -> PathBuf {
        data.join("installed.json")
    }

    /// 备份区在哪。
    pub fn backup_root(data: &Path) -> PathBuf {
        data.join("backup")
    }

    /// 写清单（原子写，见 crate::library::write_atomic）。
    pub fn save(&self, data: &Path) -> Result<()> {
        std::fs::create_dir_all(data)?;
        crate::library::write_atomic(&Self::path(data), &serde_json::to_string_pretty(self)?)
    }

    /// 用户原有的目录不记账。若子目录已随复制登记，这里只补父目录。
    fn record_dirs(
        &mut self,
        installation: &Installation,
        target: &str,
        tree: Option<&Path>,
    ) -> Result<()> {
        let target = target.replace('\\', "/");
        let mut needed: Vec<String> = Vec::new();

        // 目标自己的父目录链（从浅到深）
        if let Some(parent) = Path::new(&target).parent() {
            let mut chain = String::new();
            for part in parent.components() {
                if !chain.is_empty() {
                    chain.push('/');
                }
                chain.push_str(&part.as_os_str().to_string_lossy());
                needed.push(chain.clone());
            }
        }

        let parent_count = needed.len();
        // 目录载荷：拷贝时会把整棵子树一起建出来
        if let Some(source) = tree.filter(|source| source.is_dir()) {
            needed.push(target.clone());
            for entry in walkdir::WalkDir::new(source)
                .into_iter()
                .filter_map(std::result::Result::ok)
            {
                if entry.file_type().is_dir() && entry.path() != source {
                    if let Ok(relative) = entry.path().strip_prefix(source) {
                        let relative = relative.to_string_lossy().replace('\\', "/");
                        needed.push(format!("{target}/{relative}"));
                    }
                }
            }
        }

        for (i, relative) in needed.into_iter().enumerate() {
            if self.dirs.iter().any(|known| known == &relative) {
                continue;
            }
            let path = resolve(installation, &relative)?;
            if path.is_dir() {
                continue;
            }
            if i < parent_count {
                std::fs::create_dir_all(&path)?;
            }
            self.dirs.push(relative);
        }
        Ok(())
    }

    /// 收掉我们建过、现在已经空了的目录；返回清单有没有变化。
    ///
    /// 只试 `remove_dir`（非空会失败），所以用户往里放过东西的目录一定留下；
    /// 路径来自清单，仍然过一次 `resolve` 的越界校验。
    fn prune_dirs(&mut self, installation: &Installation, scope: &str) -> bool {
        let mut candidates: Vec<String> = self
            .dirs
            .iter()
            .filter(|relative| relative.starts_with(scope))
            .cloned()
            .collect();
        // 深的先收，不然父目录还非空、永远轮不到它
        candidates.sort_by_key(|relative| std::cmp::Reverse(relative.matches('/').count()));

        let mut keep: Vec<String> = Vec::new();
        let mut changed = false;
        for relative in candidates {
            let Ok(path) = resolve(installation, &relative) else {
                // 清单是可以被手改的：坏一条不该挡住卸载，丢掉这条记录即可
                changed = true;
                continue;
            };
            match std::fs::remove_dir(&path) {
                Ok(()) => changed = true,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => changed = true,
                Err(_) => keep.push(relative),
            }
        }
        if !changed {
            return false;
        }

        // scope 之外 + 还没空掉的，继续留在账上
        let mut dirs: Vec<String> = self
            .dirs
            .iter()
            .filter(|relative| !relative.starts_with(scope))
            .cloned()
            .collect();
        dirs.extend(keep);
        self.dirs = dirs;
        true
    }

    /// 某个 owner 现在装了哪些。
    pub fn of(&self, owner: &Owner) -> Vec<Installed> {
        self.files
            .iter()
            .filter(|item| &item.owner == owner)
            .cloned()
            .collect()
    }

    /// 把**老格式的清单**迁过来；已经是新格式就直接读。
    ///
    /// 老代码分成两份：战役的 `active.json`（单槽位、存绝对路径）、
    /// 独立模组的 `mods-active.json`（只存名字）。
    /// 不迁的话，游戏目录里那些我们放的文件就变成**没人认领的孤儿** ——
    /// 用户点「切回原版」也清理不掉，只能手动去游戏目录里翻。
    ///
    /// 迁移只做一次：写完 `installed.json` 就把老文件删掉。
    pub fn load_migrating(data: &Path, installation: &Installation) -> Self {
        let path = Self::path(data);
        if path.is_file() {
            return Self::load(data);
        }

        let legacy_campaign = data.join("active.json");
        let legacy_mods = data.join("mods-active.json");
        if !legacy_campaign.is_file() && !legacy_mods.is_file() {
            return Self::default();
        }

        let mut manifest = Self::default();
        let root = &installation.root;

        // 相对游戏根的路径；不在游戏目录里的（理论上不该有）跳过
        let relative_of = |absolute: &str| -> Option<String> {
            let path = PathBuf::from(absolute);
            path.strip_prefix(root)
                .ok()
                .map(|rest| rest.to_string_lossy().replace('\\', "/"))
        };

        // ---- 战役的 active.json ----
        if let Ok(text) = std::fs::read_to_string(&legacy_campaign)
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        {
            let owner = Owner::Campaign {
                slot: value
                    .get("slot")
                    .and_then(|item| item.as_str())
                    .unwrap_or("unknown")
                    .to_string(),
                variant: value
                    .get("variant")
                    .and_then(|item| item.as_str())
                    .unwrap_or("unknown")
                    .to_string(),
            };

            // 备份：原位置 -> 备份位置
            let mut backups: Vec<(String, String)> = Vec::new();
            if let Some(list) = value.get("backups").and_then(|item| item.as_array()) {
                for item in list {
                    let original = item.get("original").and_then(|v| v.as_str());
                    let backup = item.get("backup").and_then(|v| v.as_str());
                    if let (Some(original), Some(backup)) = (original, backup)
                        && let Some(relative) = relative_of(original)
                        && let Ok(relative_backup) =
                            PathBuf::from(backup).strip_prefix(Self::backup_root(data))
                    {
                        backups.push((
                            relative,
                            relative_backup.to_string_lossy().replace('\\', "/"),
                        ));
                    }
                }
            }

            if let Some(list) = value.get("placed").and_then(|item| item.as_array()) {
                for item in list {
                    let Some(absolute) = item.get("path").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let Some(relative) = relative_of(absolute) else {
                        continue;
                    };
                    let backup = backups
                        .iter()
                        .find(|(original, _)| original == &relative)
                        .map(|(_, backup)| backup.clone());

                    manifest.files.push(Installed {
                        target: relative,
                        owner: owner.clone(),
                        backup,
                        // 老清单没记来源 —— 打开地图时会退回用库里那一份
                        source: None,
                    });
                }
            }
        }

        // ---- 独立模组的 mods-active.json ----
        if let Ok(text) = std::fs::read_to_string(&legacy_mods)
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
            && let Some(list) = value.get("placed").and_then(|item| item.as_array())
        {
            for item in list {
                let Some(name) = item.as_str() else {
                    continue;
                };
                manifest.files.push(Installed {
                    target: format!("Mods/{name}"),
                    // 老格式没记是哪个模组，只能记成一个「历史遗留」
                    owner: Owner::Mod {
                        id: "legacy".to_string(),
                    },
                    backup: None,
                    // 老格式没记来源
                    source: None,
                });
            }
        }

        // 迁移完就把老文件收掉，免得下次又迁一遍
        let _ = std::fs::remove_file(&legacy_campaign);
        let _ = std::fs::remove_file(&legacy_mods);
        let _ = manifest.save(data);

        manifest
    }

    /// 库里这个路径的东西，装到游戏目录之后在哪。
    ///
    /// **打开地图必须用这个**：库里那份只是留底（切回原版时能还原），
    /// 而游戏和编辑器要读的是装好的那一份。实测从库里打开会报「无法打开地图」——
    /// 库里那份不在游戏目录下，地图里 `GameSetNextMap("Starcraft Mass Recall/…")`
    /// 这种相对 `Maps/` 的串联路径也就落空了。
    ///
    /// 三种结果要分开：`Ok(None)` = 清单里没这条来源（没装过）；`Ok(Some(_))` = 装好了就在那；
    /// `Err` = 清单说装了却反查不到 —— 账实对不上，调用方不能当「没装」静默退回库里那份。
    ///
    /// `library_root` 是**当前**的库根：新记录存的是相对库根的路径（库根会跟着数据迁移 /
    /// 游戏目录搬家而变），老记录存的是绝对路径 —— 两种都要认，否则搬过一次家就再也
    /// 反查不出装到哪了，打开地图只能退回库里那份（那份在游戏目录外，打不开）。
    pub fn target_of(
        &self,
        library_root: &Path,
        installation: &Installation,
        source: &Path,
    ) -> Result<Option<PathBuf>> {
        let absolute = source.to_string_lossy();
        let key = source_key(library_root, source);
        let item = self
            .files
            .iter()
            .find(|item| {
                item.source
                    .as_deref()
                    .is_some_and(|recorded| recorded == absolute || recorded == key)
            })
            .or_else(|| {
                // map_path 返回解析后的路径，库根可能仍带着 Windows 逐字前缀或别名。
                let source = safety::resolve(source).ok()?;
                let key = safety::resolve(library_root)
                    .ok()
                    .map(|root| source_key(&root, &source));
                self.files.iter().find(|item| {
                    item.source.as_deref().is_some_and(|recorded| {
                        let path = Path::new(recorded);
                        key.as_deref() == Some(recorded)
                            || path.is_absolute()
                                && safety::resolve(path).is_ok_and(|path| path == source)
                    })
                })
            });
        let Some(item) = item else {
            return Ok(None);
        };

        match resolve(installation, &item.target) {
            Ok(path) if path.exists() => Ok(Some(path)),
            _ => Err(Error::ManifestMismatch(format!(
                "安装记录中「{}」已装入游戏目录，但该目录中没有对应文件（可能已被删除或被其他启动器修改）",
                item.target
            ))),
        }
    }

    /// 自动挂载只在归属、目标清单与计划一致，且文件仍在时跳过重装。
    pub fn settled(&self, installation: &Installation, plan: &Plan, scope: &str) -> bool {
        let mut have: Vec<&str> = self
            .files
            .iter()
            .filter(|item| item.owner == plan.owner && item.target.starts_with(scope))
            .map(|item| item.target.as_str())
            .collect();
        let mut want: Vec<&str> = plan.items.iter().map(|item| item.target.as_str()).collect();
        have.sort_unstable();
        want.sort_unstable();
        have == want
            && plan.items.iter().all(|item| {
                installation
                    .root
                    .join(item.target.replace('/', std::path::MAIN_SEPARATOR_STR))
                    .exists()
            })
    }

    /// 启动地图前检查整部战役。仅比较目标路径会漏掉同名补丁和原地修改。
    pub(super) fn matches_installation(
        &self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
    ) -> Result<bool> {
        let mut installed: Vec<_> = self
            .files
            .iter()
            .filter(|f| f.owner == plan.owner)
            .collect();
        if installed.len() != plan.items.len() {
            return Ok(false);
        }
        // 合成计划按目标排序，清单可能因单独挂载模组而改变顺序。
        installed.sort_unstable_by_key(|f| &f.target);
        for (record, item) in installed.into_iter().zip(&plan.items) {
            if record.target != item.target
                || record.source.as_deref() != Some(source_key(data, &item.source).as_str())
            {
                return Ok(false);
            }
        }
        fsops::matches_payloads(installation, &plan.items)
    }

    /// 游戏目录里这个位置是谁装的。
    pub fn owner_of(&self, target: &str) -> Option<&Owner> {
        self.files
            .iter()
            .find(|item| item.target == target)
            .map(|item| &item.owner)
    }

    /// 批量查询只借用当前清单，重复项取第一条，与 `owner_of` 一致。
    pub(super) fn owners_by_target(&self) -> HashMap<&str, &Owner> {
        let mut owners = HashMap::with_capacity(self.files.len());
        for file in &self.files {
            owners.entry(file.target.as_str()).or_insert(&file.owner);
        }
        owners
    }

    /// 预演改动，与写盘共用路径校验。
    pub fn preview(&self, installation: &Installation, plan: &Plan) -> Result<Preview> {
        let mut preview = Preview::default();
        let owners = self.owners_by_target();

        for item in &plan.items {
            let target = resolve(installation, &item.target)?;
            let existing = owners.get(item.target.as_str()).copied();
            let entry = PreviewEntry {
                target: item.target.clone(),
                existing_bytes: path_bytes(&target),
                incoming_bytes: path_bytes(&item.source),
                // 自己占着的位置不算"接管"，只是重铺一遍
                owner: existing.filter(|other| **other != plan.owner).cloned(),
            };

            preview.bytes += entry.incoming_bytes;

            if !target.exists() {
                preview.add.push(entry);
            } else if entry.owner.is_none() {
                preview.overwrite.push(entry);
            } else {
                preview.takeover.push(entry);
            }
        }

        // 本次计划里没有、但我们上次装过的：会被撤掉
        let planned: HashSet<_> = plan.items.iter().map(|item| item.target.as_str()).collect();
        for installed in &self.files {
            if installed.owner == plan.owner && !planned.contains(installed.target.as_str()) {
                preview.delete.push(installed.target.clone());
            }
        }

        Ok(preview)
    }

    /// **应用一份计划**：先撤掉同一个 owner 的旧东西，再按计划装。
    ///
    /// 返回冲突提示（目标被别的 owner 占着）—— 不阻断，但要让用户知道
    /// 谁盖了谁。以前是静默覆盖，出了问题根本查不出来。
    ///
    /// 删不掉的文件一律停下（[`AbortOnBusy`]）；要询问用户请走
    /// [`apply_scoped_with`](Self::apply_scoped_with)。
    pub fn apply(
        &mut self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
    ) -> Result<Vec<String>> {
        self.apply_scoped_with(data, installation, plan, "", &mut AbortOnBusy)
    }

    /// 和 [`apply`](Self::apply) 一样，但**只动 `scope` 前缀内的目标**。
    ///
    /// 启动时的模组自动挂载用它：只重铺 / 撤掉 `Mods/` 下的记录，
    /// 同一个版本的地图落点原样留着（那些归 `activate` 管）。
    pub fn apply_scoped(
        &mut self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
        scope: &str,
    ) -> Result<Vec<String>> {
        self.apply_scoped_with(data, installation, plan, scope, &mut AbortOnBusy)
    }

    /// 同 [`apply_scoped`](Self::apply_scoped)，但把「删不掉的文件怎么办」交给 `decision`。
    pub fn apply_scoped_with(
        &mut self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
        scope: &str,
        decision: &mut dyn BusyDecision,
    ) -> Result<Vec<String>> {
        self.apply_inner(
            data,
            installation,
            plan,
            scope,
            decision,
            &mut Changes::default(),
        )
    }

    fn apply_inner(
        &mut self,
        data: &Path,
        installation: &Installation,
        plan: &Plan,
        scope: &str,
        decision: &mut dyn BusyDecision,
        changes: &mut Changes<'_>,
    ) -> Result<Vec<String>> {
        // 1) 这个 owner 在 scope 内之前装的先全撤掉 —— 保证「计划就是当前状态」
        let mut warnings =
            self.remove_scoped_with(data, installation, &plan.owner, scope, decision, changes)?;

        if scope.is_empty()
            && !changes.recording()
            && warnings.is_empty()
            && self.install_fresh(data, installation, plan)?
        {
            return Ok(warnings);
        }
        for (done, item) in plan.items.iter().enumerate() {
            fresh::progress(done, plan.items.len());
            let target = resolve(installation, &item.target)?;

            // 2) 目标被**别人**占着：先撤别人的（连同它的账），并如实提示
            if let Some(other) = self.owner_of(&item.target).cloned() {
                // 已选择跳过的旧文件仍有原记录和备份，不可再次接管。
                if other == plan.owner {
                    continue;
                }
                // 让不出来（文件被占用）时保留对方的记录，这一项本次不写
                if !self.release_with(
                    data,
                    installation,
                    &other,
                    &item.target,
                    decision,
                    changes,
                )? {
                    warnings.push(skipped("写入", &item.target));
                    continue;
                }
                warnings.push(format!(
                    "{} 也需要 {}，当前由 {} 占用，现已改由 {} 接管",
                    plan.owner.label(),
                    item.target,
                    other.label(),
                    plan.owner.label()
                ));
            }

            // 3) 记下这次要新建的目录 —— 撤装时靠它把空文件夹一起收掉
            self.record_dirs(installation, &item.target, Some(&item.source))?;

            // 4) 目标已存在（多半是原版文件，或用户自己放的）：先挪进备份区
            let backup = if target.try_exists()? {
                let relative = format!("{}/{}", plan.owner.key(), item.target);
                let backup = safety::ensure_within(
                    &Self::backup_root(data),
                    &Self::backup_root(data).join(&relative),
                )?;
                if let Some(parent) = backup.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if !changes.recording() && backup.exists() {
                    let _ = std::fs::remove_dir_all(&backup);
                    let _ = std::fs::remove_file(&backup);
                }
                match changes.transfer(&target, &backup) {
                    Ok(()) => Some(relative),
                    Err(error) if is_busy(&error) => {
                        if decision.on_busy(&target, &busy_reason(&error)) {
                            warnings.push(skipped("写入", &item.target));
                            continue;
                        }
                        return Err(as_busy(error, &target));
                    }
                    Err(error) => return Err(error),
                }
            } else {
                None
            };

            // 5) **先记账再落地**：官方文件已经从原位挪走，这一步万一失败，
            //    账上必须留着备份路径 —— 否则它就永远躺在备份区没人认领
            self.files
                .push(item.installed(data, &plan.owner, backup.clone()));
            self.save(data)?;

            // 6) 铺进去；失败就把备份还回去、把这条账撤掉
            changes.before_copy(&target);
            if let Err(error) = copy_entry(&item.source, &target) {
                if changes.recording() {
                    return Err(error);
                }
                self.files
                    .retain(|entry| !(entry.owner == plan.owner && entry.target == item.target));
                restore_backup(data, &target, backup.as_deref(), changes)?;
                self.save(data)?;
                return Err(error);
            }
        }

        Ok(warnings)
    }
}
