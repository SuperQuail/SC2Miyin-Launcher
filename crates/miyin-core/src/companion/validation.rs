//! companion v1 纯静态校验；不启动进程，也不访问网络。

use std::collections::BTreeSet;

use reqwest::Url;

use crate::companion::CompanionManifest;
use crate::companion::paths::{
    is_bare_program, looks_like_path, reject_public_host, relative_path, render, validate_program,
};
use crate::{Error, Result};

/// 校验作者包清单。
///
/// `package_prefix` 是版本目录相对压缩包根的路径；`entries` 是整包条目，
/// 元组第二项 `true` 表示目录、`false` 表示文件。所有清单路径仍相对版本目录。
pub fn validate_manifest(
    manifest: &CompanionManifest,
    package_prefix: &str,
    entries: &[(String, bool)],
) -> Result<()> {
    validate_static(manifest, 1)?;
    let prefix = relative_path(package_prefix, "package_prefix", true)?;
    let index = EntryIndex::new(entries, &prefix);
    let root = content_root(manifest)?;
    index.require_dir(&root, "content.root")?;
    let has_game_dir = ["Maps", "Mods"]
        .into_iter()
        .any(|name| index.contains(&join_relative(&root, name)));
    let has_flat_payload = root.is_empty() && index.has_flat_payload();
    if !has_game_dir && !has_flat_payload {
        return Err(Error::Companion(
            "content.root 下必须存在 Maps 或 Mods；包根也可直接包含 .SC2Map/.SC2Mod 载荷".into(),
        ));
    }
    if !manifest.launcher.dir.trim().is_empty() && manifest.launcher.dir.trim() != "." {
        index.require_dir(&manifest.launcher.dir, "launcher.dir")?;
    }
    if let Some(ui) = &manifest.launcher.ui {
        index.require_file(&join_relative(ui, "index.html"), "launcher.ui/index.html")?;
    }
    if let Some(exe) = &manifest.launcher.exe {
        index.require_file(exe, "launcher.exe")?;
    }
    if let Some(runtime) = &manifest.runtime {
        if runtime.required || index.contains(&runtime.root) {
            index.require_dir(&runtime.root, "runtime.root")?;
        }
    }
    let Some(panel) = &manifest.panel else {
        return Ok(());
    };
    if let Some(cwd) = &panel.cwd {
        index.require_dir(cwd, "panel.cwd")?;
    }
    for (position, argument) in panel.command.iter().enumerate() {
        if !looks_like_path(argument) {
            continue;
        }
        let field = format!("panel.command[{position}]");
        if position == 0 {
            index.require_file(argument, &field)?;
        } else {
            require_entry_exists(&index, argument, &field)?;
        }
    }
    Ok(())
}

/// 启动前准备（环境变量 / 配置文件）的静态校验：路径必须安全，占位符只认 {sc2}。
fn validate_launcher_prep(launcher: &crate::companion::CompanionLauncher) -> Result<()> {
    let check_value = |value: &str, field: &str| -> Result<()> {
        let rest = value.replace("{sc2}", "");
        if rest.contains('{') || rest.contains('}') {
            return Err(Error::Companion(format!(
                "{field} 含未知占位符（仅支持 {{sc2}}）：{value}"
            )));
        }
        Ok(())
    };
    if let Some(env) = &launcher.env {
        for (key, value) in env {
            if key.trim().is_empty() || key.contains('=') || key.contains('\0') {
                return Err(Error::Companion(format!(
                    "launcher.env 的键名不合法：{key}"
                )));
            }
            check_value(value, "launcher.env")?;
        }
    }
    for (index, config) in launcher.config.iter().enumerate() {
        relative_path(
            &config.file,
            &format!("launcher.config[{index}].file"),
            false,
        )?;
        for (key, value) in &config.set {
            if key.trim().is_empty() || key.contains('=') {
                return Err(Error::Companion(format!(
                    "launcher.config[{index}].set 的键名不合法：{key}"
                )));
            }
            check_value(value, &format!("launcher.config[{index}].set"))?;
        }
    }
    Ok(())
}

/// 不依赖包条目的结构、安全与平台校验；生成启动计划前也执行。
pub(crate) fn validate_static(manifest: &CompanionManifest, port: u16) -> Result<()> {
    if port == 0 {
        return Err(Error::Companion("面板端口不能为 0".into()));
    }
    content_root(manifest)?;
    // 允许 "."：exe 式启动器常常就摆在包根
    relative_path(&manifest.launcher.dir, "launcher.dir", true)?;
    if let Some(ui) = &manifest.launcher.ui {
        relative_path(ui, "launcher.ui", false)?;
    }
    if let Some(exe) = &manifest.launcher.exe {
        relative_path(exe, "launcher.exe", false)?;
    }
    validate_launcher_prep(&manifest.launcher)?;
    let Some(panel) = &manifest.panel else {
        // 只有 exe 式启动器的包：没有面板可校验，但至少要有一个入口。
        if manifest.launcher.exe.is_none() {
            return Err(Error::Companion(
                "面板清单必须提供 panel 或 launcher.exe 之一".into(),
            ));
        }
        return validate_requirements(manifest);
    };
    if let Some(cwd) = &panel.cwd {
        relative_path(cwd, "panel.cwd", true)?;
    }
    if let Some(runtime) = &manifest.runtime {
        if runtime.kind != "portable-python" {
            return Err(Error::Companion(format!(
                "runtime.kind 只支持 portable-python：{}",
                runtime.kind
            )));
        }
        reject_runtime_on_macos()?;
        relative_path(&runtime.root, "runtime.root", false)?;
    }

    let command = &panel.command;
    let Some(program) = command.first() else {
        return Err(Error::Companion("面板清单缺少 panel.command".into()));
    };
    if program.trim().is_empty() {
        return Err(Error::Companion("panel.command[0] 为空".into()));
    }
    validate_program(program)?;
    if looks_like_path(program) {
        relative_path(program, "panel.command[0]", false)?;
    } else if !is_bare_program(program) {
        return Err(Error::Companion(
            "panel.command[0] 必须是无冒号简单名".into(),
        ));
    }
    for argument in &command[1..] {
        if argument.contains('\0') {
            return Err(Error::Companion("panel.command 含 NUL".into()));
        }
        render(argument, port)?;
        if looks_like_path(argument) {
            relative_path(argument, "panel.command 参数", true)?;
        }
    }
    reject_public_host(command)?;
    panel_url(&panel.url, port)?;

    let health = &panel.health;
    if health.path.contains(['\r', '\n']) {
        return Err(Error::Companion("health.path 不能含 CR/LF".into()));
    }
    if !health.path.starts_with('/') {
        return Err(Error::Companion("health.path 必须以 / 开头".into()));
    }
    if !health.expect.is_object() {
        return Err(Error::Companion("health.expect 必须是 JSON 对象".into()));
    }
    let base = panel_url(&panel.url, port)?;
    let joined = base
        .join(&health.path)
        .map_err(|error| Error::Companion(format!("health.path 不是有效 URL 路径：{error}")))?;
    validate_loopback_url(&joined, port)?;
    validate_requirements(manifest)?;
    Ok(())
}

/// 校验面板声明的最低星际争霸 II 版本；无法解析或版本不足时拒绝启动。
pub fn validate_game_version(minimum: Option<&str>, current: Option<&str>) -> Result<()> {
    let Some(minimum) = minimum.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(());
    };
    let current = current
        .ok_or_else(|| Error::Companion("无法读取当前星际争霸 II 版本，不能验证面板要求".into()))?;
    if crate::update::version::parse(minimum).is_none() {
        return Err(Error::Companion(format!(
            "面板要求的最低游戏版本无效：{minimum}"
        )));
    }
    if crate::update::version::parse(current).is_none() {
        return Err(Error::Companion(format!(
            "当前星际争霸 II 版本无法解析：{current}"
        )));
    }
    match crate::update::version::compare(current, minimum) {
        Some(std::cmp::Ordering::Less) => Err(Error::Companion(format!(
            "面板要求星际争霸 II {minimum} 或更高版本，当前为 {current}"
        ))),
        Some(_) => Ok(()),
        None => Err(Error::Companion(format!(
            "无法比较游戏版本（当前 {current}，要求 {minimum}）"
        ))),
    }
}

/// 返回规范化后的内容根；`.` 与空串都表示版本目录。
pub fn content_root(manifest: &CompanionManifest) -> Result<String> {
    relative_path(&manifest.content.root, "content.root", true)
}

/// 解析并限制为 `http://127.0.0.1:<port>`；不允许 userinfo。
pub(crate) fn panel_url(value: &str, port: u16) -> Result<Url> {
    let rendered = render(value.trim(), port)?;
    let url = Url::parse(&rendered)
        .map_err(|error| Error::Companion(format!("面板地址不是有效 URL：{error}")))?;
    validate_loopback_url(&url, port)?;
    Ok(url)
}

fn validate_loopback_url(url: &Url, port: u16) -> Result<()> {
    if url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.host_str() != Some("127.0.0.1")
        || url.port() != Some(port)
    {
        return Err(Error::Companion(format!(
            "面板地址必须是 http://127.0.0.1:{port}，且不能含 userinfo"
        )));
    }
    Ok(())
}

fn validate_requirements(manifest: &CompanionManifest) -> Result<()> {
    let Some(requirements) = &manifest.requirements else {
        return Ok(());
    };
    if !requirements.os.is_empty() {
        let mut matched = false;
        for os in &requirements.os {
            match os.trim().to_ascii_lowercase().as_str() {
                "windows" | "win" if cfg!(windows) => matched = true,
                "windows" | "win" => {}
                "macos" | "darwin" if cfg!(target_os = "macos") => matched = true,
                "macos" | "darwin" => {}
                _ => return Err(Error::Companion(format!("未知 requirements.os：{os}"))),
            }
        }
        if !matched {
            return Err(Error::Companion(format!(
                "面板只支持 {}",
                requirements.os.join("/")
            )));
        }
    }
    if !requirements.arch.is_empty() {
        let mut matched = false;
        for arch in &requirements.arch {
            let matches = match arch.trim().to_ascii_lowercase().as_str() {
                "x64" | "x86_64" | "amd64" => cfg!(target_arch = "x86_64"),
                "arm64" | "aarch64" => cfg!(target_arch = "aarch64"),
                _ => {
                    return Err(Error::Companion(format!(
                        "requirements.arch 只支持 x64/arm64：{arch}"
                    )));
                }
            };
            matched |= matches;
        }
        if !matched {
            return Err(Error::Companion("面板不支持当前架构".into()));
        }
    }
    Ok(())
}

/// macOS 不带面板运行时：portable-python 只提供 Windows 构建，
/// 没有对等的 mac 资产（docs/macos-port.md §2.4）。
fn reject_runtime_on_macos() -> Result<()> {
    if cfg!(target_os = "macos") {
        return Err(Error::Companion(
            "面板运行时不支持 macOS：portable-python 只提供 Windows 构建，\
             请改用自带运行时解释器的面板"
                .into(),
        ));
    }
    Ok(())
}

fn join_relative(prefix: &str, suffix: &str) -> String {
    if prefix.is_empty() {
        suffix.to_string()
    } else {
        format!("{prefix}/{suffix}")
    }
}

struct EntryIndex {
    files: BTreeSet<String>,
    dirs: BTreeSet<String>,
}

impl EntryIndex {
    fn new(entries: &[(String, bool)], prefix: &str) -> Self {
        let mut files = BTreeSet::new();
        let mut dirs = BTreeSet::from([String::new()]);
        for (path, is_dir) in entries {
            let Ok(path) = relative_path(path, "包条目", true) else {
                continue;
            };
            if !prefix.is_empty() {
                if path.eq_ignore_ascii_case(prefix) {
                    dirs.insert(String::new());
                    continue;
                }
                if path.len() <= prefix.len()
                    || !path
                        .get(..prefix.len())
                        .is_some_and(|candidate| candidate.eq_ignore_ascii_case(prefix))
                    || path.as_bytes().get(prefix.len()) != Some(&b'/')
                {
                    continue;
                }
            }
            let relative = if prefix.is_empty() {
                path
            } else {
                path.get(prefix.len() + 1..).unwrap_or_default().to_string()
            };
            if *is_dir {
                if relative.is_empty() {
                    dirs.insert(String::new());
                } else {
                    dirs.insert(relative.to_ascii_lowercase());
                    add_parents(&mut dirs, &relative);
                }
            } else {
                files.insert(relative.to_ascii_lowercase());
                add_parents(&mut dirs, &relative);
            }
        }
        Self { files, dirs }
    }

    fn contains(&self, path: &str) -> bool {
        let Ok(normalized) = relative_path(path, "包内路径", true) else {
            return false;
        };
        let key = normalized.to_ascii_lowercase();
        self.files.contains(&key) || self.dirs.contains(&key)
    }

    fn has_flat_payload(&self) -> bool {
        self.files.iter().chain(self.dirs.iter()).any(|path| {
            path.rsplit('/')
                .next()
                .is_some_and(|name| name.ends_with(".sc2map") || name.ends_with(".sc2mod"))
        })
    }

    fn require_file(&self, path: &str, field: &str) -> Result<()> {
        let normalized = relative_path(path, field, false)?;
        if self.files.contains(&normalized.to_ascii_lowercase()) {
            Ok(())
        } else {
            Err(Error::Companion(format!(
                "{field} 不存在于包内：{normalized}"
            )))
        }
    }

    fn require_dir(&self, path: &str, field: &str) -> Result<()> {
        let normalized = relative_path(path, field, true)?;
        if self.dirs.contains(&normalized.to_ascii_lowercase()) {
            Ok(())
        } else {
            Err(Error::Companion(format!(
                "{field} 目录不存在于包内：{normalized}"
            )))
        }
    }
}

fn add_parents(dirs: &mut BTreeSet<String>, path: &str) {
    let parts: Vec<&str> = path.split('/').collect();
    for index in 0..parts.len().saturating_sub(1) {
        dirs.insert(parts[..=index].join("/").to_ascii_lowercase());
    }
}

fn require_entry_exists(index: &EntryIndex, path: &str, field: &str) -> Result<()> {
    let normalized = relative_path(path, field, true)?;
    if index.contains(&normalized) {
        Ok(())
    } else {
        Err(Error::Companion(format!(
            "{field} 不存在于包内：{normalized}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::{CompanionContent, CompanionHealth, CompanionLauncher, CompanionPanel};

    fn manifest() -> CompanionManifest {
        CompanionManifest {
            content: CompanionContent {
                root: "content".into(),
            },
            launcher: CompanionLauncher {
                dir: "launcher".into(),
                ui: Some("launcher/ui".into()),
                exe: None,
                title: None,
                env: None,
                config: Vec::new(),
            },
            panel: Some(CompanionPanel {
                command: vec![
                    "node".into(),
                    "launcher/server.js".into(),
                    "--port".into(),
                    "{port}".into(),
                ],
                cwd: None,
                url: "http://127.0.0.1:{port}/".into(),
                health: CompanionHealth {
                    path: "/api/health".into(),
                    expect: serde_json::json!({"ok": true}),
                },
                ready_timeout_ms: None,
            }),
            runtime: None,
            requirements: None,
        }
    }

    fn entries() -> Vec<(String, bool)> {
        vec![
            ("content".into(), true),
            ("content/Maps".into(), true),
            ("content/Mods".into(), true),
            ("launcher".into(), true),
            ("launcher/ui".into(), true),
            ("launcher/ui/index.html".into(), false),
            ("launcher/server.js".into(), false),
        ]
    }

    #[test]
    fn validates_nested_package_and_prefix() {
        let prefixed = entries()
            .into_iter()
            .map(|(path, dir)| (format!("outer/version/{path}"), dir))
            .collect::<Vec<_>>();
        validate_manifest(&manifest(), "outer/version", &prefixed).unwrap();
        assert!(validate_manifest(&manifest(), "", &entries()).is_ok());
        assert!(validate_manifest(&manifest(), "", &entries()[..5]).is_err());
    }

    /// exe 式启动器可以就摆在包根，且不需要 web 面板。
    #[test]
    fn accepts_exe_only_manifest_with_root_launcher_dir() {
        let json = r#"{
            "content": {"root": "."},
            "launcher": {"dir": ".", "exe": "启动器.exe", "title": "启动器"}
        }"#;
        let manifest = crate::companion::parse_manifest(json).expect("清单应当解析通过");
        let entries = vec![
            ("Maps".to_string(), true),
            ("启动器.exe".to_string(), false),
        ];
        assert!(validate_manifest(&manifest, "", &entries).is_ok());
        // 缺 exe 又没有 panel 的清单要拒绝：那样卡片上没有任何入口。
        let empty = r#"{"content": {"root": "."}, "launcher": {"dir": "."}}"#;
        let manifest = crate::companion::parse_manifest(empty).expect("结构本身合法");
        assert!(validate_manifest(&manifest, "", &entries).is_err());
    }

    #[test]
    fn rejects_userinfo_unknown_placeholders_and_non_object_expect() {
        let mut value = manifest();
        let panel = value.panel.as_mut().expect("示例自带面板");
        panel.url = "http://user@127.0.0.1:{port}/".into();
        assert!(validate_static(&value, 1234).is_err());
        let panel = value.panel.as_mut().expect("示例自带面板");
        panel.url = "http://127.0.0.1:{port}/{other}".into();
        assert!(validate_static(&value, 1234).is_err());
        let panel = value.panel.as_mut().expect("示例自带面板");
        panel.url = "http://127.0.0.1:{port}/".into();
        panel.health.expect = serde_json::json!(true);
        assert!(validate_static(&value, 1234).is_err());
    }

    #[test]
    fn minimum_game_version_is_checked_without_guessing() {
        assert!(validate_game_version(None, None).is_ok());
        assert!(validate_game_version(Some("5.0.0"), Some("5.0.16.97579")).is_ok());
        assert!(validate_game_version(Some("5.0.0"), Some("4.9.0")).is_err());
        assert!(validate_game_version(Some("5.0.0"), None).is_err());
        assert!(validate_game_version(Some("not-a-version"), Some("5.0.0")).is_err());
    }

    #[test]
    fn content_root_is_available_to_installation_checks() {
        let mut value = manifest();
        value.content.root = ".".into();
        assert_eq!(content_root(&value).unwrap(), "");
        for root in ["../outside", "/absolute", "C:/absolute", "//server/share"] {
            value.content.root = root.into();
            assert!(content_root(&value).is_err(), "{root}");
        }
    }

    /// requirements.os 认 macOS，且未知写法要报「未知 requirements.os」。
    #[test]
    fn requirements_os_recognizes_macos_and_rejects_unknown_names() {
        let mut value = manifest();
        let requirements = crate::companion::CompanionRequirements {
            os: vec!["macos".into()],
            arch: Vec::new(),
            sc2_min_version: None,
            network: None,
        };
        value.requirements = Some(requirements.clone());
        let result = validate_requirements(&value);
        if cfg!(target_os = "macos") {
            assert!(result.is_ok(), "macOS 上 requirements.os=[macos] 应通过");
        } else {
            let error = result.expect_err("非 macOS 平台必须拒绝 macos 要求");
            assert!(error.to_string().contains("面板只支持"), "{error}");
        }

        // 旧写法 darwin 与 macos 等价
        value.requirements = Some(crate::companion::CompanionRequirements {
            os: vec!["darwin".into()],
            arch: Vec::new(),
            sc2_min_version: None,
            network: None,
        });
        assert_eq!(
            validate_requirements(&value).is_ok(),
            cfg!(target_os = "macos")
        );

        // 「mac」不是认得的写法，不能静默放过
        value.requirements = Some(crate::companion::CompanionRequirements {
            os: vec!["mac".into()],
            arch: Vec::new(),
            sc2_min_version: None,
            network: None,
        });
        let error = validate_requirements(&value).expect_err("「mac」必须报未知 requirements.os");
        assert!(
            error.to_string().contains("未知 requirements.os"),
            "{error}"
        );

        // Windows 专属清单在 macOS 上给明确拒绝
        value.requirements = Some(crate::companion::CompanionRequirements {
            os: vec!["windows".into()],
            arch: Vec::new(),
            sc2_min_version: None,
            network: None,
        });
        let result = validate_requirements(&value);
        if cfg!(windows) {
            assert!(
                result.is_ok(),
                "Windows 上 windows 专属清单应通过：{result:?}"
            );
        } else {
            // macOS 与其它平台都拒绝，文案点明面板要求的系统
            let error = result.expect_err("非 Windows 平台必须拒绝 windows 专属清单");
            assert!(error.to_string().contains("面板只支持 windows"), "{error}");
        }
        let _ = requirements;
    }

    /// macOS 上 portable-python 运行时必须给出明确错误（资产只有 Windows 构建）。
    #[test]
    fn portable_python_runtime_is_rejected_on_macos() {
        let mut value = manifest();
        value.runtime = Some(crate::companion::CompanionRuntime {
            kind: "portable-python".into(),
            root: "runtime".into(),
            required: true,
        });
        let result = validate_static(&value, 1234);
        if cfg!(target_os = "macos") {
            let error = result.expect_err("macOS 必须拒绝面板运行时");
            assert!(
                error.to_string().contains("面板运行时不支持 macOS"),
                "{error}"
            );
        } else {
            assert!(result.is_ok());
        }
    }
}
