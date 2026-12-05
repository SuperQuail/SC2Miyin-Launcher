//! 战役自带控制面板：作者包清单、静态校验、健康检查与进程树。

mod health;
mod manifest;
mod paths;
mod port;
mod process;
mod schema;
mod validation;
#[cfg(windows)]
mod windows_process;

pub use health::HEALTH_POLL_INTERVAL;
pub use manifest::{
    CompanionContent, CompanionExtension, CompanionHealth, CompanionLauncher, CompanionManifest,
    CompanionPanel, CompanionPlan, CompanionRequirements, CompanionRuntime,
    DEFAULT_READY_TIMEOUT_MS, MIYIN_COMPANION_VERSION, load_manifest, normalize_content_root,
    parse_manifest, plan, read_extension,
};
pub use port::{ensure_port_owner, free_port};
pub use process::CompanionProcess;
pub use validation::{content_root, validate_game_version, validate_manifest};
