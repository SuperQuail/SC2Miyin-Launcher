//! companion 包静态预检：清单、内容根与面板可用性分开判断。

use crate::campaign::HealthIssue;
use crate::campaign::contents::Contents;
use crate::campaign::metadata::decode_text;
use crate::companion::{self, CompanionExtension};

use super::paths::safe_entry_path;
use super::types::Entry;
use super::{entry_path, read_entry};

pub(super) struct CompanionLayout {
    pub extension: Option<CompanionExtension>,
    /// 相对压缩包根的内容根；无法确定时回退普通包布局。
    pub content_root: Option<String>,
    pub issue: Option<HealthIssue>,
}

pub(super) fn inspect(
    archive: &mut Contents,
    entries: &[Entry],
    package_prefix: &str,
    extension: Option<CompanionExtension>,
    issues: &mut Vec<HealthIssue>,
) -> CompanionLayout {
    let Some(mut extension) = extension else {
        return CompanionLayout {
            extension: None,
            content_root: None,
            issue: None,
        };
    };
    if !extension.supported_version() {
        let message = format!(
            "控制面板契约 v{} 不受支持，当前只支持 v{}",
            extension.version,
            companion::MIYIN_COMPANION_VERSION
        );
        let issue = HealthIssue::warning("COMPANION_VERSION_UNSUPPORTED", message).with_hint(
            "战役内容仍可安装；请让包作者改用受支持的 companion v1 清单后再使用控制面板",
        );
        extension.error = Some(issue.message.clone());
        issues.push(issue.clone());
        // 未来版本无法解释 content.root；回退到普通包布局，不猜着安装。
        return CompanionLayout {
            extension: Some(extension),
            content_root: None,
            issue: Some(issue),
        };
    }

    let relative = match safe_entry_path(&extension.manifest_path()) {
        Some(path) => path,
        None => {
            let issue = HealthIssue::warning("COMPANION_UNAVAILABLE", "控制面板清单路径不安全")
                .with_hint("清单必须是版本目录内的相对路径");
            return unavailable(extension, issue, None, issues);
        }
    };
    let manifest_path = join_prefix(
        package_prefix,
        &relative.to_string_lossy().replace('\\', "/"),
    );
    let Some(entry) = entries
        .iter()
        .find(|entry| entry_path(entry) == manifest_path)
    else {
        let issue = HealthIssue::warning(
            "COMPANION_UNAVAILABLE",
            format!("找不到控制面板清单：{}", extension.manifest_path()),
        )
        .with_hint("战役内容仍可安装；请让包作者补齐清单后再使用控制面板");
        return unavailable(extension, issue, None, issues);
    };
    let Some(bytes) = read_entry(archive, entry.index) else {
        let issue = HealthIssue::warning("COMPANION_UNAVAILABLE", "控制面板清单无法读取")
            .with_hint("战役内容仍可安装；请检查压缩包是否完整");
        return unavailable(extension, issue, None, issues);
    };
    let text = decode_text(&bytes);
    let parsed = serde_json::from_str::<serde_json::Value>(&text);
    // 把 exe 式启动器回填进扩展：界面靠它决定显示哪一组按钮，不用再读一遍清单。
    if let Ok(value) = &parsed {
        if let Some(launcher) = value.get("launcher") {
            extension.exe = launcher
                .get("exe")
                .and_then(|exe| exe.as_str())
                .map(|exe| exe.replace('\\', "/"));
            extension.title = launcher
                .get("title")
                .and_then(|title| title.as_str())
                .map(str::to_string);
        }
        // 有没有 web 面板：界面据此决定显不显示「进入自定义启动器」那一组按钮
        extension.panel = Some(value.get("panel").is_some());
    }
    let content = match parsed {
        Ok(value) => match value
            .get("content")
            .and_then(|content| content.get("root"))
            .and_then(|root| root.as_str())
        {
            Some(root) => match companion::normalize_content_root(root) {
                Ok(content) => content,
                Err(error) => {
                    let issue = HealthIssue::broken(
                        "COMPANION_CONTENT_ROOT",
                        format!("控制面板 content.root 无效：{error}"),
                    )
                    .with_hint("content.root 必须是版本目录内的相对路径，不能使用 ..、盘符或 UNC");
                    extension.error = Some(issue.message.clone());
                    issues.push(issue.clone());
                    return CompanionLayout {
                        extension: Some(extension),
                        content_root: None,
                        issue: Some(issue),
                    };
                }
            },
            None => {
                let issue = HealthIssue::broken(
                    "COMPANION_CONTENT_ROOT",
                    "控制面板清单缺少 content.root，无法确定安装内容",
                )
                .with_hint("companion v1 必须声明 content.root；战役内容不能按猜测安装");
                extension.error = Some(issue.message.clone());
                issues.push(issue.clone());
                return CompanionLayout {
                    extension: Some(extension),
                    content_root: None,
                    issue: Some(issue),
                };
            }
        },
        Err(error) => {
            let issue = HealthIssue::broken(
                "COMPANION_CONTENT_ROOT",
                format!("控制面板清单不是有效 JSON，无法确定 content.root：{error}"),
            )
            .with_hint("请按 companion v1 文档修正 package.json 后再导入");
            extension.error = Some(issue.message.clone());
            issues.push(issue.clone());
            return CompanionLayout {
                extension: Some(extension),
                content_root: None,
                issue: Some(issue),
            };
        }
    };
    let content_root = join_prefix(package_prefix, &content);
    let manifest = match companion::parse_manifest(&text) {
        Ok(manifest) => manifest,
        Err(error) => {
            let issue = HealthIssue::warning(
                "COMPANION_UNAVAILABLE",
                format!("控制面板不可用：{error}"),
            )
            .with_hint(
                "战役内容仍按 content.root 安装；请按 companion v1 文档修正清单后再使用控制面板",
            );
            return unavailable(extension, issue, Some(content_root), issues);
        }
    };

    let listing: Vec<(String, bool)> = entries
        .iter()
        .map(|entry| {
            (
                entry_path(entry),
                archive
                    .entries()
                    .get(entry.index)
                    .is_some_and(|item| item.is_dir),
            )
        })
        .collect();
    if let Err(error) = companion::validate_manifest(&manifest, package_prefix, &listing) {
        let issue =
            HealthIssue::warning("COMPANION_UNAVAILABLE", format!("控制面板不可用：{error}"))
                .with_hint("战役内容仍可安装；修复清单、运行时或系统要求后再使用控制面板");
        return unavailable(extension, issue, Some(content_root), issues);
    }

    CompanionLayout {
        extension: Some(extension),
        content_root: Some(content_root),
        issue: None,
    }
}

fn unavailable(
    mut extension: CompanionExtension,
    issue: HealthIssue,
    content_root: Option<String>,
    issues: &mut Vec<HealthIssue>,
) -> CompanionLayout {
    extension.error = Some(issue.message.clone());
    issues.push(issue.clone());
    CompanionLayout {
        extension: Some(extension),
        content_root,
        issue: Some(issue),
    }
}

/// 内容根提升到版本根后，元数据路径也必须去掉 content.root 前缀。
pub(super) fn normalize_metadata_paths(
    declared: &mut super::declared::Declared,
    package_prefix: &str,
    content_root: &str,
) {
    let Ok(relative) = std::path::Path::new(content_root).strip_prefix(package_prefix) else {
        return;
    };
    let prefix = relative.to_string_lossy().replace('\\', "/");
    if prefix.is_empty() {
        return;
    }
    for value in [
        &mut declared.main_map,
        &mut declared.doc,
        &mut declared.cover,
    ] {
        let Some(current) = value.as_deref() else {
            continue;
        };
        let normalized = current.replace('\\', "/");
        if let Some(stripped) = normalized
            .strip_prefix(&prefix)
            .and_then(|rest| rest.strip_prefix('/'))
        {
            *value = Some(stripped.to_string());
        }
    }
}

pub(super) fn join_prefix(prefix: &str, relative: &str) -> String {
    if prefix.is_empty() {
        relative.to_string()
    } else if relative.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix}/{relative}")
    }
}
