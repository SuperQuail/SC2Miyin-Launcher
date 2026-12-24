//! 压缩包读写的唯一入口：内置的 7-Zip。
//!
//! 读（列清单 / 读单个条目 / 整包解压）与写（打 zip）都交给它：
//! 一个实现、一套编码处理、一套加密处理，读完与写出不会各自为政。
//!
//! # 没有回退
//!
//! 只认启动器释放出来的那一份：进程内注册（[`register_program`]）优先，其次环境变量
//! MIYIN_7Z。找不到就说明程序自己的准备流程失败了 —— 回退到 PATH 里的 7z 只会把
//! 「程序坏了」伪装成「用户没装 7-Zip」，所以这里直接报错（见 AGENTS 14.8）。
//!
//! # 编码
//!
//! 所有调用都带 -sccUTF-8：7-Zip 默认按系统本地编码输出（中文 Windows 是 GBK），
//! 中文条目名会变成乱码，按名字回读条目就再也对不上。
//!
//! # 密码
//!
//! 一律显式传 -p（没有密码就传空的）：缺了它，加密包会让 7-Zip 等键盘输入，
//! 界面上看起来就是卡死。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, OnceLock};

use crate::error::{Error, Result};

mod parallel;
mod staging;
pub mod volumes;

pub(crate) use parallel::extract_campaign;
pub use staging::Staging;

/// 缺密码时给用户看的那句话（各处提示保持一致）。
const NEED_PASSWORD: &str = "压缩包已加密，请输入密码后导入";

/// 进程内注册的内置 7z.exe（见 [`register_program`]）。
static PROGRAM: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

/// 告诉 core 内置的 7z.exe 在哪：启动器每释放完一次 7-Zip 就调一次。
///
/// 比 MIYIN_7Z 优先，而且**运行时可以改** —— 「诊断并修复」把 7-Zip 重解到另一个目录时，
/// 运行中改环境变量在 Rust 里是 unsafe（别的线程可能正在读），改这个不是。
pub fn register_program(path: impl Into<PathBuf>) {
    let slot = PROGRAM.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(path.into());
}

/// 内置 7z.exe 的路径。
///
/// 来源只有 [`register_program`] 与 MIYIN_7Z 两个，前者优先 —— 都是启动器在释放完
/// 内嵌 7-Zip 之后给的。找不到就是程序自己的准备流程失败了，直接报错（见 module 注释）。
///
/// 调试构建里额外认仓库里的那份资产：cargo test / cargo run 不会走启动器的准备流程，
/// 没这一条，所有压缩包测试都得各自去设环境变量。release 构建没有这条。
pub fn program() -> Result<PathBuf> {
    let registered = PROGRAM.get().and_then(|slot| {
        slot.lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    });
    let path = registered
        .or_else(|| std::env::var_os("MIYIN_7Z").map(PathBuf::from))
        .or_else(debug_asset)
        .ok_or_else(|| Error::SevenZip("未取得内置 7-Zip 路径（启动器未能释放）".to_string()))?;
    checked(path)
}

/// MIYIN_7Z 指过来的路径必须真的在：不在就把这个路径报出来，界面上才知道去哪儿看。
///
/// 裸程序名（调试构建从 PATH 找到的）交给系统解析，不能用 is_file 验；
/// MIYIN_7Z 永远是绝对路径，所以这一条只在测试与 cargo run 时用得上。
fn checked(path: PathBuf) -> Result<PathBuf> {
    let bare = path.components().count() == 1 && !path.is_absolute();
    if !bare && !path.is_file() {
        return Err(Error::SevenZip(format!(
            "内置 7-Zip 路径不存在：{}（重启启动器会重新释放；若仍失败，请将启动器加入安全软件白名单，日志位于数据根下的 logs/sevenzip.log）",
            path.display()
        )));
    }
    Ok(path)
}

/// 调试构建里的 7z：先看仓库自带的那份，再退回 PATH 里的 `7z`。
///
/// PATH 只在这一条里出现，而且只在调试构建：仓库里的资产是 Windows 可执行文件，
/// Linux 上跑不了，那里用发行版的 p7zip 跑测试。release 构建没有这条（见下）。
/// macOS 先探 PATH 里的 7zz / 7z（`brew install sevenzip`），没有再退回仓库里的 aarch64
/// `7zz` 资产（`src-tauri/assets/7zip-mac/7zz`，与 Windows 用仓库里的 7z.exe 对等）。
#[cfg(all(debug_assertions, target_os = "macos"))]
fn debug_asset() -> Option<PathBuf> {
    // macOS：先探 PATH 里的 7zz / 7z（Homebrew 7-Zip / p7zip 的可执行名，docs/macos-port.md §2.6），
    // 都没有再退回仓库里的 7zz 资产（I2 落盘，见 [`macos_bundled_asset`]）。
    if let Some(found) = ["7zz", "7z"].iter().find_map(|name| probe_path(name)) {
        return Some(found);
    }
    let bundled = macos_bundled_asset();
    bundled.is_file().then_some(bundled)
}

#[cfg(all(debug_assertions, not(target_os = "macos")))]
fn debug_asset() -> Option<PathBuf> {
    // 仓库资产是 Windows 可执行文件：Linux 上文件虽然也在，但跑不了
    // （直接执行会得到 Permission denied，而不是「找不到」）。
    if cfg!(windows) {
        let bundled =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/assets/7zip/7z.exe");
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    // PATH 里有没有 7z：跑一次 i 子命令，跑得起来才算有
    let output = Command::new("7z").arg("i").output().ok()?;
    output.status.success().then(|| PathBuf::from("7z"))
}

/// release 构建里没有仓库资产这回事。
#[cfg(not(debug_assertions))]
fn debug_asset() -> Option<PathBuf> {
    None
}

/// 7-Zip 清单里的一个条目。
#[derive(Debug, Clone)]
pub struct RawEntry {
    /// 包内路径（正斜杠）。
    pub name: String,
    /// 解压后的字节数。
    pub size: u64,
    /// 是不是目录。
    pub is_dir: bool,
    /// 这一条是不是加密的。
    pub encrypted: bool,
    /// 链接或其他非常规文件。
    pub(crate) special: bool,
    unsafe_entry: bool,
}

/// 列出包里的条目（不解压）。
pub fn list(archive: &Path, password: Option<&str>) -> Result<Vec<RawEntry>> {
    Ok(listing(archive, password, true)?.0)
}

/// 预检要从包中读地图。只允许无密码、无依赖条目的单卷普通 RAR 同时读两张。
pub(crate) fn list_for_inspection(
    archive: &Path,
    password: Option<&str>,
) -> Result<(Vec<RawEntry>, bool)> {
    let (entries, format) = listing(archive, password, true)?;
    let independent =
        if let Some(format @ (parallel::Format::Rar | parallel::Format::Rar5)) = format {
            password.is_none()
                && format.matches_file(archive)?
                && entries.iter().all(|entry| {
                    !entry.encrypted && !entry.special && !entry.name.contains(['*', '?'])
                })
        } else {
            false
        };
    Ok((entries, independent))
}

/// 普通 ZIP 的本地文件头。自解压包等其它布局继续交给整包解压流程。
pub(crate) fn zip_magic(path: &Path) -> Result<bool> {
    use std::io::Read;
    let mut bytes = [0; 4];
    match std::fs::File::open(path)?.read_exact(&mut bytes) {
        Ok(()) => Ok(bytes == *b"PK\x03\x04"),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Inventory only. ZIP usually exposes names even when individual entries are encrypted.
pub(crate) fn list_unverified(archive: &Path, password: Option<&str>) -> Result<Vec<RawEntry>> {
    Ok(listing(archive, password, false)?.0)
}

/// 在同一次列包中取得文件和压缩格式，避免为分组再启动一次 7-Zip。
fn listing(
    archive: &Path,
    password: Option<&str>,
    verify: bool,
) -> Result<(Vec<RawEntry>, Option<parallel::Format>)> {
    let _guard = volumes::lock(archive)?;
    let output = run(&[
        "l".into(),
        "-slt".into(),
        "-sccUTF-8".into(),
        password_arg(password),
        archive.into(),
    ])?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        return Err(classify(&failure_text(&stdout, &output), password));
    }

    if volumes::numbered_entry(archive)
        && !stdout
            .lines()
            .take_while(|line| *line != "----------")
            .any(|line| matches!(line, "Type = 7z" | "Type = zip"))
    {
        return Err(Error::PackageRejected(
            "分卷没有完整的 7z 或 ZIP 目录，请检查尾卷、下载状态及文件完整性。".into(),
        ));
    }
    let entries = parse_listing(&stdout);
    if verify && entries.iter().any(|entry| entry.encrypted) {
        match password {
            None => return Err(Error::PasswordRequired(NEED_PASSWORD.to_string())),
            Some(password) => verify_password(archive, password)?,
        }
    }
    Ok((entries, parallel::Format::from_header(&stdout)))
}

/// 用 7-Zip 的测试模式验密码（只解压校验，不落盘）。
fn verify_password(archive: &Path, password: &str) -> Result<()> {
    let output = run(&[
        "t".into(),
        "-sccUTF-8".into(),
        password_arg(Some(password)),
        archive.into(),
    ])?;
    if output.status.success() {
        return Ok(());
    }
    let text = failure_text(&String::from_utf8_lossy(&output.stdout), &output);
    Err(classify(&text, Some(password)))
}

/// 读出一个条目的全部字节。
pub fn read_entry(archive: &Path, name: &str, password: Option<&str>) -> Result<Vec<u8>> {
    let output = run(&[
        "e".into(),
        "-so".into(),
        "-y".into(),
        "-sccUTF-8".into(),
        password_arg(password),
        archive.into(),
        name.into(),
    ])?;

    if output.status.success() {
        return Ok(output.stdout);
    }
    let text = failure_text(&String::from_utf8_lossy(&output.stdout), &output);
    Err(classify(&text, password))
}

/// 把一个条目解到 target（大文件不必先读进内存）。
pub fn extract_entry(
    archive: &Path,
    name: &str,
    target: &Path,
    password: Option<&str>,
) -> Result<()> {
    let temp = TempDir::new("entry")?;
    let output = run(&[
        "e".into(),
        "-y".into(),
        "-sccUTF-8".into(),
        output_arg(temp.path()),
        password_arg(password),
        archive.into(),
        name.into(),
    ])?;
    if !output.status.success() {
        let text = failure_text(&String::from_utf8_lossy(&output.stdout), &output);
        return Err(classify(&text, password));
    }

    // 7-Zip 的 e 只写基名，不还原目录结构
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let unpacked = temp.path().join(base);
    if !unpacked.is_file() {
        return Err(Error::PackageRejected(format!("无法读取包内 {name}")));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::platform::move_path(&unpacked, target)
}

/// 把整个包解到 destination。
///
/// 先列一遍清单：越界条目（..、绝对路径、盘符）在这里就整体拒绝，
/// 而不是指望解压器替我们挡住。
///
/// `-bsp1` 让 7-Zip 把百分比写到 stdout，经 `progress::report` 报给界面。
/// 进度只是装饰：解析不出来照常解压，出错时仍然用整段输出归因。
pub fn extract(archive: &Path, destination: &Path, password: Option<&str>) -> Result<()> {
    let _guard = volumes::lock(archive)?;
    checked_entries(archive, password)?;
    extract_files(archive, destination, password, None, report_percent)
}

fn checked_entries(
    archive: &Path,
    password: Option<&str>,
) -> Result<(Vec<RawEntry>, Option<parallel::Format>)> {
    let (entries, format) = listing(archive, password, true)?;
    for entry in &entries {
        if entry.unsafe_entry || !is_safe_name(&entry.name) {
            return Err(Error::PackageRejected(format!(
                "压缩包内存在越界路径条目，已拒绝安装：{}",
                entry.name
            )));
        }
    }

    Ok((entries, format))
}

fn extract_files(
    archive: &Path,
    destination: &Path,
    password: Option<&str>,
    selection: Option<(parallel::Format, &Path)>,
    mut report: impl FnMut(u8),
) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    let mut command = Command::new(program()?);
    command.arg("x");
    if let Some((format, path)) = selection {
        let mut list = OsString::from("-i@");
        list.push(path);
        command
            .args([format.switch(), "-scsUTF-8", "-spd", "-ssc", "-r-"])
            .arg(list);
    }
    command
        .arg("-y")
        .arg("-sccUTF-8")
        .arg("-bsp1")
        .arg(output_arg(destination))
        .arg(password_arg(password))
        .arg(archive)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    crate::platform::hide_console(&mut command);

    let mut child = command
        .spawn()
        .map_err(|error| Error::SevenZip(format!("无法启动内置 7-Zip：{error}")))?;

    // stderr 另开一条线程收：只读 stdout 的话，写满的 stderr 会把 7-Zip 卡住。
    let stderr = child.stderr.take();
    let stderr_reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stderr) = stderr {
            let _ = std::io::Read::read_to_string(&mut std::io::BufReader::new(stderr), &mut text);
        }
        text
    });

    let mut stdout_text = String::new();
    let mut tail = String::new();
    let mut last = 0u8;
    if let Some(stdout) = child.stdout.take() {
        let mut reader = std::io::BufReader::new(stdout);
        let mut buffer = [0u8; 4096];
        loop {
            let read = std::io::Read::read(&mut reader, &mut buffer)
                .map_err(|error| Error::SevenZip(format!("读取 7-Zip 输出失败：{error}")))?;
            if read == 0 {
                break;
            }
            let chunk = String::from_utf8_lossy(&buffer[..read]).into_owned();
            stdout_text.push_str(&chunk);
            // 百分比可能被两次读切断：带上上一段的尾巴一起认
            let window = format!("{tail}{chunk}");
            if let Some(percent) = percent_in(&window) {
                if percent > last && percent < 100 {
                    last = percent;
                    report(percent);
                }
            }
            tail = window
                .chars()
                .rev()
                .take(16)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
        }
    }

    let status = child
        .wait()
        .map_err(|error| Error::SevenZip(format!("等待 7-Zip 结束失败：{error}")))?;
    let stderr_text = stderr_reader.join().unwrap_or_default();
    if status.success() {
        report(100);
        return Ok(());
    }
    let text = format!("{stdout_text}\n{stderr_text}").trim().to_string();
    Err(classify(&text, password))
}

/// 把解压百分比报给当前线程的进度接收者。
fn report_percent(percent: u8) {
    crate::progress::report(crate::progress::Snapshot {
        percent: Some(percent),
        stage: crate::progress::Stage::Extract,
        ..Default::default()
    });
}

/// 从 7-Zip 的一段输出里取最大的百分比（它用回车连续刷新同一行）。
fn percent_in(text: &str) -> Option<u8> {
    let bytes = text.as_bytes();
    let mut best: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'%' && index - start <= 3 {
            if let Ok(value) = text[start..index].parse::<u8>() {
                if value <= 100 {
                    best = Some(best.map_or(value, |previous: u8| previous.max(value)));
                }
            }
        }
    }
    best
}

/// 把 staging 目录整个打成 zip（target 已存在时先删掉）。
///
/// -mcu=on 让 7-Zip 用 UTF-8 记条目名 —— 包里全是从库目录抄来的中文名，
/// 少了它，别家工具读出来就是乱码。
pub fn create_zip(staging: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        std::fs::remove_file(target)?;
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut command = Command::new(program()?);
    command.current_dir(staging);
    command
        .arg("a")
        .arg("-tzip")
        .arg("-mcu=on")
        .arg("-mx=5")
        .arg(target)
        .arg(".");
    crate::platform::hide_console(&mut command);

    let output = command
        .output()
        .map_err(|error| Error::SevenZip(format!("无法启动内置 7-Zip：{error}")))?;
    if output.status.success() {
        return Ok(());
    }
    Err(Error::PackageRejected(format!(
        "打包失败：{}",
        failure_text(&String::from_utf8_lossy(&output.stdout), &output)
    )))
}

/// 解压 / 打包用的临时目录，离开作用域自动删掉。
pub struct TempDir(PathBuf);

impl TempDir {
    /// 在 MIYIN_TEMP（启动器设为数据根下的 temp）里开一个唯一目录；
    /// 没有这个变量（CLI / 测试）才退回系统临时目录。
    pub fn new(tag: &str) -> Result<Self> {
        let base_dir = std::env::var_os("MIYIN_TEMP")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let base = base_dir.join(format!(
            "miyin-{tag}-{}-{}",
            std::process::id(),
            crate::library::unique_suffix()
        ));
        std::fs::create_dir_all(&base)?;
        Ok(Self(base))
    }

    /// 目录路径。
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 跑一条 7-Zip 命令（控制台不弹窗）。
fn run(args: &[OsString]) -> Result<Output> {
    let mut command = Command::new(program()?);
    command.args(args);
    // 从界面点导入时闪一个黑框很难看
    crate::platform::hide_console(&mut command);
    command
        .output()
        .map_err(|error| Error::SevenZip(format!("无法启动内置 7-Zip：{error}")))
}

/// 跑一次 `i` 子命令确认这个可执行名真的能用；跑不起来就不算数。
/// 只给调试构建的 [`debug_asset`] 用：release 构建没有 PATH 探测。
#[cfg(all(target_os = "macos", debug_assertions))]
fn probe_path(name: &str) -> Option<PathBuf> {
    let output = Command::new(name).arg("i").output().ok()?;
    output.status.success().then(|| PathBuf::from(name))
}

/// 测试用：内置 7z.exe 的路径（资产不在就返回 None，别把测试变成环境检查）。
///
/// 只有 Windows 上的测试会用 —— 7-Zip 资产是 Windows 的可执行文件。
#[cfg(all(test, windows))]
pub(crate) fn bundled_for_tests() -> Option<PathBuf> {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../src-tauri/assets/7zip/7z.exe")
        .canonicalize()
        .ok()
        .filter(|path| path.is_file())
}

/// 测试用：把 MIYIN_7Z 指向给定路径（调用方自己保证串行）。
#[cfg(all(test, windows))]
pub(crate) fn use_for_tests(path: &Path) {
    // SAFETY: 调用方都持有 LOCK，测试里没有并发读这个变量。
    unsafe { std::env::set_var("MIYIN_7Z", path) };
}

/// 仓库里的 aarch64 7zz 资产路径（调试构建与测试共用同一处定位）：
/// `CARGO_MANIFEST_DIR/../../src-tauri/assets/7zip-mac/7zz`（见 docs/macos-port.md §2.6）。
/// 只算路径不查存在性，由调用方决定「退回」还是「跳过」。
#[cfg(all(target_os = "macos", any(debug_assertions, test)))]
fn macos_bundled_asset() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/assets/7zip-mac/7zz")
}

/// macOS (aarch64) 测试用：内嵌 aarch64 7zz 的路径。
///
/// 本机没有这份资产时返回 None —— 那些归档测试只做「跳过」，不失败。
#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
// 只有带 aarch64 7zz 资产的 CI 机器会用到；本地没有资产时没人调用，但留着给 CI。
#[allow(dead_code)]
pub(crate) fn bundled_for_tests() -> Option<PathBuf> {
    macos_bundled_asset()
        .canonicalize()
        .ok()
        .filter(|path| path.is_file())
}

/// 测试用：把 MIYIN_7Z 指向给定路径（调用方自己保证串行）。
// 归档读写测试目前只在有 7zz 资产的机器上跑（调用方按 cfg 挑）；
// 没有 7zz 的开发机上这两个函数就是没人调 —— 留着给 CI 用，不是死代码。
#[cfg(all(test, target_os = "macos", target_arch = "aarch64"))]
#[allow(dead_code)]
pub(crate) fn use_for_tests(path: &Path) {
    // SAFETY: 调用方都持有 LOCK，测试里没有并发读这个变量。
    unsafe { std::env::set_var("MIYIN_7Z", path) };
}

/// -p 加上密码；没有密码时传空的，别让 7-Zip 等键盘输入。
fn password_arg(password: Option<&str>) -> OsString {
    OsString::from(format!("-p{}", password.unwrap_or("")))
}

/// -o 加上目录（7-Zip 的开关与值之间不带空格）。
fn output_arg(directory: &Path) -> OsString {
    let mut value = OsString::from("-o");
    value.push(directory);
    value
}

/// 7-Zip 把诊断信息写在 stdout，出错细节有时在 stderr，两处都收。
fn failure_text(stdout: &str, output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    format!("{stdout}\n{stderr}").trim().to_string()
}

/// 把 7-Zip 的输出归成两类：密码问题，或者包本身读不了。
fn classify(text: &str, password: Option<&str>) -> Error {
    let lower = text.to_lowercase();
    if let Some((_, name)) = text.lines().find_map(|s| s.split_once("Missing volume : ")) {
        return Error::PackageRejected(format!("缺少分卷：{name}"));
    }
    if lower.contains("unexpected end") {
        return Error::PackageRejected(
            "压缩包提前结束，可能缺少尾卷、下载未完成或文件损坏，请核对原包。".into(),
        );
    }
    if lower.contains("not enough space")
        || lower.contains("disk full")
        || text.contains("空间不足")
    {
        return Error::PackageRejected("剩余空间不足，请检查临时目录和战役库所在磁盘。".into());
    }
    if lower.contains("crc failed") && !lower.contains("encrypted") {
        return Error::PackageRejected("压缩包校验失败，文件损坏或分卷不匹配。".into());
    }
    let about_password =
        lower.contains("password") || lower.contains("encrypted") || text.contains("密码");
    if about_password {
        return if password.is_some() {
            Error::WrongPassword
        } else {
            Error::PasswordRequired(NEED_PASSWORD.to_string())
        };
    }

    if lower.contains("data error")
        || lower.contains("headers error")
        || lower.contains("cannot open the file as")
    {
        return Error::PackageRejected("压缩包损坏、格式不符或分卷不完整，请核对原包。".into());
    }
    let detail = text
        .lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty() && !line.starts_with("7-Zip") && !line.starts_with("Scanning")
        })
        .unwrap_or("原因不明")
        .to_string();
    Error::PackageRejected(format!("压缩包无法读取：{detail}"))
}

/// 条目名能不能安全落到盘上：不许绝对路径、盘符，也不许 ..
pub(crate) fn is_safe_name(name: &str) -> bool {
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') {
        return false;
    }
    if normalized.len() > 1 && normalized.as_bytes()[1] == b':' {
        return false;
    }
    !normalized.split('/').any(|part| part == "..")
}

/// 解析 7z l -slt 的输出。
///
/// 分隔线之前是压缩包自身的信息，之后每条是一段 键 = 值。
fn parse_listing(text: &str) -> Vec<RawEntry> {
    let mut entries = Vec::new();
    let mut started = false;

    // 7-Zip 在 Windows 上按 CRLF 输出：先归一，否则「空行」根本对不上
    let normalized = text.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let mut path: Option<String> = None;
        let mut size = 0u64;
        let mut folder = false;
        let mut dir_attr = false;
        let mut encrypted = false;
        let mut dependent = false;
        let mut special = false;

        for line in block.lines() {
            let line = line.trim_end_matches('\r');
            if line.trim() == "----------" {
                started = true;
                continue;
            }
            let Some((key, value)) = line.split_once(" = ") else {
                continue;
            };
            match key.trim() {
                "Path" => path = Some(value.to_string()),
                "Size" => size = value.trim().parse().unwrap_or(0),
                "Folder" => folder = value.trim() == "+",
                // zip 里是 `D_ drwxr-xr-x`，7z 里是 `D` —— 只认开头的 D
                "Attributes" => {
                    dir_attr = value.split_whitespace().any(|item| item.starts_with('D'));
                    special |= value.split_whitespace().any(|item| {
                        item.len() >= 10 && item.starts_with(['l', 'b', 'c', 'p', 's'])
                    });
                }
                "Symbolic Link" | "Hard Link" | "Copy Link" if !value.is_empty() => special = true,
                "Solid" | "Split Before" | "Split After" if value.trim() != "-" => dependent = true,
                "Alternate Stream" if value.trim() != "-" => special = true,
                "Encrypted" => encrypted = value.trim() == "+",
                _ => {}
            }
        }

        let Some(path) = path else { continue };
        if !started {
            continue;
        }
        let name = path.replace('\\', "/").trim_end_matches('/').to_string();
        if name.is_empty() {
            continue;
        }
        entries.push(RawEntry {
            is_dir: folder || dir_attr,
            name,
            size,
            encrypted,
            special: special || dependent,
            unsafe_entry: special,
        });
    }

    entries
}

/// 测试支撑（非公共 API，`#[doc(hidden)]`）：归档类测试在本机是否真的可跑。
///
/// 先把测试资产接到 MIYIN_7Z（单测构建里有的话），再确认 7-Zip 可用；
/// 本机没有 7zz（例如没带 aarch64 资产的 macOS 开发机）时返回 false，
/// 归档类测试据此跳过 —— 约定与 [`crate::campaign::contents`] 的测试一致；
/// 带了资产的机器（Windows、CI）上这些测试照常真跑。
/// 集成测试链接的是不带 `cfg(test)` 的库，所以这条不能被 cfg(test) 门控。
#[doc(hidden)]
pub fn test_sevenzip_available() -> bool {
    #[cfg(all(test, any(windows, target_os = "macos")))]
    if let Some(path) = bundled_for_tests() {
        use_for_tests(&path);
    }
    program().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_listing() -> String {
        [
            "7-Zip 24.09 (x64) : Copyright (c) 1999-2024 Igor Pavlov : 2024-11-29",
            "Scanning the drive for archives:",
            "1 file, 397 bytes (1 KiB)",
            "",
            "Listing archive: a.rar",
            "",
            "--",
            "Path = a.rar",
            "Type = Rar5",
            "Physical Size = 397",
            "",
            "----------",
            "Path = 肉鸽之翼Hags50版-新阵营.txt",
            "Folder = -",
            "Size = 300",
            "Encrypted = +",
            "",
            "Path = maps\\01.SC2Map",
            "Folder = -",
            "Size = 4",
            "Encrypted = -",
            "",
        ]
        .join("\n")
    }

    #[test]
    fn listing_skips_the_archive_header_and_keeps_utf8_names() {
        let entries = parse_listing(&sample_listing());
        assert_eq!(entries.len(), 2, "压缩包自身那份不算条目");
        assert_eq!(entries[0].name, "肉鸽之翼Hags50版-新阵营.txt");
        assert_eq!(entries[0].size, 300);
        assert!(entries[0].encrypted);
        assert!(!entries[0].is_dir);
        assert_eq!(entries[1].name, "maps/01.SC2Map", "反斜杠要归一成正斜杠");
    }

    #[test]
    fn directories_are_recognised_by_attribute() {
        // 7z 格式没有 Folder 行，只能看 Attributes 里的 D
        let text = [
            "x",
            "",
            "----------",
            "",
            "Path = pack",
            "Size = 0",
            "Attributes = D_ drwxr-xr-x",
        ]
        .join("\n");
        let entries = parse_listing(&text);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].is_dir);
    }

    #[test]
    fn unsafe_entry_names_are_refused() {
        assert!(is_safe_name("maps/01.SC2Map"));
        assert!(!is_safe_name("../evil.txt"));
        assert!(!is_safe_name("/abs.txt"));
        assert!(!is_safe_name("C:/windows/system32/x.dll"));
        assert!(!is_safe_name("a/../../b"));
    }

    #[test]
    fn password_failures_are_typed() {
        assert!(matches!(
            classify("ERROR: Wrong password : a.txt", Some("x")),
            Error::WrongPassword
        ));
        assert!(matches!(
            classify("Cannot open encrypted archive. Wrong password?", None),
            Error::PasswordRequired(_)
        ));
        assert!(matches!(
            classify("ERROR: a.zip is not archive", None),
            Error::PackageRejected(_)
        ));
    }

    #[test]
    fn a_missing_program_reports_its_own_path() {
        let dir = tempfile::tempdir().expect("临时目录");
        let missing = dir.path().join("tools").join("7zip-2605").join("7z.exe");
        let error = checked(missing.clone()).expect_err("不存在的路径必须报错");
        assert!(matches!(error, Error::SevenZip(_)));
        let text = error.to_string();
        assert!(
            text.contains(&missing.display().to_string()),
            "报错要带上是哪个路径：{text}"
        );
    }
}
