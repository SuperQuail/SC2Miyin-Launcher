//! macOS 的更新替换逻辑：找 `.app` 包、生成替换脚本。
//!
//! 这里的函数**全是纯逻辑**（路径判断 + 字符串拼接），任何平台都能编译与单测 ——
//! macOS job 在 CI 里平时只保证编译，真正的覆盖靠 Windows 上跑的这些用例。
//! 只有 `ditto` / `/bin/sh` 那些系统调用留在 [`super::apply`] 的 macOS 分支里。

use std::path::{Path, PathBuf};

/// 把任意字符串塞进 `sh` 的单引号字面量里：单引号自身写成 `'\''`。
///
/// 单引号内 `$`、反引号、空格、`*` 都不展开，所以路径里的空格、`$`、中文都安全；
/// 只有单引号要额外转义。
pub fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// macOS 替换脚本需要的全部路径与进程信息。
///
/// 纯数据 + 纯字符串拼接：Windows 上也能单测脚本内容与路径转义，
/// 只有真正「跑起来」那部分才依赖 macOS（在 macOS 的 CI 里验证）。
#[derive(Debug, Clone)]
pub struct MacReplacePlan {
    /// 正在运行的启动器进程号 —— 脚本要等它退出（0 表示不用等，方便单测）。
    pub pid: u32,
    /// 解出来的新 `.app`。
    pub new_app: PathBuf,
    /// 当前运行的 `.app`：原地替换的目标。
    pub target_app: PathBuf,
    /// 旧版本先移到此处；新版本安装失败时用于回滚。
    pub backup_app: PathBuf,
    /// 更新暂存目录（成功后连更新包一起删除）。
    pub staging_root: PathBuf,
    /// 替换过程的日志 —— 程序已经退出了，出问题只能看这个文件。
    pub log: PathBuf,
}

/// 生成 macOS 的替换脚本内容（`/bin/sh` 可直接跑）。
///
/// 步骤：等旧进程退出 → 备份旧 `.app` → `ditto` 换上新 `.app` → 去隔离属性 →
/// 清暂存 → `open` 重启 → 删除脚本自身。中途失败则把旧包移回原位再重开。
pub fn build_macos_script(plan: &MacReplacePlan) -> String {
    let new_app = sh_quote(&plan.new_app.to_string_lossy());
    let target = sh_quote(&plan.target_app.to_string_lossy());
    let backup = sh_quote(&plan.backup_app.to_string_lossy());
    let staging = sh_quote(&plan.staging_root.to_string_lossy());
    let log = sh_quote(&plan.log.to_string_lossy());
    let pid = plan.pid;

    format!(
        r#"#!/bin/sh
# 由 SC2Miyin Launcher 的自动更新生成；运行完成后会删除自身。
set -u

NEW_APP={new_app}
TARGET={target}
BACKUP={backup}
STAGING={staging}
LOG={log}
PID={pid}

say() {{
  echo "$(date '+%Y-%m-%d %H:%M:%S') $1" >> "$LOG" 2>/dev/null
}}

mkdir -p "$(dirname "$LOG")" 2>/dev/null

# 1. 等旧进程退出：它没走之前，.app 里的可执行文件还占着
if [ "$PID" -gt 0 ]; then
  tries=0
  while kill -0 "$PID" 2>/dev/null; do
    tries=$((tries + 1))
    if [ "$tries" -ge 60 ]; then
      say "等待旧进程退出超时，放弃更新"
      exit 1
    fi
    sleep 1
  done
fi

# 2. 旧版本先挪走：新版本装不上还得靠它滚回来
mkdir -p "$(dirname "$BACKUP")" 2>/dev/null
rm -rf "$BACKUP"
if [ -e "$TARGET" ]; then
  if ! mv "$TARGET" "$BACKUP"; then
    say "备份旧版本失败：$TARGET"
    exit 1
  fi
fi

# 3. 换上新版本。ditto 保留 .app 的权限位、符号链接与扩展属性
if ! ditto "$NEW_APP" "$TARGET"; then
  say "安装新版本失败，回滚到旧版本"
  rm -rf "$TARGET"
  if [ -e "$BACKUP" ]; then
    mv "$BACKUP" "$TARGET"
    open "$TARGET"
  fi
  exit 1
fi

# 4. 去掉隔离属性：自动更新绕过了浏览器下载，不该再被 Gatekeeper 拦一道
xattr -dr com.apple.quarantine "$TARGET" >/dev/null 2>&1

say "已更新：$TARGET"

# 5. 清掉备份与暂存（更新包本体就在里面）
rm -rf "$BACKUP"
rm -rf "$STAGING"

# 6. 重新启动
open "$TARGET"

# 7. 脚本自己也不留
rm -f "$0"
"#
    )
}

/// 在解开的目录里找那个 `.app` 包。
///
/// 正常只有一个；真出现多个也按名字排序取第一个，保证结果稳定。
pub fn find_app_bundle(root: &Path) -> Option<PathBuf> {
    let mut bundles: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
        })
        .collect();
    bundles.sort();
    bundles.into_iter().next()
}

/// 从可执行文件的位置往上找它所属的 `.app` 包。
///
/// 例：`/Applications/Miyin Launcher.app/Contents/MacOS/miyin-launcher`
/// → `/Applications/Miyin Launcher.app`。找不到就是没在包内运行（`cargo run`、
/// 直接运行二进制），该情况无法原地替换。
pub fn current_app_bundle(current_exe: &Path) -> Option<PathBuf> {
    let mut path = current_exe;
    while let Some(parent) = path.parent() {
        if parent
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
        {
            return Some(parent.to_path_buf());
        }
        path = parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> MacReplacePlan {
        MacReplacePlan {
            pid: 4242,
            new_app: PathBuf::from(
                "/Users/miyin/Library/Application Support/Miyin Launcher/temp/updates/staging/unpacked/Miyin Launcher.app",
            ),
            target_app: PathBuf::from("/Applications/Miyin Launcher.app"),
            backup_app: PathBuf::from("/tmp/updates/previous.app"),
            staging_root: PathBuf::from("/tmp/updates"),
            log: PathBuf::from("/tmp/updates/apply.log"),
        }
    }

    #[test]
    fn sh_quote_keeps_dangerous_characters_literal() {
        assert_eq!(
            sh_quote("/Applications/Miyin Launcher.app"),
            "'/Applications/Miyin Launcher.app'"
        );
        // 单引号自己要被拆出来转义，否则路径里的引号会把脚本撑破
        assert_eq!(sh_quote("it's here"), "'it'\\''s here'");
        // $ 与反引号在单引号里不展开，原样保留
        assert_eq!(sh_quote("a$HOME`id`b"), "'a$HOME`id`b'");
        // 中文与空格：单引号内无需额外处理
        assert_eq!(
            sh_quote("/Users/弥音/App Support"),
            "'/Users/弥音/App Support'"
        );
    }

    #[test]
    fn mac_script_waits_for_the_old_process_and_replaces_the_bundle() {
        let script = build_macos_script(&plan());

        // 必须等旧进程退出，否则 .app 里的可执行文件还占着
        assert!(script.contains("kill -0 \"$PID\""), "{script}");
        assert!(script.contains("PID=4242"), "{script}");
        // 旧版本先挪走 + 用 ditto 换新包
        assert!(script.contains("mv \"$TARGET\" \"$BACKUP\""), "{script}");
        assert!(
            script.contains("ditto \"$NEW_APP\" \"$TARGET\""),
            "{script}"
        );
        // 换不上下得回去，并且要把旧版本重新打开
        assert!(script.contains("rm -rf \"$TARGET\""), "{script}");
        assert!(script.contains("mv \"$BACKUP\" \"$TARGET\""), "{script}");
        // 去掉隔离属性，免得 Gatekeeper 再拦一次
        assert!(
            script.contains("xattr -dr com.apple.quarantine \"$TARGET\""),
            "{script}"
        );
        // 换完重启 + 清理
        assert!(script.contains("open \"$TARGET\""), "{script}");
        assert!(script.contains("rm -rf \"$STAGING\""), "{script}");
        assert!(script.contains("rm -f \"$0\""), "{script}");
        // 路径都按单引号字面量写死，空格不会把参数切开
        assert!(
            script.contains("NEW_APP='/Users/miyin/Library/Application Support/"),
            "{script}"
        );
        assert!(
            script.contains("TARGET='/Applications/Miyin Launcher.app'"),
            "{script}"
        );
        // 脚本必须是 LF：CRLF 的 sh 脚本跑不起来
        assert!(!script.contains('\r'), "脚本里不许出现 CR");
    }

    #[test]
    fn mac_script_survives_a_path_with_a_quote_in_it() {
        let mut plan = plan();
        plan.target_app = PathBuf::from("/Applications/Miyin's Launcher.app");
        let script = build_macos_script(&plan);
        assert!(
            script.contains(r#"TARGET='/Applications/Miyin'\''s Launcher.app'"#),
            "{script}"
        );
    }

    #[test]
    fn pid_zero_skips_the_wait_so_the_script_can_be_tested() {
        let mut plan = plan();
        plan.pid = 0;
        let script = build_macos_script(&plan);
        assert!(script.contains("if [ \"$PID\" -gt 0 ]; then"), "{script}");
        assert!(script.contains("PID=0"), "{script}");
    }

    #[test]
    fn finds_the_app_bundle_next_to_plain_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("Miyin Launcher.app/Contents/MacOS"))
            .expect("mkdir");
        std::fs::write(dir.path().join("metadata.md"), b"metadata").expect("write");
        std::fs::create_dir_all(dir.path().join("not-an-app")).expect("mkdir");

        let app = find_app_bundle(dir.path()).expect("应当找到 .app");
        assert_eq!(app, dir.path().join("Miyin Launcher.app"));
    }

    #[test]
    fn no_app_bundle_is_reported_as_missing() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("SC2Miyin-Launcher.exe"), b"MZ").expect("write");
        assert!(
            find_app_bundle(dir.path()).is_none(),
            "Windows 的包不能被当成 mac 的更新包"
        );
    }

    #[test]
    fn locates_the_running_bundle_from_the_executable() {
        let exe = Path::new("/Applications/Miyin Launcher.app/Contents/MacOS/miyin-launcher");
        assert_eq!(
            current_app_bundle(exe).expect("应当定位到 .app"),
            PathBuf::from("/Applications/Miyin Launcher.app")
        );
        // 没在 .app 里跑（cargo run / 直接跑二进制）：没法原地替换
        assert!(
            current_app_bundle(Path::new("/Users/miyin/target/release/miyin-launcher")).is_none()
        );
        assert!(current_app_bundle(Path::new("miyin-launcher")).is_none());
    }
}
