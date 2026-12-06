//! companion v1：读取作者包清单，校验路径并生成启动计划。

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::campaign::metadata::StandardMetadata;
use crate::companion::paths::{
    is_bare_program, join_root, looks_like_path, relative_path, render, validate_program,
};
use crate::companion::validation::{content_root, validate_static};
use crate::{Error, Result, safety};

pub use crate::companion::schema::{
    CompanionContent, CompanionExtension, CompanionHealth, CompanionLauncher, CompanionManifest,
    CompanionPanel, CompanionRequirements, CompanionRuntime,
};

/// 当前支持的面板契约版本。
pub const MIYIN_COMPANION_VERSION: u32 = 1;

/// 就绪超时缺省值：45 秒。
pub const DEFAULT_READY_TIMEOUT_MS: u64 = 45_000;

/// 解析 companion v1 JSON；旧扁平清单不再接受。
pub fn parse_manifest(text: &str) -> Result<CompanionManifest> {
    let mut manifest: CompanionManifest = serde_json::from_str(text)
        .map_err(|error| Error::Companion(format!("面板清单格式错误：{error}")))?;
    manifest.content.root = normalize_content_root(&manifest.content.root)?;
    if let Some(panel) = &manifest.panel {
        if !panel.health.expect.is_object() {
            return Err(Error::Companion("health.expect 必须是 JSON 对象".into()));
        }
    }
    Ok(manifest)
}

/// 独立规范化内容根；`.` 与空串表示版本目录。
pub fn normalize_content_root(value: &str) -> Result<String> {
    relative_path(value, "content.root", true)
}

/// 从版本目录的 `metadata.json` 读取 `miyin.companion` 指针。
pub fn read_extension(root: &Path) -> Result<Option<CompanionExtension>> {
    let path = safety::ensure_within(root, &root.join("metadata.json"))?;
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|error| {
        Error::Companion(format!("读取元数据失败（{}）：{error}", path.display()))
    })?;
    let metadata = StandardMetadata::parse(&text).map_err(|error| {
        Error::Companion(format!("元数据格式错误（{}）：{error}", path.display()))
    })?;
    Ok(metadata.companion())
}

/// 从版本目录读取清单。`extension.manifest` 与清单内路径都相对版本目录。
pub fn load_manifest(root: &Path, extension: &CompanionExtension) -> Result<CompanionManifest> {
    if !extension.supported_version() {
        return Err(Error::Companion(format!(
            "不支持的面板清单版本 {}（当前支持 v{MIYIN_COMPANION_VERSION}）",
            extension.version
        )));
    }
    if let Some(error) = extension
        .error
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Err(Error::Companion(format!("面板静态预检未通过：{error}")));
    }
    let relative = relative_path(&extension.manifest_path(), "companion.manifest", false)?;
    let path = safety::ensure_within(root, &join_root(root, &relative))?;
    let text = std::fs::read_to_string(&path).map_err(|error| {
        Error::Companion(format!("读取面板清单失败（{}）：{error}", path.display()))
    })?;
    parse_manifest(&text)
        .map_err(|error| Error::Companion(format!("{}（{}）", error, path.display())))
}

/// 校验清单并生成指定端口下的启动计划。
pub fn plan(manifest: &CompanionManifest, root: &Path, port: u16) -> Result<CompanionPlan> {
    validate_static(manifest, port)?;
    let root = safety::resolve(root)?;
    let content = content_root(manifest)?;
    let content_dir = package_path(&root, &content, true)?;
    let has_game_dir = ["Maps", "Mods"]
        .into_iter()
        .any(|name| package_path(&content_dir, name, true).is_ok());
    if !(has_game_dir || content.is_empty() && has_flat_payload(&content_dir)?) {
        return Err(Error::Companion(
            "content.root 下必须存在 Maps 或 Mods，或包根直接包含 .SC2Map/.SC2Mod 载荷".into(),
        ));
    }
    package_path(&root, &manifest.launcher.dir, true)?;
    if let Some(ui) = &manifest.launcher.ui {
        package_path(&root, &format!("{ui}/index.html"), false)?;
    }
    let Some(panel) = &manifest.panel else {
        return Err(Error::Companion(
            "这个版本只有 exe 式启动器，没有 web 控制面板".into(),
        ));
    };
    if let Some(runtime) = &manifest.runtime {
        if runtime.required {
            package_path(&root, &runtime.root, true)?;
        }
    }

    let command = panel
        .command
        .iter()
        .map(|argument| render(argument, port))
        .collect::<Result<Vec<_>>>()?;
    let raw_program = &command[0];
    validate_program(raw_program)?;
    let program = if looks_like_path(raw_program) {
        let relative = relative_path(raw_program, "panel.command[0]", false)?;
        package_path(&root, &relative, false)?
            .to_string_lossy()
            .into_owned()
    } else if is_bare_program(raw_program) {
        raw_program.clone()
    } else {
        return Err(Error::Companion(
            "panel.command[0] 必须是无冒号简单名".into(),
        ));
    };
    let args = command[1..]
        .iter()
        .map(|argument| {
            if !looks_like_path(argument) {
                return Ok(argument.clone());
            }
            let relative = relative_path(argument, "panel.command 参数", true)?;
            package_path(&root, &relative, false)
                .or_else(|_| package_path(&root, &relative, true))
                .map(|path| path.to_string_lossy().into_owned())
        })
        .collect::<Result<Vec<_>>>()?;
    let cwd = match panel.cwd.as_deref() {
        Some(value) => package_path(&root, &relative_path(value, "panel.cwd", true)?, true)?,
        None => root.clone(),
    };
    let url = crate::companion::validation::panel_url(&panel.url, port)?.to_string();
    let base = reqwest::Url::parse(&url)
        .map_err(|error| Error::Companion(format!("面板地址无效：{error}")))?;
    let health_url = base
        .join(&panel.health.path)
        .map_err(|error| Error::Companion(format!("health.path 无效：{error}")))?
        .to_string();
    let timeout = Duration::from_millis(
        panel
            .ready_timeout_ms
            .unwrap_or(DEFAULT_READY_TIMEOUT_MS)
            .clamp(500, 120_000),
    );
    Ok(CompanionPlan {
        program,
        args,
        cwd,
        url,
        health_url,
        expect: panel.health.expect.clone(),
        timeout,
    })
}

fn has_flat_payload(root: &Path) -> Result<bool> {
    let mut found = false;
    for entry in std::fs::read_dir(root).map_err(|error| {
        Error::Companion(format!("无法读取内容根（{}）：{error}", root.display()))
    })? {
        let entry =
            entry.map_err(|error| Error::Companion(format!("无法读取内容根条目：{error}")))?;
        if entry
            .file_name()
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".sc2map")
            || entry
                .file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".sc2mod")
        {
            found = true;
            break;
        }
    }
    Ok(found)
}

fn package_path(root: &Path, relative: &str, directory: bool) -> Result<PathBuf> {
    let relative = relative_path(relative, "包内路径", true)?;
    let path = safety::ensure_within(root, &join_root(root, &relative))?;
    let valid = if directory {
        path.is_dir()
    } else {
        path.is_file()
    };
    if valid {
        Ok(path)
    } else {
        Err(Error::Companion(format!(
            "包内路径不存在或类型不正确：{}",
            path.display()
        )))
    }
}

/// 校验并替换占位符后的启动计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionPlan {
    /// 可执行程序；包内路径已解析为绝对路径。
    pub program: String,
    /// 程序参数；包内路径已解析为绝对路径。
    pub args: Vec<String>,
    /// 工作目录。
    pub cwd: PathBuf,
    /// 面板地址。
    pub url: String,
    /// 健康检查地址。
    pub health_url: String,
    /// 响应正文必须包含的 JSON 对象子集。
    pub expect: serde_json::Value,
    /// 就绪超时。
    pub timeout: Duration,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EXAMPLE: &str = r#"{
      "content": {"root": "content"},
      "launcher": {"dir": "launcher", "ui": "launcher/ui"},
      "panel": {
        "command": ["node", "launcher/server.js", "--port", "{port}"],
        "url": "http://127.0.0.1:{port}/",
        "health": {"path": "/api/health", "expect": {"ok": true}}
      }
    }"#;

    #[test]
    fn parses_v1_and_rejects_old_flat_schema() {
        let manifest = parse_manifest(EXAMPLE).unwrap();
        assert_eq!(manifest.content.root, "content");
        let panel = manifest.panel.as_ref().expect("示例自带面板");
        assert_eq!(panel.health.expect, json!({"ok": true}));
        assert!(parse_manifest(r#"{"command":["node"],"url":"http://127.0.0.1:1"}"#).is_err());
    }

    #[test]
    fn extension_defaults_and_optional_error_serialization() {
        let extension: CompanionExtension = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert_eq!(extension.manifest_path(), "package.json");
        assert!(extension.supported_version());
        assert!(extension.error.is_none());
        let json = serde_json::to_value(&extension).unwrap();
        assert!(json.get("manifest").is_none());
        assert!(json.get("error").is_none());
    }

    #[test]
    fn load_checks_version_error_and_manifest_escape() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("package.json"), EXAMPLE).unwrap();
        let extension = CompanionExtension {
            version: 1,
            manifest: None,
            error: None,
            exe: None,
            title: None,
            launch: None,
            panel: None,
        };
        assert!(load_manifest(root.path(), &extension).is_ok());
        let newer = CompanionExtension {
            version: 2,
            ..extension.clone()
        };
        assert!(load_manifest(root.path(), &newer).is_err());
        let warning = CompanionExtension {
            error: Some("缺少 UI".into()),
            ..extension.clone()
        };
        assert!(load_manifest(root.path(), &warning).is_err());
        let escape = CompanionExtension {
            manifest: Some("../package.json".into()),
            ..extension
        };
        assert!(load_manifest(root.path(), &escape).is_err());
    }

    #[test]
    fn plan_uses_nested_paths_and_rejects_unsafe_urls() {
        let root = tempfile::tempdir().unwrap();
        for dir in ["content/Maps", "content/Mods", "launcher/ui"] {
            std::fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        std::fs::write(root.path().join("launcher/ui/index.html"), "").unwrap();
        std::fs::write(root.path().join("launcher/server.js"), "").unwrap();
        let manifest = parse_manifest(EXAMPLE).unwrap();
        let launch_plan = plan(&manifest, root.path(), 39123).unwrap();
        // CI 的临时目录在短路径（RUNNER~1）下；plan() 用 safety::resolve 归一化，比较前对齐。
        let expected_root = crate::safety::resolve(root.path()).unwrap();
        assert_eq!(launch_plan.program, "node");
        assert_eq!(
            launch_plan.args[0].replace('\\', "/"),
            expected_root
                .join("launcher/server.js")
                .to_string_lossy()
                .replace('\\', "/")
        );
        assert_eq!(launch_plan.args[2], "39123");
        assert_eq!(launch_plan.health_url, "http://127.0.0.1:39123/api/health");
        assert_eq!(launch_plan.expect, json!({"ok": true}));
        let mut bad = manifest;
        bad.panel.as_mut().expect("示例自带面板").url = "http://user@127.0.0.1:{port}/".into();
        assert!(plan(&bad, root.path(), 39123).is_err());
    }

    /// 契约里的面板数据目录：`--data-dir .miyin-data` 要按版本目录解析成绝对路径。
    /// 目录由启动器在导入时建好，所以静态校验（要求路径存在）能过。
    #[test]
    fn data_dir_argument_resolves_inside_the_version_directory() {
        let root = tempfile::tempdir().unwrap();
        for dir in ["content/Maps", "launcher/ui"] {
            std::fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        std::fs::write(root.path().join("launcher/server.js"), "").unwrap();
        std::fs::write(root.path().join("launcher/ui/index.html"), "").unwrap();
        std::fs::create_dir_all(root.path().join(crate::library::PANEL_DATA_DIR)).unwrap();

        let text = EXAMPLE.replace("\"--port\"", "\"--data-dir\", \".miyin-data\", \"--port\"");
        let launch_plan = plan(&parse_manifest(&text).unwrap(), root.path(), 39124).unwrap();
        let expected_root = crate::safety::resolve(root.path()).unwrap();
        assert_eq!(
            launch_plan.args[2].replace('\\', "/"),
            expected_root
                .join(crate::library::PANEL_DATA_DIR)
                .to_string_lossy()
                .replace('\\', "/")
        );
    }
}
