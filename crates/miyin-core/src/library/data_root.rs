//! 数据根：Windows 固定在星际争霸安装目录的同级、macOS 在「文稿」下的一个总文件夹，附旧目录迁移。
//!
//! 数据根**只有一处可去**（见 [`default_data_root`]）。Windows 写不进去算权限问题，由调用方提权
//! （见 `docs/design/storage-and-elevation.md`），不设"不可写就退回 exe 旁边"的退路 ——
//! 那条路会让同一台机器的几个启动器实例各持一份库。

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::safety::is_link;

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

enum RootContents {
    Skeleton,
    WithEmptySaveLock,
    Other,
}

fn is_plain_directory(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|meta| meta.is_dir() && !is_link(&meta))
}

/// 改名不能改变链接指向，或随目标目录的留存操作把链接所指的库一起移走。
fn can_move_legacy_link(link: &Path, root: &Path, partial: &Path) -> bool {
    let Ok(path) = link.read_link() else {
        return false;
    };
    let Some(parent) = root.parent() else {
        return false;
    };
    if path.is_relative() && link.parent() != Some(parent) {
        return false;
    }
    let raw = parent.join(path);
    let Ok(target) = crate::safety::resolve(link) else {
        return false;
    };
    // 根外的链接也可能经过即将移开的目录。只信任与目标父目录共享的祖先，
    // 从路径分叉处到旧库之间不允许再经由链接或 Windows 重解析点。
    is_complete(link)
        && raw
            .ancestors()
            .take_while(|part| !parent.starts_with(part))
            .all(is_plain_directory)
        && [root, partial].into_iter().all(|path| {
            if path == link {
                return true;
            }
            crate::safety::resolve(path).is_ok_and(|dir| {
                !target.starts_with(&dir)
                    && !dir.starts_with(&target)
                    && !raw
                        .ancestors()
                        .any(|ancestor| crate::safety::resolve(ancestor).is_ok_and(|p| p == dir))
            })
        })
}

fn root_entry(name: &std::ffi::OsStr, meta: &fs::Metadata) -> RootContents {
    if is_link(meta) {
        return RootContents::Other;
    }
    match name.to_str() {
        Some("saves.lock") if meta.is_file() && meta.len() == 0 => RootContents::WithEmptySaveLock,
        Some(name) if meta.is_dir() && SKELETON_DIRS.contains(&name) => RootContents::Skeleton,
        _ => RootContents::Other,
    }
}

/// 仅普通启动可复用带空锁的骨架。历史目录只有明确不含锁和其他条目时才允许清理。
fn root_contents(root: &Path) -> io::Result<RootContents> {
    let meta = root.symlink_metadata()?;
    if !meta.is_dir() || is_link(&meta) {
        return Ok(RootContents::Other);
    }
    let mut contents = RootContents::Skeleton;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        // DirEntry::metadata 不跟随链接，枚举或读取属性失败时不能把目录判为空壳。
        match root_entry(&entry.file_name(), &entry.metadata()?) {
            RootContents::Skeleton => {}
            RootContents::WithEmptySaveLock => contents = RootContents::WithEmptySaveLock,
            RootContents::Other => return Ok(RootContents::Other),
        }
    }
    Ok(contents)
}

/// 迁移时移开的骨架里也可能有工具和日志。逐级只删空目录，绝不递归删除文件。
fn remove_empty_skeleton(root: &Path) -> bool {
    if !matches!(root_contents(root), Ok(RootContents::Skeleton)) {
        return false;
    }
    let paths = DataPaths::new(root);
    if paths.check_temp_dirs().is_err() {
        return false;
    }
    let remove_empty = |dir: &Path| match fs::remove_dir(dir) {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    };
    paths.temp_subdirs().into_iter().all(remove_empty)
        && SKELETON_DIRS
            .iter()
            .all(|name| remove_empty(&root.join(name)))
        && fs::remove_dir(root).is_ok()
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
            parked.is_dir() && remove_empty_skeleton(&parked)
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

    fn temp_subdirs(&self) -> [&Path; 3] {
        [&self.updates, &self.tool_downloads, &self.webview2_download]
    }

    /// 父目录先于子目录检查。即使创建目录失败，桌面端仍会调用清理，两个入口都需校验。
    fn check_temp_dirs(&self) -> io::Result<()> {
        for dir in std::iter::once(self.temp.as_path()).chain(self.temp_subdirs()) {
            match dir.symlink_metadata() {
                Ok(meta) if meta.is_dir() && !is_link(&meta) => {}
                Ok(_) => {
                    return Err(io::Error::other(format!(
                        "临时目录不是普通目录，请检查路径：{}",
                        dir.display()
                    )));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// 建好整套目录。
    pub fn ensure(&self) -> std::io::Result<()> {
        self.check_temp_dirs()?;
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
        self.check_temp_dirs()?;
        let mut removed = 0;
        let reserved = self.temp_subdirs();
        for dir in reserved {
            removed += clear_contents(dir)?;
        }

        let Ok(entries) = std::fs::read_dir(&self.temp) else {
            return Ok(removed);
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if reserved.contains(&path.as_path()) {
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

/// 同级目录只做改名。失败时保留原件，禁止退回到向既有目录复制并覆盖。
fn park_root(root: &Path, source: &Path, note: &mut String) -> io::Result<()> {
    for n in 0..=1000 {
        let mut name = root.as_os_str().to_os_string();
        name.push(match n {
            0 => ".incomplete".to_string(),
            1000 => ".incomplete-old".to_string(),
            _ => format!(".incomplete-{n}"),
        });
        let candidate = PathBuf::from(name);
        match candidate.symlink_metadata() {
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::rename(source, &candidate)?;
        note.push_str(&format!(
            "未完成初始化的数据目录已保留在 {}；",
            candidate.display()
        ));
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "没有可用的数据留存目录，请检查历史迁移记录",
    ))
}

/// 普通启动可复用初始化目录。迁移或恢复必须先腾出目标，避免覆盖其中的工具和日志。
fn prepare_root(root: &Path, incoming: bool, note: &mut String) -> io::Result<()> {
    let meta = match root.symlink_metadata() {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if meta.is_dir() && !is_link(&meta) {
        if incoming {
            // macOS 探测文稿目录时可能已经建好空根，只移除确实为空的目录。
            if fs::read_dir(root)?.next().transpose()?.is_none() {
                return fs::remove_dir(root);
            }
        } else if !matches!(root_contents(root)?, RootContents::Other)
            && DataPaths::new(root).check_temp_dirs().is_ok()
        {
            return Ok(());
        }
    }
    park_root(root, root, note)
}

/// 只在跨卷迁移中断、两边都有库时核对。工具和日志可独立变化，不能据此判断战役或存档是否完整。
fn covers_library(candidate: &Path, source: &Path) -> io::Result<bool> {
    let mut pending = vec![(source.to_owned(), candidate.to_owned())];
    while let Some((from, to)) = pending.pop() {
        for entry in fs::read_dir(&from)? {
            let entry = entry?;
            let original = entry.metadata()?;
            if from == source
                && !matches!(
                    root_entry(&entry.file_name(), &original),
                    RootContents::Other
                )
            {
                continue;
            }
            let path = to.join(entry.file_name());
            let copy = match path.symlink_metadata() {
                Ok(meta) => meta,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error),
            };
            if is_link(&original) || is_link(&copy) {
                return Ok(false);
            }
            if original.is_dir() && copy.is_dir() {
                pending.push((entry.path(), path));
            } else if !original.is_file()
                || !copy.is_file()
                || original.len() != copy.len()
                || !crate::platform::same_file_contents(&entry.path(), &path)?
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// 复制时中断通常是旧源更全，清理源目录时中断则可能是中转副本更全。
fn should_recover(partial: &Path, legacy: Option<&Path>) -> io::Result<bool> {
    let Some(old) = legacy else {
        return Ok(is_complete(partial) || !matches!(root_contents(partial)?, RootContents::Other));
    };
    if !is_complete(partial) {
        return Ok(false);
    }
    if !is_complete(old) || covers_library(partial, old)? {
        return Ok(true);
    }
    if covers_library(old, partial)? {
        return Ok(false);
    }
    Err(io::Error::other(format!(
        "旧库 {} 与中转目录 {} 的内容冲突，已保留两份原件，请核对后选择数据目录",
        old.display(),
        partial.display()
    )))
}

/// 先把迁移源放到目标同级，再腾出当前根。跨卷移动失败时当前根仍在原位。
fn prepare_migration(
    root: &Path,
    partial: &Path,
    legacy: Option<&Path>,
    note: &mut String,
) -> crate::error::Result<bool> {
    let linked_source = legacy.is_some_and(|old| !is_plain_directory(old));
    if let Some(old) = legacy.filter(|_| linked_source)
        && !can_move_legacy_link(old, root, partial)
    {
        return Err(io::Error::other(format!(
            "旧库链接 {} 的目标与迁移路径重叠、经过其他链接或不可用，请核对链接指向",
            old.display()
        ))
        .into());
    }
    let mut recover = false;
    match partial.symlink_metadata() {
        Ok(meta) => {
            if is_link(&meta) && !can_move_legacy_link(partial, root, partial) {
                return Err(io::Error::other(format!(
                    "中转链接 {} 无法安全恢复，请核对链接指向",
                    partial.display()
                ))
                .into());
            }
            recover = partial.is_dir() && should_recover(partial, legacy)?;
            if !recover {
                park_root(root, partial, note)?;
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    if let Some(old) = legacy.filter(|_| !recover) {
        if linked_source {
            // 只移动目录项，不能跨卷复制或删除链接指向的库。
            fs::rename(old, partial)?;
        } else {
            crate::platform::move_path(old, partial)?;
        }
    }
    prepare_root(root, recover || legacy.is_some(), note)?;
    if recover || legacy.is_some() {
        fs::rename(partial, root)?;
    }
    Ok(!recover && legacy.is_some())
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
    resolve_for_platform(installation_root, executable, configured).into_plan()
}

/// 保留旧解析接口提供的诊断信息，桌面启动还需区分是否能安全地创建与清理目录。
pub(crate) enum RootResolution {
    Ready(DataRootPlan),
    Blocked(DataRootPlan),
}

impl RootResolution {
    pub(crate) fn into_plan(self) -> DataRootPlan {
        match self {
            Self::Ready(plan) | Self::Blocked(plan) => plan,
        }
    }

    pub(crate) fn for_startup(self) -> Result<DataRootPlan, String> {
        match self {
            Self::Ready(plan) => Ok(plan),
            Self::Blocked(plan) => Err(plan.note),
        }
    }
}

impl DataRootPlan {
    /// 桌面启动入口。迁移冲突或目录重叠时，在任何启动清理之前返回错误。
    pub fn for_startup(
        installation_root: &Path,
        executable: &Path,
        configured: Option<&Path>,
    ) -> Result<Self, String> {
        resolve_for_platform(installation_root, executable, configured).for_startup()
    }
}

fn resolve_for_platform(
    installation_root: &Path,
    executable: &Path,
    configured: Option<&Path>,
) -> RootResolution {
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
) -> RootResolution {
    // 用户指定了数据目录：直接使用，不做任何迁移；该目录属于用户，启动器不应改动其他位置。
    if let Some(root) = configured.filter(|path| !path.as_os_str().is_empty()) {
        return RootResolution::Ready(DataRootPlan {
            root: root.to_path_buf(),
            legacy: None,
            migrated: false,
            note: format!("使用自定义数据目录 {}", root.display()),
        });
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
        if old != root && is_plain_directory(&old) {
            match root_contents(&old) {
                Ok(RootContents::Skeleton) => {
                    remove_empty_skeleton(&old);
                }
                Ok(_) => legacy = Some(old),
                Err(error) => {
                    note_prefix.push_str(&format!("旧数据目录读取失败，已保留原件（{error}）；"))
                }
            }
        }
    }

    // 新根已是完整库：直接使用，源数据不做任何改动。
    // **这一步必须排在触碰 .partial 之前**：多实例同时运行时，其他实例正在写的中转目录不应被移走。
    if is_complete(&root) {
        return RootResolution::Ready(DataRootPlan {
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
        });
    }

    let partial = partial_root(&root);
    match prepare_migration(&root, &partial, legacy.as_deref(), &mut note_prefix) {
        Ok(migrated) => {
            let note = match &legacy {
                Some(old) if migrated => format!(
                    "{note_prefix}已把 {} 迁到 {}",
                    old.display(),
                    root.display()
                ),
                _ => format!("{note_prefix}数据目录 {}", root.display()),
            };
            RootResolution::Ready(DataRootPlan {
                root,
                legacy,
                migrated,
                note,
            })
        }
        Err(error) => {
            let note = format!(
                "{note_prefix}数据目录准备失败（{error}）。请核对 {} 和 {} 后重试。",
                root.display(),
                partial.display()
            );
            RootResolution::Blocked(DataRootPlan {
                root,
                legacy,
                migrated: false,
                note,
            })
        }
    }
}
