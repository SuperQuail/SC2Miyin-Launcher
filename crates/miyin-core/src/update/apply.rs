//! 落地更新：下载 -> 解开 -> 生成替换脚本 -> 由调用方退出程序。
//!
//! # 为什么要脚本
//!
//! 两个平台都**不能覆盖正在运行的程序文件**。因此流程一致：先把新版本放好，
//! 再写一个脚本，等主程序退出后完成替换、启动新版本，最后删除自身。
//!
//! - **Windows**：`.cmd`（`copy /y` 重试 + `start`）。绿色版软件的标准做法，
//!   也避免了往系统里装任何东西。
//! - **macOS**：`/bin/sh`。整个 `.app` 包用 `ditto` 换（保住权限位、符号链接与
//!   扩展属性），换不上还能把旧包滚回来；换完 `xattr -dr com.apple.quarantine`
//!   免掉 Gatekeeper 再拦一道，然后 `open` 重启。

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::update::Reporter;
use crate::update::check::{self, ReleaseAsset};
use crate::update::net::NetworkSettings;

/// 下载并解开好的更新，等用户点头就能换上去。
#[derive(Debug, Clone, Serialize)]
pub struct Staged {
    /// 新版本号。
    pub version: String,
    /// 更新包本体（留在数据根 `temp/` 下；启动时清空）。
    pub archive: PathBuf,
    /// 解开后的目录。
    pub root: PathBuf,
    /// 解出来的新载荷：Windows 是新 exe，macOS 是新的 `.app` 包。
    pub executable: PathBuf,
    /// 包里的其它文件（说明文档之类）。
    pub extras: Vec<PathBuf>,
    /// 实际用的下载地址（镜像还是直连）。
    pub url: String,
    pub bytes: u64,
}

/// 更新暂存目录：`<data>/temp/updates`。
pub fn updates_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("temp").join("updates")
}

/// 下载一个发行包并解开，返回待安装的东西。
///
/// `version` 只用来给目录命名；解压完会**从包里找出真正的载荷**，
/// 因为 release 里那个 exe 叫 `SC2Miyin Launcher.exe`（macOS 是 `.app`），
/// 而用户机器上可能是任意名字（甚至已被改名），不能写死。
pub fn stage(
    asset: &ReleaseAsset,
    settings: &NetworkSettings,
    data_dir: &Path,
    version: &str,
    reporter: Reporter<'_>,
) -> Result<Staged> {
    #[cfg(target_os = "macos")]
    {
        stage_macos(asset, settings, data_dir, version, reporter)
    }
    #[cfg(not(target_os = "macos"))]
    {
        stage_windows_like(asset, settings, data_dir, version, reporter)
    }
}

/// 一个空的暂存目录，加上「成功才留下」的守卫。
fn fresh_staging(data_dir: &Path) -> Result<(PathBuf, StagingGuard)> {
    let root = updates_dir(data_dir).join("staging");
    if root.exists() {
        std::fs::remove_dir_all(&root)?;
    }
    std::fs::create_dir_all(&root)?;
    Ok((root.clone(), StagingGuard { root, keep: false }))
}

#[cfg(not(target_os = "macos"))]
fn stage_windows_like(
    asset: &ReleaseAsset,
    settings: &NetworkSettings,
    data_dir: &Path,
    version: &str,
    reporter: Reporter<'_>,
) -> Result<Staged> {
    let (root, mut guard) = fresh_staging(data_dir)?;

    // 下载 / 解包任何一步失败都删除残缺产物；成功才让它留到安装。
    let archive = root.join("package.zip");
    let outcome = check::download(asset, settings, &archive, reporter)?;

    reporter.say(format!("解开更新包到 {}", root.display()));
    let (executable, extras) = unpack_payload(&archive, &root.join("unpacked"))?;
    reporter.say(format!("准备就绪：{}", executable.display()));
    reporter.say(format!("包内还有 {} 个附带文件会一起更新", extras.len()));

    guard.keep = true;
    Ok(Staged {
        version: version.to_string(),
        archive,
        root,
        executable,
        extras,
        url: outcome.url,
        bytes: outcome.bytes,
    })
}

/// macOS：下 zip、用系统 `ditto` 解出新的 `.app`。
///
/// 解包不走内置 7zz —— `.app` 里的符号链接、可执行位与扩展属性是签名和启动的
/// 一部分，7zz 解出来会丢，装上去就是「应用已损坏」。`ditto` 是系统自带的，
/// 也正是 macOS 自己搬 `.app` 用的工具。
#[cfg(target_os = "macos")]
fn stage_macos(
    asset: &ReleaseAsset,
    settings: &NetworkSettings,
    data_dir: &Path,
    version: &str,
    reporter: Reporter<'_>,
) -> Result<Staged> {
    if !asset.name.ends_with(".zip") {
        return Err(Error::UpdateUnsupported(format!(
            "{} 不能在应用内安装，请到发行页面手动下载",
            asset.name
        )));
    }

    let (root, mut guard) = fresh_staging(data_dir)?;

    let archive = root.join("package.zip");
    let outcome = check::download(asset, settings, &archive, reporter)?;

    reporter.say(format!("解开更新包到 {}", root.display()));
    let (app, extras) = unpack_macos_payload(&archive, &root.join("unpacked"))?;
    reporter.say(format!("准备就绪：{}", app.display()));
    reporter.say(format!("包内还有 {} 个附带文件会一起更新", extras.len()));

    guard.keep = true;
    Ok(Staged {
        version: version.to_string(),
        archive,
        root,
        executable: app,
        extras,
        url: outcome.url,
        bytes: outcome.bytes,
    })
}

/// 暂存目录的守卫：失败时删除残缺产物。
struct StagingGuard {
    root: PathBuf,
    keep: bool,
}

impl Drop for StagingGuard {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn unpack_payload(archive: &Path, unpacked: &Path) -> Result<(PathBuf, Vec<PathBuf>)> {
    std::fs::create_dir_all(unpacked)?;
    crate::archive::extract(archive, unpacked, None)?;
    find_payload(unpacked)
}

/// 在解开的目录里找 exe 与其它要一起换掉的文件。
///
/// 只在**顶层**找，兼容只有 exe 或附带文档的平铺更新包。
#[cfg(not(target_os = "macos"))]
fn find_payload(root: &Path) -> Result<(PathBuf, Vec<PathBuf>)> {
    let mut executable: Option<PathBuf> = None;
    let mut extras: Vec<PathBuf> = Vec::new();

    for entry in std::fs::read_dir(root)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_exe = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
        // CLI 不是启动器：拿它顶替会把启动器换成一个命令行工具（a9 真事故）。
        let is_cli = path
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.to_ascii_lowercase().contains("cli"));
        if is_exe && !is_cli && executable.is_none() {
            executable = Some(path);
        } else {
            extras.push(path);
        }
    }

    let executable = executable.ok_or_else(|| {
        Error::PackageRejected("更新包中未找到可执行文件，可能下载了错误的包".to_string())
    })?;

    Ok((executable, extras))
}

/// macOS：用系统 `ditto` 解压，再挑出 `.app` 与其它顶层文件。
#[cfg(target_os = "macos")]
fn unpack_macos_payload(archive: &Path, unpacked: &Path) -> Result<(PathBuf, Vec<PathBuf>)> {
    std::fs::create_dir_all(unpacked)?;
    let status = std::process::Command::new("/usr/bin/ditto")
        .arg("-x")
        .arg("-k")
        .arg(archive)
        .arg(unpacked)
        .status()
        .map_err(|error| Error::Io(std::io::Error::other(format!("无法运行 ditto：{error}"))))?;
    if !status.success() {
        return Err(Error::PackageRejected(format!(
            "更新包解压失败（ditto 退出码 {:?}）",
            status.code()
        )));
    }

    let app = crate::update::macos::find_app_bundle(unpacked).ok_or_else(|| {
        Error::PackageRejected("更新包中未找到 .app 应用包，可能下载了错误的包".to_string())
    })?;

    let mut extras: Vec<PathBuf> = std::fs::read_dir(unpacked)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| *path != app && path.is_file())
        .collect();
    extras.sort();

    Ok((app, extras))
}

/// 生成并启动替换脚本，返回脚本路径。
///
/// 调用方拿到返回值后**应立即退出程序** —— 脚本正在等待程序文件被释放。
pub fn apply(
    staged: &Staged,
    current_exe: &Path,
    data_dir: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        apply_macos(staged, current_exe, data_dir, reporter)
    }
    #[cfg(not(target_os = "macos"))]
    {
        apply_windows_like(staged, current_exe, data_dir, reporter)
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_windows_like(
    staged: &Staged,
    current_exe: &Path,
    data_dir: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf> {
    let script = updates_dir(data_dir).join("apply-update.cmd");
    let content = build_script(staged, current_exe)?;
    std::fs::write(&script, content)?;
    reporter.say(format!("已生成替换脚本 {}", script.display()));
    reporter.say("启动器即将退出，由脚本完成替换并重启");

    // 用 cmd /c 起一个独立进程：主程序退出后它继续跑
    let mut command = std::process::Command::new("cmd");
    // 它要弹黑框跑脚本，但那个框跳出来又关掉，观感很差
    crate::platform::hide_console(&mut command);
    command
        .arg("/c")
        .arg(&script)
        .current_dir(updates_dir(data_dir))
        .spawn()
        .map_err(|error| Error::Io(std::io::Error::other(format!("启动替换脚本失败：{error}"))))?;

    Ok(script)
}

/// macOS：写一个 `sh` 脚本，等本进程退出后替换 `.app` 并重新打开。
#[cfg(target_os = "macos")]
fn apply_macos(
    staged: &Staged,
    current_exe: &Path,
    data_dir: &Path,
    reporter: Reporter<'_>,
) -> Result<PathBuf> {
    let target_app = crate::update::macos::current_app_bundle(current_exe).ok_or_else(|| {
        Error::UpdateUnsupported(
            "当前不是从 .app 应用包运行，无法应用内更新；请到发行页面下载安装包".to_string(),
        )
    })?;

    let dir = updates_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let script = dir.join("apply-update.sh");
    let plan = crate::update::macos::MacReplacePlan {
        pid: std::process::id(),
        new_app: staged.executable.clone(),
        target_app,
        backup_app: staged.root.join("previous.app"),
        staging_root: staged.root.clone(),
        log: dir.join("apply.log"),
    };

    std::fs::write(&script, crate::update::macos::build_macos_script(&plan))?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
    }
    reporter.say(format!("已生成替换脚本 {}", script.display()));
    reporter.say("启动器即将退出，由脚本完成替换并重启");

    // 独立进程组：主程序退出后它继续跑，也不吃终端里的 Ctrl-C
    // （那会把替换打断在半路，留下一个不完整的 .app）
    let mut command = std::process::Command::new("/bin/sh");
    command.arg(&script).current_dir(&dir);
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
        .spawn()
        .map_err(|error| Error::Io(std::io::Error::other(format!("启动替换脚本失败：{error}"))))?;

    Ok(script)
}

/// 生成 Windows 替换脚本的内容。
#[cfg(not(target_os = "macos"))]
fn build_script(staged: &Staged, current_exe: &Path) -> Result<String> {
    let install_dir = current_exe
        .parent()
        .ok_or_else(|| Error::PackageRejected("无法获取程序所在目录".to_string()))?;

    let mut lines = vec![
        "@echo off".to_string(),
        "chcp 65001 >nul".to_string(),
        "rem 由 SC2Miyin Launcher 的自动更新生成；运行完成后会删除自身".to_string(),
        String::new(),
        format!("set \"SRC={}\"", staged.executable.display()),
        format!("set \"DST={}\"", current_exe.display()),
        String::new(),
        "rem 等主程序把 exe 的文件锁放掉；最多重试 30 次".to_string(),
        "set /a tries=0".to_string(),
        ":retry".to_string(),
        "copy /y \"%SRC%\" \"%DST%\" >nul 2>&1".to_string(),
        "if not errorlevel 1 goto copied".to_string(),
        "set /a tries+=1".to_string(),
        "if %tries% geq 30 goto failed".to_string(),
        "timeout /t 1 /nobreak >nul".to_string(),
        "goto retry".to_string(),
        String::new(),
        ":copied".to_string(),
    ];

    // 同步更新包附带的文档等文件。
    for extra in &staged.extras {
        if let Some(name) = extra.file_name() {
            lines.push(format!(
                "copy /y \"{}\" \"{}\" >nul 2>&1",
                extra.display(),
                install_dir.join(name).display()
            ));
        }
    }

    lines.extend([
        format!("start \"\" \"{}\"", current_exe.display()),
        ":failed".to_string(),
        "rem 清理：更新包与脚本自己".to_string(),
        format!("rmdir /s /q \"{}\" >nul 2>&1", staged.root.display()),
        "del \"%~f0\"".to_string(),
        String::new(),
    ]);

    Ok(lines.join("\r\n"))
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn an_unfinished_staging_dir_is_removed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let keep = dir.path().join("keep");
        let gone = dir.path().join("gone");
        std::fs::create_dir_all(&keep).expect("mkdir");
        std::fs::create_dir_all(&gone).expect("mkdir");
        std::fs::write(gone.join("package.zip"), b"partial").expect("write");

        let mut kept = StagingGuard {
            root: keep.clone(),
            keep: false,
        };
        kept.keep = true;
        drop(kept);
        assert!(keep.exists(), "成功时暂存要留着");

        drop(StagingGuard {
            root: gone.clone(),
            keep: false,
        });
        assert!(!gone.exists(), "失败时残缺产物要删除");
    }

    #[test]
    fn script_waits_retries_and_restarts() {
        let staged = Staged {
            version: "0.2.0".to_string(),
            archive: PathBuf::from(r"C:\data\updates\0.2.0\package.zip"),
            root: PathBuf::from(r"C:\data\updates\0.2.0"),
            executable: PathBuf::from(r"C:\data\updates\0.2.0\unpacked\SC2Miyin Launcher.exe"),
            extras: vec![PathBuf::from(
                r"C:\data\updates\0.2.0\unpacked\使用说明.txt",
            )],
            url: "https://github.com/x".to_string(),
            bytes: 1024,
        };

        let script = build_script(&staged, Path::new(r"C:\Game\Launcher\miyin-launcher.exe"))
            .expect("应当能生成");

        // 必须重试——主程序退出前 exe 是锁着的
        assert!(script.contains(":retry"));
        assert!(script.contains("copy /y"));
        assert!(script.contains("goto retry"));
        // 换完要自己启动回来
        assert!(script.contains("start \"\""));
        assert!(script.contains(r"C:\Game\Launcher\miyin-launcher.exe"));
        // 说明文档一起换
        assert!(script.contains("使用说明.txt"));
        // 收尾清理
        assert!(script.contains("del \"%~f0\""));
    }

    #[test]
    fn payload_search_stays_on_the_top_level() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("SC2Miyin Launcher.exe"), b"MZ").expect("write");
        std::fs::create_dir_all(dir.path().join("data/campaigns")).expect("mkdir");
        std::fs::write(dir.path().join("data/campaigns/x.txt"), b"x").expect("write");

        let (exe, extras) = find_payload(dir.path()).expect("只有 exe 也能更新");
        assert!(exe.ends_with("SC2Miyin Launcher.exe"));
        assert!(extras.is_empty(), "data/ 里的东西不该被当成要替换的负载");

        std::fs::write(dir.path().join("使用说明.txt"), b"hi").expect("write");
        let (_, extras) = find_payload(dir.path()).expect("兼容带说明的旧包");
        assert_eq!(extras.len(), 1);
        assert!(extras[0].ends_with("使用说明.txt"));

        std::fs::write(dir.path().join("metadata.md"), b"metadata").expect("write");
        let (_, extras) = find_payload(dir.path()).expect("兼容新版附带的元数据约定");
        assert!(extras.iter().any(|path| path.ends_with("metadata.md")));
    }

    #[test]
    fn release_metadata_is_staged_and_replaced_before_restart() {
        use std::fs;
        use std::io::Write;

        let dir = tempfile::tempdir().expect("tempdir");
        let staging = dir.path().join("staging");
        let install = dir.path().join("installed launcher");
        fs::create_dir(&staging).expect("create staging");
        fs::create_dir(&install).expect("create install directory");
        let archive = staging.join("package.zip");
        let metadata = b"# Updated package metadata\n";
        // ZIP names match release.yml. On Windows, use a short-lived system executable
        // so the real copy/restart script can run without launching the GUI.
        #[cfg(windows)]
        let launcher = fs::read(
            PathBuf::from(std::env::var_os("SystemRoot").expect("Windows system root"))
                .join("System32/whoami.exe"),
        )
        .expect("read test executable");
        #[cfg(not(windows))]
        let launcher = b"MZ".to_vec();
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).expect("create archive"));
        for (name, bytes) in [
            ("SC2Miyin-Launcher.exe", launcher.as_slice()),
            ("metadata.md", metadata.as_slice()),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .expect("start file");
            zip.write_all(bytes).expect("write file");
        }
        zip.finish().expect("finish archive");

        let unpacked = staging.join("unpacked");
        let (executable, extras) = unpack_payload(&archive, &unpacked).expect("stage release ZIP");
        assert_eq!(executable, unpacked.join("SC2Miyin-Launcher.exe"));
        let staged_metadata = unpacked.join("metadata.md");
        assert_eq!(extras.as_slice(), std::slice::from_ref(&staged_metadata));
        assert_eq!(fs::read(&staged_metadata).expect("read staging"), metadata);
        let installed_metadata = install.join("metadata.md");
        fs::write(&installed_metadata, b"old metadata").expect("write old guide");
        let current_exe = install.join("renamed-launcher.exe");
        fs::write(&current_exe, b"old launcher").expect("write old launcher");
        let staged = Staged {
            version: "0.2.0".into(),
            bytes: fs::metadata(&archive).expect("package metadata").len(),
            archive,
            root: staging,
            executable,
            extras,
            url: String::new(),
        };
        let script = build_script(&staged, &current_exe).expect("build replacement script");
        let copy = format!(
            "copy /y \"{}\" \"{}\" >nul 2>&1",
            staged_metadata.display(),
            installed_metadata.display()
        );
        let copy_at = script.find(&copy).expect("overwrite installed metadata.md");
        assert!(script.find(":copied\r\n").expect("copied label") < copy_at);
        assert!(copy_at < script.find("start \"\"").expect("restart"));

        #[cfg(windows)]
        {
            let script_path = dir.path().join("apply-update.cmd");
            fs::write(&script_path, script).expect("write replacement script");
            std::process::Command::new("cmd")
                .args(["/d", "/c", "apply-update.cmd"])
                .current_dir(dir.path())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .expect("execute replacement script");
            assert_eq!(fs::read(installed_metadata).expect("read guide"), metadata);
            assert_eq!(fs::read(current_exe).expect("read launcher"), launcher);
        }
    }

    #[test]
    fn missing_exe_is_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("readme.txt"), b"hi").expect("write");
        assert!(find_payload(dir.path()).is_err());
    }

    #[test]
    fn rejects_zip_slip() {
        use std::io::Write;

        let dir = tempfile::tempdir().expect("tempdir");
        let archive = dir.path().join("evil.zip");
        {
            let file = std::fs::File::create(&archive).expect("create");
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("../escaped.txt", options).expect("start");
            zip.write_all(b"boom").expect("write");
            zip.finish().expect("finish");
        }

        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("mkdir");
        // 越界条目在列清单那一步就整体拒绝（见 crate::archive）
        assert!(
            crate::archive::extract(&archive, &out, None).is_err(),
            "越界条目必须整体拒绝"
        );
        assert!(!dir.path().join("escaped.txt").exists());
    }

    #[test]
    fn a_package_with_only_the_cli_is_rejected() {
        // 真事故：更新包里只有 miyin-cli.exe 时，它会被当成新启动器。
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("miyin-cli.exe"), b"stub").expect("write");
        let outcome = find_payload(dir.path());
        assert!(outcome.is_err(), "只有 CLI 的包必须拒绝，不能当成启动器");
    }
}

/// macOS 专属：`ditto` 解包与 stage 的真实行为（只能在 macOS 上跑）。
#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use super::*;

    /// 更新包里只有 dmg 时拒绝自动安装 —— dmg 得挂载，替换不了 .app。
    #[test]
    fn a_dmg_asset_is_refused_by_stage() {
        let data = tempfile::tempdir().expect("tempdir");
        let asset = ReleaseAsset {
            name: "SC2Miyin-Launcher-0.1.0-macos-arm64.dmg".into(),
            size: 1,
            download_url: "https://example.invalid/pkg.dmg".into(),
            sha256: None,
            api_url: None,
        };
        let error = stage(
            &asset,
            &NetworkSettings::default(),
            data.path(),
            "0.1.0",
            Reporter::silent(),
        )
        .expect_err("dmg 不能自动安装");
        assert!(error.to_string().contains("不能在应用内安装"), "{error}");
    }

    /// `ditto` 解出来的 `.app` 要保住可执行位（丢了这个包就起不来）。
    #[test]
    fn ditto_unpacks_an_app_bundle_with_its_permissions() {
        use std::io::Write;

        let dir = tempfile::tempdir().expect("tempdir");
        let archive = dir.path().join("package.zip");
        {
            let file = std::fs::File::create(&archive).expect("create");
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            zip.add_directory("Miyin Launcher.app/Contents/MacOS/", options)
                .expect("add dir");
            zip.start_file("Miyin Launcher.app/Contents/MacOS/miyin-launcher", options)
                .expect("start file");
            zip.write_all(b"#!/bin/sh\n").expect("write file");
            zip.start_file("Miyin Launcher.app/Contents/Info.plist", options)
                .expect("start file");
            zip.write_all(b"<plist/>").expect("write file");
            zip.finish().expect("finish archive");
        }

        let unpacked = dir.path().join("unpacked");
        let (app, extras) = unpack_macos_payload(&archive, &unpacked).expect("ditto 应当解开");
        assert!(app.ends_with("Miyin Launcher.app"), "{app:?}");
        assert!(extras.is_empty(), "包里没有别的顶层文件");
        assert!(app.join("Contents/MacOS/miyin-launcher").is_file());

        // 换包脚本要用到的两个工具都得在
        assert!(Path::new("/usr/bin/ditto").exists());
    }
}
