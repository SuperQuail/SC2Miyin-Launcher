//! 准备内嵌 7-Zip 命令行版（LGPL-2.1+），供 core 读写归档。
//!
//! 资产释放到 `<数据根>/tools/7zip-<版本>-cli/`（Windows）或
//! `…-mac/`（macOS），失败时依次试用户数据目录和 %TEMP% 下同名目录，
//! 通过 `register_program` 把自检通过的控制台版注册给 core。
//! 三个候选都无法运行时才探测系统安装的命令行版。
//!
//! 许可：7-Zip 是 LGPL-2.1+，随包附带 License.txt。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use miyin_core::library::DataPaths;

const VERSION: &str = "2409";
/// 内嵌的 7-Zip 控制台程序名：Windows 是 7z.exe（配 7z.dll），macOS 是 7zz 单体。
#[cfg(windows)]
const CONSOLE_NAME: &str = "7z.exe";
#[cfg(not(windows))]
const CONSOLE_NAME: &str = "7zz";
/// 候选目录的后缀：Windows 沿用 -cli；macOS 用 -mac，避免和 Windows 的目录混淆。
#[cfg(windows)]
const DIR_SUFFIX: &str = "-cli";
#[cfg(not(windows))]
const DIR_SUFFIX: &str = "-mac";
/// `7z i` 正常几十毫秒就结束；等这么久还没退出就算跑不起来。
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// 启动时定下的数据路径（7-Zip 解到 `<数据根>/tools`）。
static PATHS: OnceLock<DataPaths> = OnceLock::new();
/// 解压工具日志：`<数据根>/logs/sevenzip.log`。
static LOG: OnceLock<PathBuf> = OnceLock::new();

/// 归档工具的准备与修复日志。
fn log_line(text: &str) {
    // 数据根写不进去时日志也落不下来：再兜底写一份到 %LOCALAPPDATA%，至少留得下原因。
    for path in [LOG.get().cloned(), local_appdata_log()]
        .into_iter()
        .flatten()
    {
        if append_line(&path, text) {
            return;
        }
    }
}

/// 数据根写不进去时的日志兜底位置。
#[cfg(windows)]
fn local_appdata_log() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| {
        PathBuf::from(base)
            .join("net.miyin.launcher")
            .join("sevenzip-tool.log")
    })
}

/// 非 Windows 的日志兜底：临时目录。
#[cfg(not(windows))]
fn local_appdata_log() -> Option<PathBuf> {
    Some(
        std::env::temp_dir()
            .join("net.miyin.launcher")
            .join("sevenzip-tool.log"),
    )
}

/// 日志落在哪：界面要知道去哪个文件看。
fn log_path() -> String {
    LOG.get()
        .cloned()
        .or_else(local_appdata_log)
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "sevenzip-tool.log".to_string())
}

/// 往 `path` 末尾追加一行；目录 / 文件写不了就返回 false，由调用方换下一个位置。
fn append_line(path: &Path, text: &str) -> bool {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return false;
    };
    use std::io::Write;
    writeln!(file, "{text}").is_ok()
}

struct Asset {
    name: &'static str,
    bytes: &'static [u8],
}

#[cfg(windows)]
const ASSETS: &[Asset] = &[
    Asset {
        name: "7z.exe",
        bytes: include_bytes!("../assets/7zip/7z.exe"),
    },
    Asset {
        name: "7z.dll",
        bytes: include_bytes!("../assets/7zip/7z.dll"),
    },
    Asset {
        name: "License.txt",
        bytes: include_bytes!("../assets/7zip/License.txt"),
    },
    Asset {
        name: "readme.txt",
        bytes: include_bytes!("../assets/7zip/readme.txt"),
    },
];

/// macOS：7zz 单体二进制（universal，x86_64 + arm64）+ 随包许可。
/// 来源与校验和见 docs/third-party.md。
#[cfg(not(windows))]
const ASSETS: &[Asset] = &[
    Asset {
        name: "7zz",
        bytes: include_bytes!("../assets/7zip-mac/7zz"),
    },
    Asset {
        name: "License.txt",
        bytes: include_bytes!("../assets/7zip-mac/License.txt"),
    },
    Asset {
        name: "readme.txt",
        bytes: include_bytes!("../assets/7zip-mac/readme.txt"),
    },
];

/// 进程内已经准备成功的那一份。**失败不缓存**：杀毒软件正在扫描时失败一次，
/// 不该让整场会话都导不进包；「诊断并修复」也靠这条真的从头来一遍。
static CACHE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn cache() -> MutexGuard<'static, Option<PathBuf>> {
    CACHE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// 首次调用时把内嵌的 7-Zip 解出来；之后复用。
fn ensure() -> Result<PathBuf, String> {
    let cached = cache().clone();
    if let Some(zip) = cached {
        return Ok(zip);
    }
    let zip = prepare()?;
    let mut slot = cache();
    *slot = Some(zip.clone());
    Ok(zip)
}

/// 解压工具的候选目录：**都是我们自己的位置**，按「可写概率」从高到低。
///
/// 使用独立的 CLI 目录，旧版本的 GUI 工具会留在原目录。
fn candidates(paths: &DataPaths) -> Vec<PathBuf> {
    let suffix = format!("7zip-{VERSION}{DIR_SUFFIX}");
    let mut list = vec![paths.tools.join(&suffix)];
    #[cfg(windows)]
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        list.push(
            PathBuf::from(base)
                .join("net.miyin.launcher")
                .join("tools")
                .join(&suffix),
        );
    }
    list.push(
        std::env::temp_dir()
            .join("net.miyin.launcher")
            .join("tools")
            .join(&suffix),
    );
    list
}

/// 依次试候选目录，返回第一个就绪的控制台路径；全失败时带回每个目录的原因。
///
/// 解压与自检由调用方注入：这样「第一个目录不可写就选第二个」可以脱离磁盘测。
fn pick(
    candidates: &[PathBuf],
    mut attempt: impl FnMut(&Path) -> Result<PathBuf, String>,
) -> Result<PathBuf, Vec<String>> {
    let mut errors = Vec::new();
    for dir in candidates {
        match attempt(dir) {
            Ok(console) => return Ok(console),
            Err(error) => errors.push(format!("{}：{error}", dir.display())),
        }
    }
    Err(errors)
}

fn prepare() -> Result<PathBuf, String> {
    let Some(paths) = PATHS.get() else {
        return Err("启动流程未提供数据根，无法释放内置 7-Zip".to_string());
    };
    match pick(&candidates(paths), attempt_into) {
        Ok(console) => {
            // 注册进 core，而不是写环境变量：运行时的「诊断并修复」可能重解到另一个目录，
            // 那时改环境变量是 unsafe（别的线程可能正在读），改注册不是。
            miyin_core::archive::register_program(&console);
            log_line(&format!("内嵌 7-Zip 就绪：{}", console.display()));
            Ok(console)
        }
        Err(errors) => {
            for error in &errors {
                log_line(&format!("内嵌 7-Zip 候选不可用：{error}"));
            }
            // 三个位置都实测起不来，才退到本机装的 7-Zip：这是「我方这份被拦住」的证据，
            // 不是猜测，所以不算把「程序坏了」伪装成「用户没装 7-Zip」。
            if let Some(console) = system_install().filter(|path| probe(path).is_ok()) {
                miyin_core::archive::register_program(&console);
                log_line(&format!(
                    "内置 7-Zip 无法启动，改用本机安装的：{}",
                    console.display()
                ));
                return Ok(console);
            }
            let message = failure_message(&errors);
            log_line(&message);
            Err(message)
        }
    }
}

/// 本机安装的 7-Zip（内置那份跑不起来时的退路）。
///
/// 只做「找得到」这一步；能不能跑由调用方 probe 实测。
#[cfg(windows)]
fn system_install() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join("7-Zip").join("7z.exe"))
        .collect();
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|dir| dir.join("7z.exe")));
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// macOS 的退路：Homebrew 或 PATH 里的 7zz / 7z。
#[cfg(not(windows))]
fn system_install() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = ["/opt/homebrew/bin/7zz", "/usr/local/bin/7zz"]
        .iter()
        .map(PathBuf::from)
        .collect();
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(
            std::env::split_paths(&path).flat_map(|dir| ["7zz", "7z"].map(|name| dir.join(name))),
        );
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// 这个 7z.exe 是不是我们自己释放出来的那一份。
fn is_ours(console: &Path) -> bool {
    PATHS
        .get()
        .map(|paths| candidates(paths).iter().any(|dir| console.starts_with(dir)))
        .unwrap_or(false)
}

/// 全失败时给用户的那句话：试过哪些目录、日志在哪、下一步能做什么。
///
/// **不要**建议「把启动器挪到可写目录」：数据根固定在游戏安装目录同级（AGENTS 14.1），
/// 挪 exe 改不了它写不写得进去。
fn failure_message(errors: &[String]) -> String {
    format!(
        "内置 7-Zip 无法启动，本机也没有可替代的 7-Zip。已尝试的目录：{}。\
         可在「设置 → 可选工具」中选择「诊断修复」重试；若仍失败，需将启动器与数据目录 \
         miyin_launcher_data 加入安全软件白名单，或安装官方 7-Zip 后使用「修复」使其接管。日志：{}",
        errors.join("；"),
        log_path()
    )
}

/// 解出 + 自检；同一目录失败就整体删掉重来一次，仍失败才把原因交给调用方换下一个候选。
///
/// 杀毒软件可能在文件写完的瞬间把它清掉或锁住，所以第二步连 .ready 与半套文件一起
/// 删干净 —— 半个副本留下来，下一次启动会误以为它是好的。
fn attempt_into(dir: &Path) -> Result<PathBuf, String> {
    match extract_into(dir).and_then(|console| probe(&console)) {
        Ok(console) => Ok(console),
        Err(first) => {
            // 只摘掉就绪标记、不删目录：缺文件的副本会被整体重写，而完好的老副本
            // 不会因为一次误判（杀软扫描导致 5 秒超时）被我们连根删掉。
            let _ = std::fs::remove_file(dir.join(".ready"));
            extract_into(dir)
                .and_then(|console| probe(&console))
                .map_err(|second| format!("{first}；重新解压后仍失败：{second}"))
        }
    }
}

/// 解出来的这份真能跑吗：7z.dll 在、`7z i` 能退出（超时算失败）。
///
/// 文件在 ≠ 能用：被杀软隔离时可能只剩一个启动就被拦下的壳。
fn probe(console: &Path) -> Result<PathBuf, String> {
    #[cfg(windows)]
    if !console.with_file_name("7z.dll").is_file() {
        return Err("7z.dll 缺失".to_string());
    }
    #[cfg(not(windows))]
    let _ = console;
    let size = std::fs::metadata(console)
        .map(|meta| meta.len())
        .unwrap_or(0);
    let expected = asset_size("7z.exe");
    let mut command = Command::new(console);
    command
        .arg("i")
        // 当前目录跟着进程走：更新脚本会把启动器从 temp/ 拉起来，那个目录随后被清空，
        // 进程的当前目录就失效了 —— 这时 CreateProcess 报的正是「找不到指定的文件」。
        .current_dir(console.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    miyin_core::platform::hide_console(&mut command);
    let mut child = command.spawn().map_err(|error| {
        let hint = if size == expected {
            "；文件大小正常，执行可能被安全软件拦截"
        } else {
            "；文件大小异常，可能已被截断或隔离"
        };
        format!("{CONSOLE_NAME} 无法启动（{size} 字节，应为 {expected}）{hint}：{error}")
    })?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(console.to_path_buf()),
            Ok(Some(status)) => return Err(format!("7z i 退出码 {status}")),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("7z i 超时".to_string());
            }
            Err(error) => return Err(format!("等待 {CONSOLE_NAME} 失败：{error}")),
        }
    }
}

/// 资产表里这一项应该是多少字节。
fn asset_size(name: &str) -> u64 {
    ASSETS
        .iter()
        .find(|asset| asset.name == name)
        .map(|asset| asset.bytes.len() as u64)
        .unwrap_or(0)
}

/// 把一份资产写到 `dir`：**字节数对得上才算写好**。
///
/// 只看「文件在不在」不够 —— 被杀毒软件隔离时常常留下 0 字节的占位：文件在、`.ready` 也在，
/// 于是永远跳过它，界面显示「就绪」，一运行就是「找不到指定的文件」。
fn write_asset(dir: &Path, asset: &Asset) -> Result<(), String> {
    let path = dir.join(asset.name);
    let expected = asset.bytes.len() as u64;
    if std::fs::metadata(&path).map(|meta| meta.len()).ok() == Some(expected) {
        return Ok(());
    }
    std::fs::write(&path, asset.bytes).map_err(|e| format!("写入 {} 失败：{e}", asset.name))?;
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() == expected => Ok(()),
        Ok(meta) => Err(format!(
            "{} 写入后仅 {} 字节（应为 {expected}），可能已被安全软件隔离",
            asset.name,
            meta.len()
        )),
        Err(error) => Err(format!("{} 写入后无法读取：{error}", asset.name)),
    }
}

/// 把内嵌的 7-Zip 解到 `dir`；写不进去（只读 / 权限不足）时返回原因，由调用方换下一个候选。
///
/// 逐项按字节数核对：内容不对就重写，所以残缺的、被隔离过的旧副本能自己修好。
fn extract_into(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("建目录失败：{e}"))?;
    for asset in ASSETS {
        write_asset(dir, asset)?;
    }
    // 老版本靠这个标记决定「跳过重写」；现在改成比字节数了，留着只为别让旧目录多一个陌生文件。
    let _ = std::fs::write(dir.join(".ready"), VERSION.as_bytes());
    let console = dir.join(CONSOLE_NAME);
    #[cfg(not(windows))]
    {
        // 7zz 是直接执行的二进制：写出后必须带执行位（include_bytes 出来的字节没有元数据）
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&console, std::fs::Permissions::from_mode(0o755));
    }
    Ok(console)
}

/// 内置 7-Zip 的诊断结果（IPC 契约：UI 的 `SevenZipStatus`）。
#[derive(Clone, serde::Serialize)]
pub(crate) struct SevenZipStatus {
    /// 现在能不能用（真跑一次 `7z i`）。
    pub ok: bool,
    /// 一行一项的检查结果：结论 → 每个候选目录 → 日志。
    pub checks: Vec<String>,
    /// 可用时的 7z.exe 路径。
    pub console: Option<String>,
    /// 有没有内嵌的「7-Zip 解压工具」窗口（7zFM）；macOS 只有命令行，没有这个。
    pub file_manager: bool,
}

/// 一个候选目录的样子：**逐个文件比字节数**，不是只看在不在。
fn describe(dir: &Path) -> String {
    if !dir.is_dir() {
        return format!("{}：目录不存在", dir.display());
    }
    let mut broken = Vec::new();
    for asset in ASSETS {
        let expected = asset.bytes.len() as u64;
        match std::fs::metadata(dir.join(asset.name)) {
            Ok(meta) if meta.len() == expected => {}
            Ok(meta) => broken.push(format!(
                "{} {} 字节（应为 {expected}）",
                asset.name,
                meta.len()
            )),
            Err(_) => broken.push(format!("{} 缺失", asset.name)),
        }
    }
    if broken.is_empty() {
        return format!("{}：文件齐全", dir.display());
    }
    format!("{}：{}", dir.display(), broken.join("、"))
}

/// 检查 7z.exe 是否可用，并报告各候选目录的文件状态。
fn diagnose() -> SevenZipStatus {
    let result = ensure().and_then(|console| probe(&console));
    let mut checks = Vec::new();
    let console = match &result {
        Ok(console) => {
            checks.push(format!("当前可用：{}", console.display()));
            if !is_ours(console) {
                checks.push("内置副本无法启动，当前使用本机安装的 7-Zip".to_string());
            }
            Some(console.display().to_string())
        }
        Err(error) => {
            checks.push(format!("当前不可用：{error}"));
            None
        }
    };
    match PATHS.get() {
        Some(paths) => checks.extend(candidates(paths).iter().map(|dir| describe(dir))),
        None => checks.push("启动流程未提供数据根".to_string()),
    }
    checks.push(format!("日志：{}", log_path()));
    SevenZipStatus {
        ok: console.is_some(),
        checks,
        console,
        file_manager: cfg!(windows),
    }
}

/// 诊断归档 CLI。尚未就绪时重新尝试准备。
#[tauri::command(async)]
pub(crate) fn diagnose_sevenzip() -> SevenZipStatus {
    diagnose()
}

/// 修复：丢掉进程内的结果，按候选顺序重新解一遍再自检。
///
/// 清掉的是**上次成功**的那份 —— 它可能指向一个已经被删掉、或被杀毒软件隔离的目录。
#[tauri::command(async)]
pub(crate) fn repair_sevenzip() -> SevenZipStatus {
    log_line("repair: 重新准备内置 7-Zip");
    let mut slot = cache();
    *slot = None;
    drop(slot);
    let status = diagnose();
    log_line(&format!(
        "repair: ok={} {}",
        status.ok,
        status.console.as_deref().unwrap_or("（不可用）")
    ));
    status
}

/// 启动入口里调用：失败只记日志，不拦启动（拿不到 7-Zip 时导入才会报错）。
pub(crate) fn prepare_for_startup(paths: &DataPaths) {
    let _ = PATHS.set(paths.clone());
    let _ = LOG.set(paths.logs.join("sevenzip.log"));
    match ensure() {
        Ok(console) => eprintln!("[miyin] 内嵌 7-Zip：{}", console.display()),
        Err(error) => eprintln!("[miyin] 内嵌 7-Zip 不可用：{error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_only_installs_the_cli_bundle() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = dir.path().join("cli");
        let console = extract_into(&target).expect("释放 CLI 资产");
        assert_eq!(console, target.join(CONSOLE_NAME));
        let mut names: Vec<_> = std::fs::read_dir(&target)
            .expect("读取 CLI 目录")
            .map(|entry| entry.expect("读取 CLI 资产").file_name())
            .collect();
        names.sort();
        if cfg!(windows) {
            assert_eq!(
                names,
                [".ready", "7z.dll", "7z.exe", "License.txt", "readme.txt"]
            );
        } else {
            assert_eq!(names, [".ready", "7zz", "License.txt", "readme.txt"]);
        }
    }

    #[test]
    fn upgrade_leaves_the_legacy_gui_directory_alone() {
        let dir = tempfile::tempdir().expect("临时目录");
        let paths = DataPaths::new(dir.path().to_path_buf());
        let legacy = paths.tools.join("7zip-2605");
        std::fs::create_dir_all(&legacy).expect("创建历史工具目录");
        let gui = legacy.join("7zFM.exe");
        std::fs::write(&gui, b"legacy GUI fixture").expect("写入测试替身");
        let candidates = candidates(&paths);
        assert!(
            candidates
                .iter()
                .all(|candidate| candidate.file_name() != legacy.file_name())
        );
        let console = extract_into(&candidates[0]).expect("在新目录释放 CLI");
        assert!(console.is_file());
        assert_eq!(
            std::fs::read(gui).expect("读取历史测试替身"),
            b"legacy GUI fixture"
        );
    }

    /// 端到端：解出来的这份真的能跑。资产是平台可执行文件，只在对应平台上测。
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_extracted_copy_actually_runs() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = candidates(&DataPaths::new(dir.path().to_path_buf())).remove(0);
        attempt_into(&target).expect("解出来并能跑起来");
    }

    #[test]
    fn an_unwritable_candidate_falls_through_to_the_next_one() {
        let list = vec![
            PathBuf::from("data/tools/7zip-2409-cli"),
            PathBuf::from("temp/tools/7zip-2409-cli"),
        ];
        let console = pick(&list, |dir| {
            if dir.starts_with("data") {
                Err("建目录失败：拒绝访问".to_string())
            } else {
                Ok(dir.join(CONSOLE_NAME))
            }
        })
        .expect("第一个不可写就该用第二个");
        assert_eq!(console, list[1].join(CONSOLE_NAME));
    }

    /// 升级上来的机器实际长这样：文件都在、没有 .ready（旧版本失败时留下的残骸）。
    #[test]
    fn a_copy_without_ready_marker_is_rebuilt_completely() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = candidates(&DataPaths::new(dir.path().to_path_buf())).remove(0);
        extract_into(&target).expect("第一次解压");
        std::fs::remove_file(target.join(".ready")).expect("摘掉就绪标记");
        extract_into(&target).expect("没有就绪标记就该整体重写一遍");
        assert!(target.join(".ready").is_file());
        assert!(target.join(CONSOLE_NAME).is_file());
        if cfg!(windows) {
            assert!(target.join("7z.dll").is_file());
        }
    }

    /// 只有主程序而缺少 DLL 的副本仍需要修复（7z.dll 是 Windows 资产）。
    #[cfg(windows)]
    #[test]
    fn a_copy_missing_the_dll_repairs_itself() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = candidates(&DataPaths::new(dir.path().to_path_buf())).remove(0);
        extract_into(&target).expect("第一次解压");
        std::fs::remove_file(target.join("7z.dll")).expect("移除测试目录里的 DLL");
        extract_into(&target).expect("缺的资产要能补回来");
        assert!(target.join("7z.dll").is_file());
    }

    #[test]
    fn describe_names_the_files_that_are_missing() {
        let dir = tempfile::tempdir().expect("临时目录");
        let absent = dir.path().join("还没有");
        assert!(describe(&absent).contains("目录不存在"));
        extract_into(dir.path()).expect("解到临时目录根部");
        assert!(describe(dir.path()).contains("文件齐全"));
    }

    /// 杀毒软件把握手文件截成 0 字节时：文件「在」、`.ready` 也在，但一跑就是「找不到指定的文件」。
    /// 只有比字节数才认得出这种副本。
    #[test]
    fn a_truncated_asset_is_rewritten() {
        let dir = tempfile::tempdir().expect("临时目录");
        let target = candidates(&DataPaths::new(dir.path().to_path_buf())).remove(0);
        extract_into(&target).expect("第一次解压");
        std::fs::write(target.join(CONSOLE_NAME), []).expect("把控制台程序清空");
        assert!(
            describe(&target).contains(&format!("{CONSOLE_NAME} 0 字节")),
            "诊断要指出是哪个文件不对：{}",
            describe(&target)
        );
        extract_into(&target).expect("大小不对就该重写");
        assert_eq!(
            std::fs::metadata(target.join(CONSOLE_NAME))
                .expect("读控制台程序")
                .len(),
            asset_size(CONSOLE_NAME)
        );
    }

    #[test]
    fn every_candidate_reason_is_kept_for_the_log() {
        let list = vec![PathBuf::from("a"), PathBuf::from("b")];
        let errors = pick(&list, |dir| Err(format!("{} 写不进去", dir.display())))
            .expect_err("全失败要报出来");
        assert_eq!(errors.len(), 2);
        assert!(
            errors[0].starts_with("a："),
            "要带上是哪个目录：{}",
            errors[0]
        );
        assert!(errors[1].starts_with("b："));
    }
}
