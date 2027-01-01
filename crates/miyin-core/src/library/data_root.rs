//! 数据根：Windows 固定在星际争霸安装目录的同级、macOS 在「文稿」下的一个总文件夹，附旧目录迁移。
//!
//! 数据根**只有一处可去**（见 [`default_data_root`]）。Windows 写不进去算权限问题，由调用方提权
//! （见 `docs/design/storage-and-elevation.md`），不设"不可写就退回 exe 旁边"的退路 ——
//! 那条路会让同一台机器的几个启动器实例各持一份库。

use std::path::{Path, PathBuf};

/// Windows 的数据目录名 —— 放在**星际争霸安装目录的同级**。
///
/// 为什么不在 exe 同级：绿色版可以有多个副本、也可以安装在不同位置，各自一份 data 便互不相通。
/// 挂在游戏安装目录旁边之后，同一台机器上的所有启动器实例共用同一份战役库。
/// mac 上该名字只用于**历史默认根**（迁移源，见 [`data_root`]）。
pub const DATA_DIR_NAME: &str = "miyin_launcher_data";

/// macOS 的总文件夹名 —— 放在**当前用户的「文稿」**里，战役库、工具、日志、临时全在它下面。
///
/// 为什么 mac 不挂游戏旁边：mac 上的"游戏目录"是 `/Applications/StarCraft II.app` 这个包，
/// 它的"同级"就是 `/Applications` —— 系统级目录，普通用户写不进去，也不该往里塞用户数据；
/// 用户在访达里也不会去那儿找自己的下载。
///
/// 用英文名：路径会传给 7-Zip 命令行和游戏本身，纯 ASCII 少一层编码/转义的麻烦。
pub const MAC_DATA_DIR_NAME: &str = "Miyin Launcher";

/// Windows 的命名约定：`<游戏安装目录的父目录>/miyin_launcher_data`。
///
/// 只算路径，不碰磁盘；用途唯一，没有 exe 同级 `data/` 的回退分支。
/// mac 上它指向历史默认根（**仅作迁移源**），当前默认位置见 [`default_data_root`]。
pub fn data_root(installation_root: &Path) -> PathBuf {
    installation_root
        .parent()
        .unwrap_or(installation_root)
        .join(DATA_DIR_NAME)
}

/// 默认数据根（只算路径，不碰磁盘）：Windows 是 [`data_root`]，macOS 是 [`mac_data_root`]。
///
/// mac 上拿不到「文稿」目录（没有 HOME）时退回 [`data_root`]：位置怪一点，也比没有根强。
pub fn default_data_root(installation_root: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(root) = mac_data_root(dirs::document_dir().as_deref()) {
        return root;
    }
    data_root(installation_root)
}

/// macOS 的总文件夹：`<文稿>/Miyin Launcher`。`documents` 给什么就用什么（测试里指到临时目录）。
#[cfg(target_os = "macos")]
pub(crate) fn mac_data_root(documents: Option<&Path>) -> Option<PathBuf> {
    documents.map(|documents| documents.join(MAC_DATA_DIR_NAME))
}

/// macOS 上「文稿」不可写时（多半是系统弹窗点了「不允许」）的退路：`~/Library/Application Support/Miyin Launcher`。
/// 总文件夹名不变，只换上级目录 —— 设置页会显示实际位置。
#[cfg(target_os = "macos")]
fn mac_fallback_root() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join(MAC_DATA_DIR_NAME))
}

/// Windows 绿色版的数据目录：exe 同级的 `data/`。**仅作迁移源**，不作为任何情况下的回退。
fn legacy_root(executable: &Path) -> PathBuf {
    executable.parent().unwrap_or(Path::new(".")).join("data")
}

/// 数据根之下由启动器自己建的骨架目录（[`DataPaths::ensure`] 那一套 + 两个旧 hosting 目录）。
///
/// 只有骨架的根等于"还没导入过内容"：不算不完整数据，也不值得留证。
const SKELETON_DIRS: [&str; 5] = ["temp", "tools", "logs", "updates", "webview2"];

enum RootKind {
    Current,
    Historical,
}

/// Windows 初始化存档时会在当前根留下空锁文件。历史目录可能被递归删除，不能沿用此例外。
fn has_user_content(root: &Path, kind: RootKind) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| match entry.file_name().to_str() {
            Some("saves.lock") if matches!(kind, RootKind::Current) => {
                // DirEntry::metadata 不跟随符号链接，无法确认文件状态时保留现场。
                !entry.metadata().is_ok_and(|meta| {
                    meta.is_file() && meta.len() == 0 && !crate::safety::is_link(&meta)
                })
            }
            Some(name) => !SKELETON_DIRS.contains(&name),
            None => true,
        })
}

/// 清掉 `<root>.incomplete`、`-N`、`-old` 中**只有骨架**的那些（历史版本每次启动留下的空壳）；返回删除的个数。
/// 装着用户数据的一律保留 —— 它们是中断现场的留证。
fn sweep_skeleton_parked_roots(root: &Path) -> usize {
    let mut names = vec![".incomplete".to_string(), ".incomplete-old".to_string()];
    names.extend((1..1000).map(|n| format!(".incomplete-{n}")));
    names
        .iter()
        .filter(|suffix| {
            let mut name = root.as_os_str().to_os_string();
            name.push(suffix);
            let parked = PathBuf::from(name);
            parked.is_dir()
                && !has_user_content(&parked, RootKind::Historical)
                && std::fs::remove_dir_all(&parked).is_ok()
        })
        .count()
}

/// 数据根之下的固定布局。
///
/// 约定：**临时文件只进 [`DataPaths::temp`]**（更新包、工具安装包、WebView2 安装器、
/// 解包中转都在它下面）；工具与日志是长期内容，放数据根；启动器配置放 `%APPDATA%`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    /// 数据根（见 [`default_data_root`]：Windows 在游戏目录同级，macOS 在「文稿」下）。
    pub root: PathBuf,
    /// 唯一临时目录：`<root>/temp`。
    pub temp: PathBuf,
    /// 更新包与解包：`<root>/temp/updates`。
    pub updates: PathBuf,
    /// 工具安装包中转：`<root>/temp/tools`。
    pub tool_downloads: PathBuf,
    /// WebView2 安装包：`<root>/temp/webview2`。
    pub webview2_download: PathBuf,
    /// 已安装的工具：`<root>/tools`。
    pub tools: PathBuf,
    /// 日志：`<root>/logs`。
    pub logs: PathBuf,
}

impl DataPaths {
    /// 只算路径，不碰磁盘。
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let temp = root.join("temp");
        Self {
            updates: temp.join("updates"),
            tool_downloads: temp.join("tools"),
            webview2_download: temp.join("webview2"),
            tools: root.join("tools"),
            logs: root.join("logs"),
            temp,
            root,
        }
    }

    /// 建好整套目录。
    pub fn ensure(&self) -> std::io::Result<()> {
        for dir in [
            &self.root,
            &self.temp,
            &self.updates,
            &self.tool_downloads,
            &self.webview2_download,
            &self.tools,
            &self.logs,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    /// 清空临时目录（启动时调用）；返回删除的条目数。
    ///
    /// 三个固定子目录保留、只清内容，解包用的 `unpack-*` 整项删除。
    /// 这些内容要么已经装完，要么只在本次进程内有效，重启后都不再需要。
    pub fn sweep_temp(&self) -> std::io::Result<usize> {
        let mut removed = 0;
        for dir in [&self.updates, &self.tool_downloads, &self.webview2_download] {
            removed += clear_contents(dir)?;
        }

        let Ok(entries) = std::fs::read_dir(&self.temp) else {
            return Ok(removed);
        };
        let reserved = [&self.updates, &self.tool_downloads, &self.webview2_download];
        for entry in entries.flatten() {
            let path = entry.path();
            if reserved.contains(&&path) {
                continue;
            }
            let result = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            if result.is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// 清掉历史版本留在数据根里的目录（`updates/`、`webview2/`）；返回删除的个数。
    pub fn remove_legacy_dirs(&self) -> usize {
        ["updates", "webview2"]
            .iter()
            .filter(|name| {
                let path = self.root.join(name);
                path.is_dir() && std::fs::remove_dir_all(&path).is_ok()
            })
            .count()
    }
}

/// 数据根下的布局（只算路径）。
pub fn data_paths(installation_root: &Path) -> DataPaths {
    DataPaths::new(default_data_root(installation_root))
}

/// 数据根的结论：最终使用哪个目录、是否发生过迁移、给用户看的说明。
#[derive(Debug, Clone)]
pub struct DataRootPlan {
    /// 实际使用的数据根 —— 永远是 [`default_data_root`] 算出来的那个（或用户配置的）。
    pub root: PathBuf,
    /// 迁移源（仅当存在时给出）：exe 同级的 `data/`，mac 上还可能是历史默认根。
    pub legacy: Option<PathBuf>,
    /// 是否实际完成了数据迁移。
    pub migrated: bool,
    /// 给日志 / 界面的一句话说明。
    pub note: String,
}

/// 首次导入前可能只有存档和开关。这些数据不可当成迁移残留移走。
///
/// 不能只看目录是否存在：跨盘迁移中途断电会在新根留下**不完整**目录，
/// 若把它当完整库使用，界面上会显示「库空了」，而完整数据仍在旁边。
fn is_complete(root: &Path) -> bool {
    root.is_dir()
        && (root.join("library.json").is_file()
            || ["saves", "save-games", "save-original"]
                .iter()
                .any(|name| match std::fs::read_dir(root.join(name)) {
                    Ok(mut entries) => entries.next().is_some(),
                    Err(err) => err.kind() != std::io::ErrorKind::NotFound,
                }))
}

/// 搬迁中转目录：先整体移动到这里，成功后再改名到位 —— 改名是原子的。
pub(super) fn partial_root(root: &Path) -> PathBuf {
    let mut name = root.as_os_str().to_os_string();
    name.push(".partial");
    PathBuf::from(name)
}

/// 给未完成的数据找一个不重名的落脚目录（`<root>.incomplete`、`-2`…）。
fn parked_root(root: &Path) -> PathBuf {
    for n in 0..1000 {
        let mut name = root.as_os_str().to_os_string();
        name.push(if n == 0 {
            ".incomplete".to_string()
        } else {
            format!(".incomplete-{n}")
        });
        let candidate = PathBuf::from(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    let mut name = root.as_os_str().to_os_string();
    name.push(".incomplete-old");
    PathBuf::from(name)
}

/// 清掉一个目录里的所有条目，目录本身保留；目录不存在就当作已经干净。
fn clear_contents(dir: &Path) -> std::io::Result<usize> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(0);
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let result = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        if result.is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// macOS 默认根的决定：`<文稿>/Miyin Launcher` 建得出来就用它；
/// 建不出来（多半是系统弹窗点了「不允许」）退到 `fallback`（Application Support 下同名）。
/// 返回（根，给日志的前缀）；前缀为空表示没退路。
#[cfg(target_os = "macos")]
fn mac_root_choice(
    documents: Option<&Path>,
    fallback: Option<&Path>,
    installation_root: &Path,
) -> (PathBuf, String) {
    match mac_data_root(documents) {
        Some(candidate) if std::fs::create_dir_all(&candidate).is_ok() => {
            (candidate, String::new())
        }
        Some(candidate) => {
            let root = fallback.map_or_else(|| candidate.clone(), Path::to_path_buf);
            let note = format!(
                "「文稿」目录不可写（可能未授权访问），数据放到 {}；",
                root.display()
            );
            (root, note)
        }
        None => (data_root(installation_root), String::new()),
    }
}

/// 决定数据根，并在需要时迁移已有数据（exe 旁的 `data/`、mac 上的历史默认根）。
///
/// `configured` 是用户在设置里选定的数据目录：指定后直接使用（不迁移、不触碰游戏目录），
/// 启动器与数据可放在任意位置。未指定时使用 [`default_data_root`]。
/// 新根是不完整目录（有用户内容但没有 `library.json`）时先移到 `<root>.incomplete` 留证再重试迁移 ——
/// 跨盘迁移中途留下的不完整目录不能当完整库用，否则界面上整个库会消失。
/// 空目录和仅含骨架目录、空存档锁文件的根不算不完整：那只是尚未导入过内容，
/// 若把它们也移开，每次启动都会多出一个 `.incomplete`。
///
/// 迁移先落到 `<root>.partial`，完成后再**改名**到位 —— 改名是原子的，
/// 所以中途断电只会留下一个 `.partial`，下一次启动会被认出来并继续完成。
pub fn resolve_data_root(
    installation_root: &Path,
    executable: &Path,
    configured: Option<&Path>,
) -> DataRootPlan {
    #[cfg(target_os = "macos")]
    let plan = resolve_data_root_with(
        dirs::document_dir().as_deref(),
        mac_fallback_root().as_deref(),
        installation_root,
        executable,
        configured,
    );
    #[cfg(not(target_os = "macos"))]
    let plan = resolve_data_root_with(None, None, installation_root, executable, configured);
    plan
}

/// [`resolve_data_root`] 的本体。`documents` / `fallback` 是 mac 的「文稿」与退路目录，测试里指到临时目录。
pub(crate) fn resolve_data_root_with(
    documents: Option<&Path>,
    fallback: Option<&Path>,
    installation_root: &Path,
    executable: &Path,
    configured: Option<&Path>,
) -> DataRootPlan {
    // 用户指定了数据目录：直接使用，不做任何迁移；该目录属于用户，启动器不应改动其他位置。
    if let Some(root) = configured.filter(|path| !path.as_os_str().is_empty()) {
        return DataRootPlan {
            root: root.to_path_buf(),
            legacy: None,
            migrated: false,
            note: format!("使用自定义数据目录 {}", root.display()),
        };
    }

    #[cfg(target_os = "macos")]
    let (root, mut note_prefix) = mac_root_choice(documents, fallback, installation_root);
    #[cfg(not(target_os = "macos"))]
    let (root, mut note_prefix) = (data_root(installation_root), String::new());
    #[cfg(not(target_os = "macos"))]
    let _ = (documents, fallback);

    // 历史遗留的 `<root>.incomplete*`：只剩骨架的直接清除，含用户数据的保留（见 sweep_skeleton_parked_roots）。
    let swept = sweep_skeleton_parked_roots(&root);
    #[cfg(target_os = "macos")]
    let swept = {
        // 未完成的数据曾停在原根旁边（/Applications 里），只剩骨架的一并清掉。
        let old = data_root(installation_root);
        swept
            + if old == root {
                0
            } else {
                sweep_skeleton_parked_roots(&old)
            }
    };
    if swept > 0 {
        note_prefix = format!("{note_prefix}清掉了 {swept} 个只剩骨架的 .incomplete 目录；");
    }

    // 迁移源：exe 同级的 `data/`（Windows 绿色版）。mac 上还可能存在历史默认根（游戏同级那份）：
    // 装着用户数据才迁移，只剩骨架则视为启动器自建的空壳并清理，避免残留在 /Applications。
    let legacy = legacy_root(executable);
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut legacy = legacy.is_dir().then_some(legacy);
    #[cfg(target_os = "macos")]
    if legacy.is_none() {
        let old = data_root(installation_root);
        if old != root && old.is_dir() {
            if has_user_content(&old, RootKind::Historical) {
                legacy = Some(old);
            } else {
                let _ = std::fs::remove_dir_all(&old);
            }
        }
    }

    // 新根已是完整库：直接使用，源数据不做任何改动。
    // **这一步必须排在触碰 .partial 之前**：多实例同时运行时，其他实例正在写的中转目录不应被移走。
    if is_complete(&root) {
        return DataRootPlan {
            note: if legacy.is_some() {
                let old = legacy
                    .as_deref()
                    .map_or_else(String::new, |path| path.display().to_string());
                format!(
                    "{note_prefix}当前使用数据目录 {}（旧数据 {old} 未改动）",
                    root.display()
                )
            } else {
                format!("{note_prefix}数据目录 {}", root.display())
            },
            root,
            legacy,
            migrated: false,
        };
    }

    // 迁移中断留下的中转目录、或不完整的目录，先移开（**保留**）再重试。
    // 只把「有用户内容的目录」和「挡路的文件」算不完整 —— **空目录和只有骨架的不算**（那只是还没导入过内容），
    // 否则每次启动都会多出一个 .incomplete。
    let partial = partial_root(&root);
    let mut leftover: Option<PathBuf> = None;

    // 迁移中断留下的中转目录要**先改名到位** —— 里面装的可能是真数据
    // （legacy -> .partial 成功后、.partial -> root 这一步失败时，旧目录已经不存在，
    // 数据全在中转目录里；按「不完整」停掉会让用户的库留在原地）。
    if partial.is_dir() && crate::platform::move_path(&partial, &root).is_err() {
        let parked = parked_root(&root);
        if crate::platform::move_path(&partial, &parked).is_ok() {
            leftover = Some(parked);
        }
    }

    // 不完整目录（有用户内容但没有 library.json）也移开 —— 空目录 / 只有骨架的不算。
    if root.exists()
        && (!root.is_dir() || (has_user_content(&root, RootKind::Current) && !is_complete(&root)))
    {
        let parked = parked_root(&root);
        if crate::platform::move_path(&root, &parked).is_ok() {
            leftover = Some(parked);
        }
    }

    let note_prefix = format!(
        "{note_prefix}{}",
        leftover
            .as_ref()
            .map(|parked| {
                format!(
                    "上次的数据目录迁移未完成，残留内容位于 {}；",
                    parked.display()
                )
            })
            .unwrap_or_default()
    );

    let Some(legacy_path) = legacy else {
        return DataRootPlan {
            note: format!("{note_prefix}数据目录 {}", root.display()),
            root,
            legacy: None,
            migrated: false,
        };
    };

    // 先移动到 .partial，成功后再改名到位
    let partial = partial_root(&root);
    let moved = crate::platform::move_path(&legacy_path, &partial)
        .and_then(|()| crate::platform::move_path(&partial, &root));
    match moved {
        Ok(()) => DataRootPlan {
            note: format!(
                "{note_prefix}已把 {} 迁到 {}",
                legacy_path.display(),
                root.display()
            ),
            root,
            legacy: Some(legacy_path),
            migrated: true,
        },
        Err(error) => DataRootPlan {
            note: format!(
                "{note_prefix}迁移数据目录失败（{error}），请稍后重试；数据仍位于 {}",
                legacy_path.display()
            ),
            root,
            legacy: Some(legacy_path),
            migrated: false,
        },
    }
}
