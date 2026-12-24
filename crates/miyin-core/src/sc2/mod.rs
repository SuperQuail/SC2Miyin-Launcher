//! 星际争霸 II 领域模块。
//!
//! 目前包含：
//!
//! - [`build_info`]：`.build.info` 构建元数据解析
//! - [`discovery`]：安装的发现、校验与路径推导

pub mod build_info;
pub mod discovery;
#[cfg(target_os = "macos")]
pub mod macos;

pub use build_info::BuildInfo;
pub use discovery::{DiscoverySource, GameModEntry, Installation, MARKER};

/// 仅供测试夹具使用：按当前平台写出能通过校验的安装标记。
/// `#[doc(hidden)]`：不是公共 API，只为 `tests/` 集成测试复用同一套夹具。
/// 门控 `any(test, feature = "test-support")`：release 构建不带测试夹具；
/// 单元测试走 `cfg(test)`，集成测试由 self dev-dependency 打开
/// `test-support` feature（见 Cargo.toml）。
#[doc(hidden)]
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use std::path::Path;

    /// 安装根里必须存在、安装也不能覆盖的标记**文件**。
    /// macOS 的 `StarCraft II.app` 是目录，那里的标记文件是 `.build.info`。
    pub const MARKER_FILE: &str = if cfg!(target_os = "macos") {
        ".build.info"
    } else {
        super::discovery::MARKER
    };

    /// [`MARKER_FILE`] 的夹具内容。
    pub const MARKER_FILE_BODY: &[u8] = if cfg!(target_os = "macos") {
        b"Branch!STRING:0|Active!DEC:1|Version!STRING:0\nus|0|1.0.0.1\n"
    } else {
        b"stub"
    };

    /// 写完标记后安装根里的条目数（macOS 是 `.app` 包 + `.build.info` 两项）。
    pub const MARKER_ENTRIES: usize = if cfg!(target_os = "macos") { 2 } else { 1 };

    pub fn write_install_markers(root: &Path) {
        // 安装根（macOS 还有 .app 包）不存在就先建：Windows 上标记只是根目录下的一个文件，
        // 调用方不一定先建了根目录。
        #[cfg(target_os = "macos")]
        std::fs::create_dir_all(root.join(super::macos::MARKER_APP)).expect("create app bundle");
        #[cfg(not(target_os = "macos"))]
        std::fs::create_dir_all(root).expect("create install root");
        std::fs::write(root.join(MARKER_FILE), MARKER_FILE_BODY).expect("write marker");
    }
}
