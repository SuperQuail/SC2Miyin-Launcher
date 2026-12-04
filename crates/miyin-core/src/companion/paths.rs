//! companion 路径与占位符：包内路径只允许安全相对路径。

use std::path::{Component, Path, PathBuf};

use crate::{Error, Result};

/// 规范化包内相对路径；拒绝绝对路径、盘符、UNC、`..` 与控制字符。
pub(crate) fn relative_path(value: &str, field: &str, allow_root: bool) -> Result<String> {
    let value = value.trim();
    if value.chars().any(|ch| ch.is_control()) {
        return Err(Error::Companion(format!("{field} 含控制字符")));
    }
    let normalized = value.replace('\\', "/");
    if normalized.is_empty() || normalized == "." {
        return if allow_root {
            Ok(String::new())
        } else {
            Err(Error::Companion(format!("{field} 不能为空")))
        };
    }
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(Error::Companion(format!(
            "{field} 必须是包内相对路径：{value}"
        )));
    }
    let mut parts = Vec::new();
    for part in normalized.split('/').filter(|part| !part.is_empty()) {
        match part {
            "." => {}
            ".." => return Err(Error::Companion(format!("{field} 不能包含 ..：{value}"))),
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        return if allow_root {
            Ok(String::new())
        } else {
            Err(Error::Companion(format!("{field} 不能为空")))
        };
    }
    Ok(parts.join("/"))
}

/// 把包内相对路径拼到根目录；空串表示根本身。
pub(crate) fn join_root(root: &Path, relative: &str) -> PathBuf {
    if relative.is_empty() {
        root.to_path_buf()
    } else {
        root.join(relative)
    }
}

/// 替换唯一支持的占位符；任何残留花括号都拒绝。
pub(crate) fn render(value: &str, port: u16) -> Result<String> {
    let rendered = value.replace("{port}", &port.to_string());
    if rendered.contains(['{', '}']) {
        return Err(Error::Companion(format!("存在未知占位符：{value}")));
    }
    Ok(rendered)
}

/// 参数是否像路径；URL、普通 flag 与裸值不按路径处理。
pub(crate) fn looks_like_path(value: &str) -> bool {
    if value.starts_with("http://") || value.starts_with("https://") {
        return false;
    }
    value.starts_with(['.', '/', '\\'])
        || value.contains(['/', '\\'])
        || Path::new(value)
            .components()
            .any(|component| matches!(component, Component::Prefix(_) | Component::RootDir))
        || matches!(
            Path::new(value)
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("exe" | "com" | "bat" | "cmd")
        )
}

/// 裸程序名只能是无分隔符、无空白、无冒号的简单名。
pub(crate) fn is_bare_program(value: &str) -> bool {
    !value.is_empty()
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || ch == ':')
        && !value.contains(['/', '\\'])
}

/// shell 与 Windows 批处理不能作为面板程序。
pub(crate) fn validate_program(program: &str) -> Result<()> {
    let name = Path::new(program)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    if matches!(
        name.as_str(),
        "cmd" | "powershell" | "pwsh" | "sh" | "bash" | "zsh" | "wscript" | "cscript"
    ) {
        return Err(Error::Companion(format!(
            "面板不能通过 shell 启动：{program}"
        )));
    }
    let extension = Path::new(program)
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    if matches!(extension.as_deref(), Some("bat" | "cmd")) {
        return Err(Error::Companion(format!(
            "面板不能运行批处理文件：{program}"
        )));
    }
    if !looks_like_path(program) && !is_bare_program(program) {
        return Err(Error::Companion(format!(
            "面板程序必须是无冒号简单名或包内路径：{program}"
        )));
    }
    Ok(())
}

/// 拒绝把面板明确绑到非回环地址。
pub(crate) fn reject_public_host(command: &[String]) -> Result<()> {
    for (index, token) in command.iter().enumerate() {
        let lower = token.to_ascii_lowercase();
        if matches!(lower.as_str(), "0.0.0.0" | "::" | "[::]") || lower.contains("host=0.0.0.0") {
            return Err(Error::Companion("面板不允许监听非回环地址".into()));
        }
        if matches!(lower.as_str(), "--host" | "--bind")
            && command
                .get(index + 1)
                .is_some_and(|next| !matches!(next.as_str(), "127.0.0.1" | "localhost" | "[::1]"))
        {
            return Err(Error::Companion("面板不允许监听非回环地址".into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_reject_escape_and_normalize_root() {
        assert_eq!(relative_path(".", "root", true).unwrap(), "");
        assert_eq!(relative_path("a\\b/./c", "root", true).unwrap(), "a/b/c");
        for value in ["../a", "/a", "C:/a", "//server/share", "a/../../b", "a\nb"] {
            assert!(relative_path(value, "root", true).is_err(), "{value}");
        }
    }

    #[test]
    fn only_port_placeholder_is_allowed() {
        assert_eq!(
            render("http://127.0.0.1:{port}/", 1234).unwrap(),
            "http://127.0.0.1:1234/"
        );
        for value in ["{root}", "{content}", "{port", "{}"] {
            assert!(render(value, 1).is_err(), "{value}");
        }
    }

    #[test]
    fn path_like_arguments_are_distinguished_from_values() {
        for value in [
            "./server.js",
            "launcher/server.js",
            "C:\\x",
            "run.bat",
            "https://example.test/a",
        ] {
            assert_eq!(
                looks_like_path(value),
                !value.starts_with("https://"),
                "{value}"
            );
        }
        for value in ["--port", "1234", "node", "http.server"] {
            assert!(!looks_like_path(value), "{value}");
        }
    }
}
