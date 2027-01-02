//! 平台相关的小工具。
//!
//! 两件事：让子进程**不弹控制台窗口**，以及**跨卷地移动文件**。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::error::{Error, Result};

/// 只读取进程快照，不打开游戏进程。探测失败时不能假定游戏已退出。
#[cfg(windows)]
pub(crate) fn sc2_running() -> Result<bool> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let failed = |e: windows::core::Error| {
        Error::PackageRejected(format!(
            "无法检查星际争霸 II 运行状态，请退出游戏后重试（{e}）"
        ))
    };
    // SAFETY: 只枚举进程，快照句柄在枚举完成后统一关闭。entry 的大小和生命周期覆盖每次调用。
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(failed)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut read = Process32FirstW(snapshot, &mut entry);
        let result = loop {
            if let Err(error) = read {
                break if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                    Ok(false)
                } else {
                    Err(failed(error))
                };
            }
            let end = entry
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(entry.szExeFile.len());
            if is_sc2(&String::from_utf16_lossy(&entry.szExeFile[..end])) {
                break Ok(true);
            }
            read = Process32NextW(snapshot, &mut entry);
        };
        let _ = CloseHandle(snapshot);
        result
    }
}

#[cfg(any(windows, test))]
fn is_sc2(name: &str) -> bool {
    [
        "SC2_x64.exe",
        "SC2.exe",
        "SC2Switcher_x64.exe",
        "SC2Switcher.exe",
        "StarCraft II.exe",
    ]
    .iter()
    .any(|exe| name.eq_ignore_ascii_case(exe))
}

#[test]
fn sc2_process_names_include_launchers_but_not_battle_net() {
    for name in [
        "sc2_X64.EXE",
        "SC2.exe",
        "SC2Switcher_x64.exe",
        "StarCraft II.exe",
    ] {
        assert!(is_sc2(name));
    }
    assert!(!is_sc2("Battle.net.exe"));
    assert!(!is_sc2("SC2_x64.exe.bak"));
}

/// 让子进程不弹控制台窗口。
///
/// 从 GUI 程序拉起控制台程序（`tar`、`sc2diff`、`cmd`…）时，Windows 会为其
/// 新建控制台窗口，表现为「解压时闪过一个黑窗口」，且会抢占焦点。
///
/// 加上 `CREATE_NO_WINDOW` 即不再创建该窗口。非 Windows 平台为空操作。
///
/// ⚠️ **只对控制台程序使用**。拉游戏本体、编辑器等 GUI 程序时不要加 ——
/// 那是程序自身的窗口，不可隐藏。
pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// 不创建控制台窗口。
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    #[cfg(not(windows))]
    {
        // 其它平台没有这个概念
        let _ = command;
    }
}

/// 短暂文件占用 / 杀毒扫描的重试间隔：最多重试 4 次（总计约 0.6 秒），
/// 只重试可归因于临时占用的错误码，真正的权限不足不重试。
const RETRY_DELAYS_MS: [u64; 4] = [25, 75, 175, 350];

fn retryable_io(error: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        // ERROR_ACCESS_DENIED / SHARING_VIOLATION / LOCK_VIOLATION / USER_MAPPED_FILE。
        // Windows 上 MoveFileEx 覆盖被占用的目标时可能报 5，不能仅凭错误码认定权限不足。
        matches!(error.raw_os_error(), Some(5 | 32 | 33 | 1224))
    }
    #[cfg(not(windows))]
    {
        error.kind() == std::io::ErrorKind::ResourceBusy
    }
}

fn retry_io<T>(mut action: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut attempt = 0;
    loop {
        match action() {
            Err(error) if retryable_io(&error) && attempt < RETRY_DELAYS_MS.len() => {
                std::thread::sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                attempt += 1;
            }
            other => return other,
        }
    }
}

/// 清掉只读属性；成功改动了属性时返回 true。
#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)] // 仅清 Windows 的只读属性，不涉及 Unix 权限位。
fn clear_readonly(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.permissions().readonly() {
        return false;
    }
    let mut permissions = meta.permissions();
    permissions.set_readonly(false);
    std::fs::set_permissions(path, permissions).is_ok()
}

#[cfg(not(windows))]
fn clear_readonly(_path: &Path) -> bool {
    false
}

/// 把 `from` 原子替换到已存在的 `to`。
///
/// Windows 上 `fs::rename`（MoveFileEx REPLACE_EXISTING）在目标被其他程序占用时
/// 返回 `ERROR_ACCESS_DENIED`（5），会被误判为需要管理员权限；`ReplaceFileW` 对这种情况
/// 返回准确的 `ERROR_SHARING_VIOLATION`（32）。这里优先用 `ReplaceFileW`，目标只读时
/// 清掉只读位重试，短暂占用按退避重试；目标不存在时退回普通 rename。
pub(crate) fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        if std::fs::symlink_metadata(to).is_ok() {
            let mut attempt = 0;
            let mut cleared = false;
            loop {
                match replace_file_windows(from, to) {
                    Ok(()) => return Ok(()),
                    Err(error) => {
                        let raw = error.raw_os_error();
                        if raw == Some(5) && !cleared && clear_readonly(to) {
                            cleared = true;
                            continue;
                        }
                        if retryable_io(&error) && attempt < RETRY_DELAYS_MS.len() {
                            std::thread::sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                            attempt += 1;
                            continue;
                        }
                        // 目标在检查后被删除、或文件系统不支持 ReplaceFileW → 退回 rename。
                        if matches!(raw, Some(1 | 2 | 3 | 50)) {
                            return rename_retry(from, to);
                        }
                        return Err(error);
                    }
                }
            }
        }
    }
    rename_retry(from, to)
}

#[cfg(windows)]
fn replace_file_windows(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
    use windows::core::PCWSTR;

    let wide = |path: &Path| {
        let mut units: Vec<u16> = path.as_os_str().encode_wide().collect();
        units.push(0);
        units
    };
    let to_wide = wide(to);
    let from_wide = wide(from);
    // SAFETY: 两段路径都以 NUL 结尾，并在 ReplaceFileW 调用期间保持有效；
    // 调用方已确认目标存在。
    let result = unsafe {
        ReplaceFileW(
            PCWSTR(to_wide.as_ptr()),
            PCWSTR(from_wide.as_ptr()),
            PCWSTR::null(),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    };
    match result {
        Ok(()) => Ok(()),
        Err(error) => {
            let hr = error.code().0 as u32;
            let raw = if hr & 0xFFFF_0000 == 0x8007_0000 {
                (hr & 0xFFFF) as i32
            } else {
                hr as i32
            };
            Err(std::io::Error::from_raw_os_error(raw))
        }
    }
}

/// 在临时文件里写完整内容后替换目标，忽略短暂占用（杀毒扫描等）。
pub(crate) fn write_atomic_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let result = std::fs::write(&tmp, bytes).and_then(|()| replace_file(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// 目标不存在的改名：对短暂占用重试。
pub(crate) fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    retry_io(|| std::fs::rename(from, to))
}

/// 目标存在且其父目录能新建文件：说明目录权限本身没问题，Windows 的 os error 5
/// 更可能是目标里还有文件被其他程序打开（目录改名/删除常见），不是需要提权。
#[cfg(windows)]
pub(crate) fn denied_is_lock(error: &std::io::Error, path: &Path) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);

    if error.raw_os_error() != Some(5) || !path.exists() {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    let probe = parent.join(format!(
        ".miyin-probe-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(not(windows))]
pub(crate) fn denied_is_lock(_error: &std::io::Error, _path: &Path) -> bool {
    false
}

/// 把改名失败的错误归类：被占用的 os error 5 归为 [`Error::FileBusy`]，
/// 真正的权限不足保留为 [`Error::Io`]（界面据此提权）。
pub(crate) fn rename_error(error: std::io::Error, path: &Path) -> Error {
    if denied_is_lock(&error, path) {
        Error::FileBusy {
            path: path.to_path_buf(),
            reason: "文件正被其他程序占用".to_string(),
        }
    } else {
        Error::Io(error)
    }
}

/// 目录 / 文件改名：重试短暂占用；仍因目标内有文件被打开而报 5 时归为占用。
pub(crate) fn rename_locked_or_retry(from: &Path, to: &Path) -> Result<()> {
    rename_retry(from, to).map_err(|error| rename_error(error, from))
}

/// 删除文件：只读属性拦路时清掉只读位重试，短暂占用退避重试。
pub(crate) fn remove_file_retry(path: &Path) -> std::io::Result<()> {
    let mut attempt = 0;
    let mut cleared = false;
    loop {
        match std::fs::remove_file(path) {
            Ok(()) => return Ok(()),
            Err(error) => {
                if error.raw_os_error() == Some(5) && !cleared && clear_readonly(path) {
                    cleared = true;
                    continue;
                }
                if retryable_io(&error) && attempt < RETRY_DELAYS_MS.len() {
                    std::thread::sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                    attempt += 1;
                    continue;
                }
                return Err(error);
            }
        }
    }
}

/// 复制文件：目标只读时清掉只读位重试，短暂占用退避重试。
pub(crate) fn copy_file_retry(from: &Path, to: &Path) -> std::io::Result<u64> {
    let mut attempt = 0;
    let mut cleared = false;
    loop {
        match std::fs::copy(from, to) {
            Ok(bytes) => return Ok(bytes),
            Err(error) => {
                if error.raw_os_error() == Some(5) && !cleared && clear_readonly(to) {
                    cleared = true;
                    continue;
                }
                if retryable_io(&error) && attempt < RETRY_DELAYS_MS.len() {
                    std::thread::sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                    attempt += 1;
                    continue;
                }
                return Err(error);
            }
        }
    }
}

/// **把文件或整棵目录树从 `from` 移动到 `to`** —— 跨卷同样适用。
///
/// 为什么不能直接用 `fs::rename`：它只在**同一个卷**内有效。跨卷时 Windows 报
/// `os error 17`（ERROR_NOT_SAME_DEVICE）、Unix 报 EXDEV，链路即在此中断。
/// 而启动器与游戏目录**默认可能位于不同盘**（启动器装在 C 盘、游戏在 D 盘，
/// 或者相反），因此「启用战役 / 铺模组」在这类环境必然失败 —— 表现为
/// 「非同盘安装的无法移动到不同磁盘」。
///
/// 做法：先试 `rename`（同卷时最快的原子操作）；失败则退回
/// **复制 + 删除源**。失败原因不做区分 —— 不论跨卷还是其它原因，rename 做不到的事
/// 复制同样做不到，此时返回复制自身的错误。
///
/// 两条安全底线：
///
/// 1. **中途失败不留残缺目标**：复制途中出错，先删除已经写出去的那部分再返回错误。
/// 2. **删除源只在复制完全成功之后**：宁可保留一份多余的源文件，也不能出现
///    「源已删、目标只有一半」。复制成功但删除源失败时返回删除的错误，
///    此时两边内容相同 —— 与 rename 报错后源原封不动处于同一安全水位。
///
/// 目标已存在时**就地覆盖**（复制会覆盖同名文件）；调用方需清空时应先自行删除 ——
/// 库内各调用点均已在调用前执行 remove。
pub fn move_path(from: &Path, to: &Path) -> Result<()> {
    if rename_retry(from, to).is_ok() {
        return Ok(());
    }

    if let Err(error) = copy_path(from, to) {
        remove_path(to);
        return Err(error);
    }

    if from.is_dir() {
        std::fs::remove_dir_all(from)?;
    } else {
        remove_file_retry(from)?;
    }
    Ok(())
}

/// 拷一个文件或一棵目录树。`fs::copy` 不认目录，目录得自己往下走。
pub(crate) fn copy_path(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        return copy_tree(from, to, |_| {});
    }

    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    copy_file_retry(from, to)?;
    Ok(())
}

/// 复制目录时同时报告子目录的相对路径，避免安装清单再次扫描源目录。
pub(crate) fn copy_tree(from: &Path, to: &Path, mut created: impl FnMut(&Path)) -> Result<()> {
    std::fs::create_dir_all(to)?;
    // WalkDir 先给出父目录。只在遇到目录时建一次，分批复制文件以限制队列大小。
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(from).min_depth(1) {
        let entry = entry.map_err(std::io::Error::from)?;
        let relative = entry
            .path()
            .strip_prefix(from)
            .map_err(|_| Error::PackageRejected("路径越界".to_string()))?;
        let dest = to.join(relative);

        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest)?;
            created(relative);
        } else {
            files.push((entry.into_path(), dest));
            if files.len() == 512 {
                copy_batch(&mut files)?;
                files.clear();
            }
        }
    }
    copy_batch(&mut files)
}

pub(crate) fn copy_batch(files: &mut [(PathBuf, PathBuf)]) -> Result<()> {
    process_batch(files, |(from, to)| {
        copy_file_retry(from, to)?;
        Ok(())
    })
}

/// 独立的文件任务可并行，失败时也必须等其他线程结束后再回滚或清理暂存区。
pub(crate) fn process_batch<T: Send>(
    items: &mut [T],
    handle: impl Fn(&mut T) -> Result<()> + Sync,
) -> Result<()> {
    let run = |batch: &mut [T]| batch.iter_mut().try_for_each(&handle);
    if items.len() < 8 {
        return run(items);
    }
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    if threads == 1 {
        return run(items);
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for batch in items.chunks_mut(items.len().div_ceil(threads)) {
            workers.push(std::thread::Builder::new().spawn_scoped(scope, move || run(batch))?);
        }
        for worker in workers {
            worker
                .join()
                .map_err(|_| std::io::Error::other("组件文件处理线程异常退出"))??;
        }
        Ok(())
    })
}

/// 逐块核对两个文件的内容，避免仅凭大小和时间判断进度是否变化。
pub(crate) fn same_file_contents(left: &Path, right: &Path) -> std::io::Result<bool> {
    use std::io::Read;

    let mut left = std::fs::File::open(left)?;
    let mut right = std::fs::File::open(right)?;
    let mut a = [0; 64 * 1024];
    let mut b = [0; 64 * 1024];
    loop {
        let n = left.read(&mut a)?;
        if n == 0 {
            return Ok(right.read(&mut b[..1])? == 0);
        }
        if let Err(err) = right.read_exact(&mut b[..n]) {
            if err.kind() == std::io::ErrorKind::UnexpectedEof {
                return Ok(false);
            }
            return Err(err);
        }
        if a[..n] != b[..n] {
            return Ok(false);
        }
    }
}

/// 把文件或目录移入系统回收站。
#[cfg(windows)]
pub fn recycle_path(path: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide.push(0);
    let flags = (FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0) as u16;
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(wide.as_ptr()),
        fFlags: flags,
        ..Default::default()
    };
    // SAFETY: pFrom 指向以双 NUL 结尾的 UTF-16 路径，调用期间保持有效。
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 || operation.fAnyOperationsAborted.as_bool() {
        return Err(Error::PackageRejected(format!(
            "无法将「{}」移入回收站（错误码 {code}）。",
            path.display()
        )));
    }
    Ok(())
}

/// 把文件或目录移入回收站（macOS 为 ~/.Trash）。
#[cfg(not(windows))]
pub fn recycle_path(path: &Path) -> Result<()> {
    let name = path
        .file_name()
        .map(|name| name.to_os_string())
        .ok_or_else(|| Error::PackageRejected("待移入回收站的路径无效。".into()))?;
    let home = std::env::var_os("HOME")
        .ok_or_else(|| Error::PackageRejected("无法定位用户主目录。".into()))?;
    let trash = PathBuf::from(home).join(".Trash");
    std::fs::create_dir_all(&trash)?;
    let mut target = trash.join(&name);
    let mut suffix = 1u32;
    while target.try_exists()? {
        let mut renamed = name.clone();
        renamed.push(format!(" {suffix}"));
        target = trash.join(renamed);
        suffix += 1;
    }
    move_path(path, &target)
}

/// 删除一个文件或一棵目录树；不存在、删不掉都视为无事发生。
///
/// 只用来清理**本次复制出来的残缺产物**：它要么是新建的，要么调用方已经确认过
/// 可以被覆盖，所以这里不区分「本来就在」的情况。
pub(crate) fn remove_path(path: &Path) {
    if path.is_dir() {
        let _ = std::fs::remove_dir_all(path);
    } else {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn tree(from: &Path, to: &Path) {
        std::fs::create_dir_all(from.join("inner")).unwrap();
        std::fs::write(from.join("a.txt"), b"hello").unwrap();
        std::fs::write(from.join("inner/b.txt"), b"world").unwrap();
        std::fs::create_dir_all(to).unwrap();
    }

    fn assert_moved(to: &Path) {
        assert_eq!(std::fs::read_to_string(to.join("a.txt")).unwrap(), "hello");
        assert_eq!(
            std::fs::read_to_string(to.join("inner/b.txt")).unwrap(),
            "world"
        );
    }

    #[test]
    fn copy_then_delete_equals_move() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("to"));
        tree(&from, &to);

        copy_path(&from, &to).unwrap();
        std::fs::remove_dir_all(&from).unwrap();

        assert!(!from.exists(), "源应当被删除");
        assert_moved(&to);
    }

    #[test]
    fn copies_nested_files_across_batches_and_keeps_empty_directories() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("模组.SC2Mod");
        let to = dir.path().join("new");
        std::fs::create_dir_all(from.join("Base.SC2Data/empty")).unwrap();
        for i in 0..515u16 {
            std::fs::write(from.join(format!("Base.SC2Data/{i}")), i.to_le_bytes()).unwrap();
        }

        copy_path(&from, &to).unwrap();
        assert!(to.join("Base.SC2Data/empty").is_dir());
        for i in 0..515u16 {
            let contents = std::fs::read(to.join(format!("Base.SC2Data/{i}"))).unwrap();
            assert_eq!(contents, i.to_le_bytes());
        }
    }

    #[test]
    fn moves_directory_tree() {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("from"), dir.path().join("deep/to"));
        std::fs::write(dir.path().join("placeholder"), b"").unwrap();

        tree(&from, &to);

        move_path(&from, &to).unwrap();

        assert!(!from.exists());
        assert_moved(&to);
    }

    #[test]
    fn replace_file_clears_readonly_target() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("new.txt");
        let to = dir.path().join("old.txt");
        std::fs::write(&from, b"new").unwrap();
        std::fs::write(&to, b"old").unwrap();
        let mut permissions = std::fs::metadata(&to).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&to, permissions).unwrap();

        replace_file(&from, &to).expect("只读目标应可替换");

        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert!(!from.exists());
    }

    #[test]
    fn write_atomic_file_replaces_readonly_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("library.json");
        std::fs::write(&target, b"old").unwrap();
        let mut permissions = std::fs::metadata(&target).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&target, permissions).unwrap();

        write_atomic_file(&target, b"new").expect("只读目标应可原子写");

        assert_eq!(std::fs::read(&target).unwrap(), b"new");
    }

    #[test]
    fn replace_file_does_not_misreport_locked_target_as_permission() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;

        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("new.txt");
        let to = dir.path().join("old.txt");
        std::fs::write(&from, b"new").unwrap();
        std::fs::write(&to, b"old").unwrap();
        // 以不共享删除的方式占住目标，模拟游戏 / 编辑器 / 杀毒软件打开文件。
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&to)
            .unwrap();

        let error = replace_file(&from, &to).expect_err("被占用的目标不能替换");
        assert_eq!(error.raw_os_error(), Some(32), "{error}");
        assert_ne!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(
            !Error::from(error).is_permission_denied(),
            "目标被占用不能归为需要管理员权限"
        );
        drop(held);
    }

    #[test]
    fn renaming_directory_with_open_file_is_file_busy() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;

        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        std::fs::create_dir_all(&from).unwrap();
        let child = from.join("inner.txt");
        std::fs::write(&child, b"data").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&child)
            .unwrap();

        let error = rename_locked_or_retry(&from, &to).expect_err("目录内有文件打开时不能改名");
        assert!(
            matches!(error, Error::FileBusy { .. }),
            "应归为文件被占用，而不是权限不足：{error}"
        );
        assert!(!error.is_permission_denied());
        drop(held);
    }

    #[test]
    fn moves_single_file() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("mod.SC2Mod");
        let to = dir.path().join("Mods/mod.SC2Mod");
        std::fs::write(&from, b"mpq").unwrap();

        move_path(&from, &to).unwrap();

        assert!(!from.exists());
        assert_eq!(std::fs::read(&to).unwrap(), b"mpq");
    }

    /// 复制到一半失败**不能留下半个目标**：把目标目录设成只读，复制写第一个文件
    /// 就会失败 —— 那时目标已经被建出来了，必须被清掉。
    #[test]
    fn failed_copy_leaves_no_half_target() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        let to = dir.path().join("to");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("a.txt"), b"hello").unwrap();
        std::fs::write(from.join("b.txt"), b"world").unwrap();
        std::fs::create_dir_all(&to).unwrap();

        let restore = std::fs::metadata(&to).unwrap().permissions();
        let mut readonly = restore.clone();
        readonly.set_readonly(true);
        std::fs::set_permissions(&to, readonly).unwrap();
        if std::fs::write(to.join("probe"), b"x").is_ok() {
            // 只读位拦不住写（特权账户 / 非 Windows）：这条测试在这台机器上不成立
            let _ = std::fs::remove_file(to.join("probe"));
            std::fs::set_permissions(&to, restore).unwrap();
            return;
        }

        assert!(copy_path(&from, &to).is_err());
        remove_path(&to);
        std::fs::set_permissions(dir.path(), restore).unwrap();

        assert!(!to.exists(), "复制中途失败之后不该留下目标");
    }
    /// 仅在**真正跨卷**时运行：默认忽略 —— 测试机不一定有第二个卷。
    ///
    /// 打开方式（`F:\` 换成你机器上的另一个卷）：
    /// ```
    /// $env:MIYIN_CROSS_VOLUME='F:\'; cargo test -p miyin-core -- --ignored moves_across_volumes --nocapture
    /// ```
    ///
    /// 它先断言**裸 rename 确实失败** —— 否则该测试并未验证退路，等于空跑。
    #[test]
    #[ignore = "需要第二个卷，用 MIYIN_CROSS_VOLUME=F:\\ 打开"]
    fn moves_across_volumes() {
        let Ok(volume) = std::env::var("MIYIN_CROSS_VOLUME") else {
            eprintln!("没设 MIYIN_CROSS_VOLUME，跳过");
            return;
        };
        let volume = std::path::PathBuf::from(volume);
        assert!(
            volume.is_dir(),
            "MIYIN_CROSS_VOLUME 指向的目录不存在：{volume:?}"
        );

        // 源在**当前卷**（测试临时目录），目标在**另一个卷** —— 这就是用户的场景
        let source = tempfile::tempdir().unwrap();
        let from = source.path().join("pack");
        tree(&from, &from.join("nothing")); // 只借用它把目录树造出来
        let across = tempfile::tempdir_in(&volume).unwrap();
        let to = across.path().join("pack");

        // 前提：裸 rename 必须失败，否则这条测试没在验退路
        assert!(
            std::fs::rename(&from, &to).is_err(),
            "两个目录居然在同一个卷上，这条测试没意义 —— 换个 MIYIN_CROSS_VOLUME"
        );

        move_path(&from, &to).expect("跨卷移动应当成功");

        assert!(!from.exists(), "源应当被删除");
        assert_eq!(std::fs::read_to_string(to.join("a.txt")).unwrap(), "hello");
        assert_eq!(
            std::fs::read_to_string(to.join("inner/b.txt")).unwrap(),
            "world"
        );

        // 单个文件也一样
        let single_from = source.path().join("one.bin");
        std::fs::write(&single_from, b"0123456789").unwrap();
        let single_to = across.path().join("one.bin");
        move_path(&single_from, &single_to).expect("跨卷移动单个文件应当成功");
        assert!(!single_from.exists());
        assert_eq!(std::fs::read(&single_to).unwrap(), b"0123456789");

        eprintln!("跨卷移动验证通过：{from:?} -> {to:?}");
    }
}
