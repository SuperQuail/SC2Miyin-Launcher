//! 内置的弥音鼠标指针（弥音 · 绯红星晶刃，上游仓库 <https://github.com/HXHndj/miyin-cursor>）。
//!
//! 启动器里有两处用到这套指针：
//!
//! - 「启动器内使用自定义鼠标指针」：前端引用 `ui/public/cursors/miyin/pointer/`
//!   下从 `.ani` 首帧取出的 32 px PNG，不经过这里；
//! - 「安装弥音鼠标指针」：把 `crates/miyin-core/assets/cursors/` 下的整套 `.ani`
//!   内嵌进二进制，写到当前用户目录，在 `HKCU\Control Panel\Cursors` 注册方案并
//!   立即生效 —— 全程不需要管理员权限。
//!
//! 17 项光标的顺序与 Windows「鼠标属性 → 指针 → 方案」下拉框里的一行一一对应
//! （见上游 `右键选择安装.inf` 的 `%SCHEME_NAME%` 一行）。

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// 在「鼠标属性 → 指针 → 方案」里显示的方案名。
pub const SCHEME_NAME: &str = "Miyin Crimson Air v0.1.0";

/// 指针文件在用户目录下的子目录名（与上游安装包一致）。
pub const FOLDER_NAME: &str = "MiyinCrimsonAir_v0_1_0";

/// 上游指针项目的仓库地址。
pub const REPO_URL: &str = "https://github.com/HXHndj/miyin-cursor";

/// 一项系统光标：注册表值名、界面上的中文名，以及内嵌的 `.ani` 文件。
pub struct CursorEntry {
    /// `HKCU\Control Panel\Cursors` 下的值名（如 `Arrow`、`AppStarting`）。
    pub value_name: &'static str,
    /// 中文名（仅用于提示与测试输出）。
    pub label: &'static str,
    /// 指针文件名（含扩展名）。
    pub file_name: &'static str,
    /// 内嵌的指针文件内容。
    pub bytes: &'static [u8],
}

macro_rules! cursor_entry {
    ($value:literal, $label:literal, $file:literal) => {
        CursorEntry {
            value_name: $value,
            label: $label,
            file_name: $file,
            bytes: include_bytes!(concat!("../assets/cursors/", $file)),
        }
    };
}

/// 全套 17 项系统光标，顺序即方案字符串里的顺序。
pub static ENTRIES: [CursorEntry; 17] = [
    cursor_entry!("Arrow", "正常选择", "Normal Select.ani"),
    cursor_entry!("Help", "帮助选择", "Help Select.ani"),
    cursor_entry!("AppStarting", "后台运行", "Work.ani"),
    cursor_entry!("Wait", "忙", "Busy.ani"),
    cursor_entry!("Crosshair", "精确选择", "Precision Select.ani"),
    cursor_entry!("IBeam", "文本选择", "Text Select.ani"),
    cursor_entry!("NWPen", "手写", "Handwriting.ani"),
    cursor_entry!("No", "不可用", "Unavailable.ani"),
    cursor_entry!("SizeNS", "垂直调整大小", "Vertical Resize.ani"),
    cursor_entry!("SizeWE", "水平调整大小", "Horizontal Resize.ani"),
    cursor_entry!("SizeNWSE", "对角线调整 1", "Diagonal Resize 1.ani"),
    cursor_entry!("SizeNESW", "对角线调整 2", "Diagonal Resize 2.ani"),
    cursor_entry!("SizeAll", "移动", "Move.ani"),
    cursor_entry!("UpArrow", "候选选择", "Alternate Select.ani"),
    cursor_entry!("Hand", "链接选择", "Link.ani"),
    cursor_entry!("Pin", "位置选择", "Location Select.ani"),
    cursor_entry!("Person", "人员选择", "Person Select.ani"),
];

/// 安装结果：方案名与指针文件落盘的目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorInstall {
    /// 注册的方案名。
    pub scheme_name: &'static str,
    /// 指针文件所在目录。
    pub directory: PathBuf,
    /// 写入的光标数量。
    pub count: usize,
}

/// 指针文件的落盘目录：`%LOCALAPPDATA%\MiyinLauncher\Cursors\MiyinCrimsonAir_v0_1_0`。
///
/// 固定放在用户目录而不是启动器的数据目录：数据目录允许用户改到任意位置，
/// 而注册表里的光标路径必须长期有效。
pub fn install_dir() -> Result<PathBuf> {
    let local = dirs::data_local_dir()
        .ok_or_else(|| Error::Cursor("无法定位当前用户的本地应用数据目录".to_string()))?;
    Ok(local
        .join("MiyinLauncher")
        .join("Cursors")
        .join(FOLDER_NAME))
}

/// 某个注册表值对应的指针文件完整路径。
fn entry_path(dir: &Path, entry: &CursorEntry) -> PathBuf {
    dir.join(entry.file_name)
}

/// 方案字符串：17 个指针文件的完整路径，按标准顺序用英文逗号连接。
///
/// `HKCU\Control Panel\Cursors\Schemes` 里每个方案就是这一行文本。
pub fn scheme_value(dir: &Path) -> String {
    ENTRIES
        .iter()
        .map(|entry| entry_path(dir, entry).display().to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// 把内嵌的 17 个指针文件写到 `dir`（已存在则覆盖）。
pub fn write_files(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for entry in &ENTRIES {
        std::fs::write(entry_path(dir, entry), entry.bytes)?;
    }
    Ok(())
}

/// 把弥音鼠标指针安装到当前用户并立即启用。
///
/// 文件写到 [`install_dir()`]，注册表只改当前用户（`HKCU`），不需要管理员权限：
///
/// 1. 在 `Control Panel\Cursors\Schemes` 下登记方案；
/// 2. 把当前指针逐项指向这些文件，并把 `Scheme Source` 标为用户方案；
/// 3. 调用 `SystemParametersInfo(SPI_SETCURSORS)` 让新指针立刻生效。
#[cfg(windows)]
pub fn install() -> Result<CursorInstall> {
    let dir = install_dir()?;
    write_files(&dir)?;
    register_scheme(&dir)?;
    apply_scheme()?;
    Ok(CursorInstall {
        scheme_name: SCHEME_NAME,
        directory: dir,
        count: ENTRIES.len(),
    })
}

/// 非 Windows 平台没有这套指针方案。
#[cfg(not(windows))]
pub fn install() -> Result<CursorInstall> {
    Err(Error::Cursor("鼠标指针安装仅支持 Windows".to_string()))
}

#[cfg(windows)]
fn register_scheme(dir: &Path) -> Result<()> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (cursors, _) = hkcu
        .create_subkey("Control Panel\\Cursors")
        .map_err(|error| Error::Cursor(format!("无法打开当前用户的鼠标指针设置：{error}")))?;
    let (schemes, _) = hkcu
        .create_subkey("Control Panel\\Cursors\\Schemes")
        .map_err(|error| Error::Cursor(format!("无法打开当前用户的指针方案列表：{error}")))?;

    schemes
        .set_value(SCHEME_NAME, &scheme_value(dir))
        .map_err(|error| Error::Cursor(format!("无法登记指针方案：{error}")))?;
    for entry in &ENTRIES {
        cursors
            .set_value(
                entry.value_name,
                &entry_path(dir, entry).display().to_string(),
            )
            .map_err(|error| Error::Cursor(format!("无法写入指针「{}」：{error}", entry.label)))?;
    }
    // Scheme Source = 1：方案来自用户自定义，而不是系统内置。
    cursors
        .set_value("Scheme Source", &1u32)
        .map_err(|error| Error::Cursor(format!("无法写入指针方案来源：{error}")))?;
    cursors
        .set_value("", &SCHEME_NAME)
        .map_err(|error| Error::Cursor(format!("无法写入当前指针方案名称：{error}")))?;
    Ok(())
}

#[cfg(windows)]
fn apply_scheme() -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };

    // SAFETY: SPI_SETCURSORS 不读取也不写入 pvParam（约定传空），调用后系统按注册表重新加载光标。
    let result = unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    result.map_err(|error| Error::Cursor(format!("无法让新指针立即生效：{error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 17 项光标齐全，注册表值名与文件名都不重复，且内嵌的确实是 `.ani` 文件。
    #[test]
    fn entries_cover_all_17_standard_cursors() {
        assert_eq!(ENTRIES.len(), 17);

        let mut values: Vec<&str> = ENTRIES.iter().map(|entry| entry.value_name).collect();
        values.sort_unstable();
        values.dedup();
        assert_eq!(values.len(), 17, "注册表值名不该重复");

        let mut names: Vec<&str> = ENTRIES.iter().map(|entry| entry.file_name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 17, "指针文件名不该重复");

        for entry in &ENTRIES {
            assert!(
                entry.bytes.starts_with(b"RIFF"),
                "{} 不是 RIFF 文件",
                entry.file_name
            );
            assert!(
                entry.bytes.windows(4).any(|w| w == b"ACON"),
                "{} 不是 ANI 动画光标",
                entry.file_name
            );
        }
    }

    /// 方案字符串是 17 个路径按标准顺序用逗号拼起来的一行。
    #[test]
    fn scheme_value_follows_the_standard_order() {
        // 用 Path::join 拼期望值：路径分隔符随平台变（Windows `\`、Unix `/`）。
        let dir = Path::new("Cursors").join("Test");
        let value = scheme_value(&dir);
        let parts: Vec<&str> = value.split(',').collect();
        assert_eq!(parts.len(), 17);
        assert_eq!(
            parts[0],
            dir.join("Normal Select.ani").display().to_string()
        );
        assert_eq!(parts[1], dir.join("Help Select.ani").display().to_string());
        assert_eq!(
            parts[16],
            dir.join("Person Select.ani").display().to_string()
        );
    }

    /// 落盘：17 个文件全部写出且内容与内嵌字节一致，重复执行可覆盖。
    #[test]
    fn write_files_writes_every_cursor() {
        let dir = tempfile::tempdir().unwrap();
        write_files(dir.path()).unwrap();
        for entry in &ENTRIES {
            let path = dir.path().join(entry.file_name);
            assert!(path.is_file(), "缺少 {}", entry.file_name);
            assert_eq!(std::fs::read(&path).unwrap(), entry.bytes);
        }
        write_files(dir.path()).unwrap();
    }

    /// 安装目录固定在 LOCALAPPDATA 下，与上游目录名一致。
    #[test]
    fn install_dir_ends_with_the_upstream_folder_name() {
        let dir = install_dir().unwrap();
        assert_eq!(
            dir.file_name().and_then(|name| name.to_str()),
            Some(FOLDER_NAME)
        );
    }
}
