//! 客户端选用的热键档和数据语言。
use std::path::Path;

/// 只读取热键页需要的客户端设置。文件名不能用作路径。
#[derive(Default)]
pub struct Settings {
    pub profile: Option<String>,
    pub locale: Option<String>,
}

/// 资料语言与配置名来自同一份本地客户端设置。缺失时保留未知状态。
pub fn settings(documents: &Path) -> Settings {
    let path = documents.join("Variables.txt");
    let mut result = Settings::default();
    if !std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() < 1 << 20) {
        return result;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return result;
    };
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match name.trim().to_ascii_lowercase().as_str() {
            "hotkeyprofile" => result.profile = Some(value.to_string()),
            "localeiddata"
                if value.len() == 4 && value.bytes().all(|b| b.is_ascii_alphabetic()) =>
            {
                result.locale = Some(value.to_ascii_lowercase())
            }
            _ => {}
        }
    }
    result
}
