//! macOS 启动实现：拉起游戏本体 / 编辑器 / 暴雪战网。
//!
//! Windows 直接 `Command::new(exe)` 就行；macOS 上 `preferred_launcher()` 等返回的
//! 是 `.app` 包目录，posix_spawn 执行不了目录 —— 要先解析出包内真正的可执行文件
//! （`miyin-core::sc2::macos::bundle_executable`），跑不起来再退回 `open -a --args`。
//!
//! 两条铁律（`docs/macos-port.md` §2.7）：
//! 1. 星际是 x86_64 二进制，Rosetta 2 没装时先给一句人话，别让用户对着
//!    「Bad CPU type in exec」猜；
//! 2. 启动的子进程要 `process_group(0)` 独立成组 —— 退出启动器不该顺手带走游戏。
//!
//! 本模块同时是 `commands/campaign.rs` 三个启动入口的唯一落点：
//! `*_process` 包装在所有平台编译，Windows 分支逐字保留原有行为。

use std::path::Path;

/// Rosetta 2 没装时给用户的指引（星际 II 的客户端是 x86_64）。
/// 只对 SC2 / 编辑器做检查：战网客户端是 Apple Silicon 原生程序。
#[cfg(target_os = "macos")]
fn ensure_rosetta() -> Result<(), String> {
    if miyin_core::sc2::macos::rosetta_installed() {
        return Ok(());
    }
    Err(
        "未检测到 Rosetta 2：星际争霸 II 的 macOS 客户端是 x86_64 程序，\
         依赖 Rosetta 2 转译运行。\n请在终端执行 \
         `softwareupdate --install-rosetta --agree-to-license` 安装后重试。"
            .to_string(),
    )
}

/// 把一个 `.app` 包跑起来：优先直接执行包内可执行文件，失败退 `open -a --args`。
///
/// `cwd` 是工作目录（游戏根 —— 切换器靠它找 `.build.info` 与 `Versions/`）；
/// `args` 是传给程序的参数（如要加载的地图路径）。
#[cfg(target_os = "macos")]
fn launch_bundle(app: &Path, cwd: Option<&Path>, args: &[&Path]) -> Result<(), String> {
    if app.extension().is_none_or(|ext| ext != "app") {
        // 不是 .app 包（理论上不会发生）：按普通可执行文件跑
        return spawn(app, cwd, args, true);
    }

    let direct = || {
        let executable = miyin_core::sc2::macos::bundle_executable(app)
            .ok_or_else(|| format!("无法在 {} 里定位可执行文件", app.display()))?;
        spawn(&executable, cwd, args, true)
    };
    if direct().is_ok() {
        return Ok(());
    }

    // 直接执行失败（权限、转译、包结构变化……）：退回 Launch Services，
    // 让系统按注册信息打开。注意 `open` 是发请求，不保证真跑起来了 ——
    // 这是尽力而为的最后一条路。
    let mut command = std::process::Command::new("open");
    command.arg("-a").arg(app);
    // `open` 自己会吞掉后续参数；要传给程序本身必须先放 `--args` 分隔符。
    command.arg("--args");
    for arg in args {
        command.arg(arg);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("无法打开 {}：{error}", app.display()))
}

/// 统一的子进程启动：静默、独立进程组、可指定工作目录。
#[cfg(target_os = "macos")]
fn spawn(executable: &Path, cwd: Option<&Path>, args: &[&Path], quiet: bool) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut command = Command::new(executable);
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    command.args(args);
    command.process_group(0);
    if quiet {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("启动 {} 失败：{error}", executable.display()))
}

/// 启动星际争霸 II（带着要加载的地图，可能为空）。
///
/// `app` 来自 `preferred_launcher()`：优先 SC2Switcher.app，退回 StarCraft II.app ——
/// 两者都是 `.app` 包，按 [`launch_bundle`] 解析。
#[cfg(target_os = "macos")]
pub(crate) fn launch_sc2(app: &Path, cwd: &Path, map: Option<&Path>) -> Result<(), String> {
    ensure_rosetta()?;
    let args: Vec<&Path> = map.into_iter().collect();
    launch_bundle(app, Some(cwd), &args)
}

/// 用编辑器打开一张地图（StarCraft II Editor.app）。
#[cfg(target_os = "macos")]
pub(crate) fn launch_editor(editor_app: &Path, map: &Path) -> Result<(), String> {
    ensure_rosetta()?;
    launch_bundle(editor_app, None, &[map])
}

/// 拉起暴雪战网客户端（`Battle.net.app`）。
#[cfg(target_os = "macos")]
pub(crate) fn open_battle_net(battle_net_app: &Path) -> Result<(), String> {
    launch_bundle(battle_net_app, None, &[])
}

// ---- campaign.rs 的唯一调用点：跨平台包装 ----------------------------------
//
// Windows 分支与上游 `commands/campaign.rs` 里的原始写法逐字一致（含错误文案）；
// macOS 走上面的解析流程；其余平台给明确错误。

/// `launch_game` 的战网启动步骤。
#[allow(unused_variables)]
pub(crate) fn launch_battle_net_process(battle_net: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new(battle_net)
            .spawn()
            .map_err(|error| format!("启动暴雪战网失败：{error}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        open_battle_net(battle_net)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err("当前平台不支持启动暴雪战网".to_string())
    }
}

/// `launch_game_with_map` 的游戏启动步骤。
#[allow(unused_variables)]
pub(crate) fn launch_sc2_process(
    launcher: &Path,
    game_root: &Path,
    map: &Path,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new(launcher)
            .current_dir(game_root)
            .arg(map)
            .spawn()
            .map_err(|error| format!("启动游戏失败：{error}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        launch_sc2(launcher, game_root, Some(map))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err("当前平台不支持启动游戏".to_string())
    }
}

/// `open_map_in_editor` 的编辑器启动步骤。
#[allow(unused_variables)]
pub(crate) fn launch_editor_process(editor: &Path, map: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new(editor)
            .arg(map)
            .spawn()
            .map_err(|error| format!("启动编辑器失败：{error}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        launch_editor(editor, map)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err("当前平台不支持启动编辑器".to_string())
    }
}

/// 编辑器的操作指引：Windows 的测试快捷键是 Ctrl+F9，macOS 是 ⌘F9。
pub(crate) fn editor_guidance(version_was_installed: bool) -> String {
    #[cfg(target_os = "macos")]
    let shortcut = "按 ⌘F9（菜单「测试文档」）开始游戏。";
    #[cfg(not(target_os = "macos"))]
    let shortcut = "按 Ctrl+F9（菜单「测试文档」）开始游戏。";
    let note = if version_was_installed {
        "注意：该地图此前不在游戏目录中，因此已安装其所属版本；当前启用的战役已随之变更。"
    } else {
        ""
    };
    format!("编辑器已打开此地图。{shortcut}{note}")
}
