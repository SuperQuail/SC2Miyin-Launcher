//! macOS（Apple Silicon）专属的安装发现辅助。
//!
//! 目录布局依据 `docs/macos-port.md` §1（2026-12 本机实测）：
//! 安装根 `/Applications/StarCraft II`，根上有 `.build.info` 与
//! `StarCraft II.app`（bootstrapper），客户端在
//! `Versions/Base<build>/SC2.app/Contents/MacOS/SC2`，全部为 x86_64（依赖 Rosetta 2）。
//! 用户数据目录是 `~/Library/Application Support/Blizzard/StarCraft II`。
//!
//! 本模块只做路径解析与存在性检查：Info.plist 用文本方式定位
//! `CFBundleExecutable`，不引入完整的 plist 解析器（见 `docs/macos-port.md` §2.1）。
//! 测试用假安装目录由 `sc2::test_support::write_install_markers` 生成。

use std::path::{Path, PathBuf};

/// macOS 安装根的校验标记：`.app` 包目录（bootstrapper）。
pub const MARKER_APP: &str = "StarCraft II.app";

/// Rosetta 2 的运行时标记路径（macOS 11+）。
const ROSETTA_MARKER: &str = "/Library/Apple/usr/share/rosetta/rosetta";

/// 安装根候选列表，按优先级排序；重复与不存在的一律由调用方再校验。
pub fn candidate_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    roots.push(PathBuf::from("/Applications/StarCraft II"));
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Applications").join("StarCraft II"));
    }

    // 兜底：有人把 .app 拖出了默认目录 —— 在两级 Applications 里扫一层
    // `*/StarCraft II.app`，把装着它的目录当候选安装根。
    // （不扫 `SC2.app`：那是 Versions/Base*/ 里的客户端包，`is_install_root`
    // 只认 `StarCraft II.app` + `.build.info`，扫进来也过不了校验。）
    for base in applications_bases() {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let candidate = dir.join(MARKER_APP);
            if candidate.is_dir() && !roots.contains(&dir) {
                roots.push(dir.clone());
            }
        }
    }

    roots
}

fn applications_bases() -> Vec<PathBuf> {
    let mut bases = vec![PathBuf::from("/Applications")];
    if let Some(home) = dirs::home_dir() {
        bases.push(home.join("Applications"));
    }
    bases
}

/// 校验目录是否为有效的 macOS 安装根：`.app` 包与 `.build.info` 必须同时存在。
pub fn is_install_root(root: &Path) -> bool {
    root.join(MARKER_APP).is_dir() && root.join(".build.info").is_file()
}

/// macOS 安装的各推导路径：`(executable, switcher, editor, documents_root)`。
///
/// `documents_root` 优先用户数据目录 `~/Library/Application Support/Blizzard/StarCraft II`，
/// 不存在时退回 `~/Documents/StarCraft II`（旧版布局，见 docs §2.1）。
pub fn layout(root: &Path) -> (PathBuf, Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let executable = root.join(MARKER_APP);
    let switcher = existing_dir(root.join("Support").join("SC2Switcher.app"));
    let editor = existing_dir(root.join("StarCraft II Editor.app"));
    let documents_root = match user_data_root() {
        Some(dir) if dir.is_dir() => Some(dir),
        _ => dirs::document_dir().map(|documents| documents.join("StarCraft II")),
    };
    (executable, switcher, editor, documents_root)
}

/// 默认的用户数据目录：`~/Library/Application Support/Blizzard/StarCraft II`。
pub fn user_data_root() -> Option<PathBuf> {
    dirs::home_dir().map(|home| {
        home.join("Library")
            .join("Application Support")
            .join("Blizzard")
            .join("StarCraft II")
    })
}

/// `.app` 包里真正可执行文件的位置。
///
/// 先按 `Contents/Info.plist` 的 `CFBundleExecutable` 定位；plist 读不出来
/// （比如二进制格式）或键缺失时，退回 `Contents/MacOS/` 下唯一的文件。
/// 都找不到返回 `None`，调用方给出明确错误而不是 panic。
pub fn bundle_executable(app: &Path) -> Option<PathBuf> {
    let macos_dir = app.join("Contents").join("MacOS");
    if let Some(name) = plist_executable_name(&app.join("Contents").join("Info.plist")) {
        let candidate = macos_dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    sole_file(&macos_dir)
}

/// 从 Info.plist 文本里取 `<key>CFBundleExecutable</key>` 之后的第一个 `<string>`。
fn plist_executable_name(plist: &Path) -> Option<String> {
    let text = std::fs::read_to_string(plist).ok()?;
    let marker = "<key>CFBundleExecutable</key>";
    let after_key = text.find(marker)? + marker.len();
    let rest = &text[after_key..];
    let open = rest.find("<string>")? + "<string>".len();
    let tail = &rest[open..];
    let close = tail.find("</string>")?;
    let name = tail[..close].trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// 目录下唯一的文件；不是恰好一个就返回 `None`（宁可交给上层报错，也不猜）。
fn sole_file(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut files = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file());
    let only = files.next()?;
    files.next().is_none().then_some(only)
}

fn existing_dir(path: PathBuf) -> Option<PathBuf> {
    path.is_dir().then_some(path)
}

/// 本机能否运行 x86_64 二进制（Rosetta 2 是否已安装）。
///
/// 两条路取或：运行时标记路径存在，或 `arch -x86_64` 真的能跑起来。
/// 两者都是推断（见 docs §2.1「未实测」），误判为未安装只会多提示一次安装命令。
pub fn rosetta_installed() -> bool {
    if Path::new(ROSETTA_MARKER).exists() {
        return true;
    }
    std::process::Command::new("arch")
        .args(["-x86_64", "/usr/bin/true"])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_PLIST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n<dict>\n\t<key>CFBundleIdentifier</key>\n\t<string>net.battle.bootstrapper</string>\n\t\
<key>CFBundleExecutable</key>\n\t<string>StarCraft II</string>\n\
</dict>\n</plist>\n";

    /// 造一个能通过校验的假 macOS 安装根。
    fn fake_install() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        crate::sc2::test_support::write_install_markers(dir.path());
        dir
    }

    #[test]
    fn install_root_requires_app_bundle_and_build_info() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join(MARKER_APP)).expect("app bundle");
        assert!(!is_install_root(dir.path()), "缺 .build.info 必须判为无效");

        std::fs::write(dir.path().join(".build.info"), b"stub").expect("build info");
        assert!(is_install_root(dir.path()));
    }

    #[test]
    fn candidate_roots_contain_the_default_location() {
        let roots = candidate_roots();
        assert!(
            roots.contains(&PathBuf::from("/Applications/StarCraft II")),
            "默认安装位置必须在候选列表里：{roots:?}"
        );
    }

    #[test]
    fn layout_derives_mac_paths() {
        let dir = fake_install();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Support").join("SC2Switcher.app")).expect("switcher");
        std::fs::create_dir_all(root.join("StarCraft II Editor.app")).expect("editor");

        let (executable, switcher, editor, documents_root) = layout(root);
        assert_eq!(executable, root.join(MARKER_APP));
        assert_eq!(switcher, Some(root.join("Support").join("SC2Switcher.app")));
        assert_eq!(editor, Some(root.join("StarCraft II Editor.app")));
        // 临时目录旁边不会有 Blizzard 用户数据，应退回 Documents 约定路径。
        assert!(
            documents_root
                .as_ref()
                .is_some_and(|dir| dir.ends_with("StarCraft II")),
            "documents_root 应落在 StarCraft II 用户目录：{documents_root:?}"
        );
    }

    #[test]
    fn bundle_executable_reads_info_plist() {
        let dir = tempfile::tempdir().expect("tempdir");
        let app = dir.path().join("StarCraft II.app");
        std::fs::create_dir_all(app.join("Contents").join("MacOS")).expect("bundle dirs");
        std::fs::write(app.join("Contents").join("Info.plist"), SAMPLE_PLIST).expect("plist");
        let binary = app.join("Contents").join("MacOS").join("StarCraft II");
        std::fs::write(&binary, b"stub").expect("binary");

        assert_eq!(bundle_executable(&app), Some(binary));
    }

    #[test]
    fn bundle_executable_falls_back_to_the_sole_binary() {
        let dir = tempfile::tempdir().expect("tempdir");
        let app = dir.path().join("SC2.app");
        std::fs::create_dir_all(app.join("Contents").join("MacOS")).expect("bundle dirs");
        // 二进制格式 plist 读不出文本：应退回 MacOS 目录下唯一文件
        std::fs::write(app.join("Contents").join("Info.plist"), [0u8, 1, 2, 3]).expect("plist");
        let binary = app.join("Contents").join("MacOS").join("SC2");
        std::fs::write(&binary, b"stub").expect("binary");

        assert_eq!(bundle_executable(&app), Some(binary.clone()));

        // 两个文件时无法确定，宁可返回 None 也不猜
        std::fs::write(app.join("Contents").join("MacOS").join("helper"), b"stub")
            .expect("second binary");
        assert_eq!(bundle_executable(&app), None, "两个候选时不能猜");
    }

    #[test]
    fn missing_plist_and_binary_return_none_without_panicking() {
        let dir = tempfile::tempdir().expect("tempdir");
        let app = dir.path().join("Empty.app");
        std::fs::create_dir_all(app.join("Contents").join("MacOS")).expect("bundle dirs");
        assert_eq!(bundle_executable(&app), None);
    }

    #[test]
    fn rosetta_probe_never_panics() {
        // 结果取决于本机是否装了 Rosetta，两种取值都合法；只验证可调用。
        let _ = rosetta_installed();
    }
}
