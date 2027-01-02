//! companion 包解压：保留完整版本目录，再把 content.root 提升到版本根。

use std::path::{Path, PathBuf};

use crate::error::Result;

pub fn extract_to(
    package: &Path,
    version_root: &str,
    content_root: &str,
    destination: &Path,
    password: Option<&str>,
) -> Result<super::ExtractStats> {
    let stats = super::extract_to_with_password(package, version_root, destination, password)?;
    let content_path = PathBuf::from(content_root);
    let Ok(relative) = content_path.strip_prefix(version_root) else {
        return Ok(stats);
    };
    if relative.as_os_str().is_empty() {
        return Ok(stats);
    }
    let source = crate::safety::ensure_within(destination, &destination.join(relative))?;

    for item in std::fs::read_dir(&source)? {
        let item = item?;
        let name = item.file_name();
        let target = crate::safety::ensure_within(destination, &destination.join(&name))?;
        if target.exists() {
            return Err(crate::Error::PackageRejected(format!(
                "控制面板 content.root 与版本目录内容重名：{}",
                name.to_string_lossy()
            )));
        }
        crate::platform::rename_locked_or_retry(&item.path(), &target)?;
    }
    let _ = std::fs::remove_dir_all(&source);
    Ok(stats)
}

/// 导入后让清单描述版本目录的真实布局；清单本身不可用时不影响内容安装。
pub fn normalize_manifest(
    root: &Path,
    extension: Option<&crate::companion::CompanionExtension>,
) -> Result<()> {
    let Some(extension) = extension else {
        return Ok(());
    };
    let Ok(path) = crate::safety::ensure_within(root, &root.join(extension.manifest_path())) else {
        return Ok(());
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let Ok(mut document) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(());
    };
    let Some(content) = document
        .get_mut("content")
        .and_then(|value| value.as_object_mut())
    else {
        return Ok(());
    };
    if content.get("root").and_then(|value| value.as_str()) == Some(".") {
        return Ok(());
    }
    content.insert("root".to_string(), serde_json::json!("."));
    let text = serde_json::to_string_pretty(&document)
        .map_err(|error| crate::Error::Companion(format!("无法序列化控制面板清单：{error}")))?;
    std::fs::write(path, text).map_err(|error| {
        crate::Error::Companion(format!("无法写入归一化后的控制面板清单：{error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_content_root_is_promoted_without_losing_panel_assets() {
        let package = tempfile::tempdir().expect("package");
        std::fs::create_dir_all(package.path().join("content/Maps/CustomCampaigns/Demo"))
            .expect("content");
        std::fs::create_dir_all(package.path().join("launcher/ui")).expect("launcher");
        std::fs::write(
            package
                .path()
                .join("content/Maps/CustomCampaigns/Demo/a.SC2Map"),
            b"map",
        )
        .expect("map");
        std::fs::write(package.path().join("launcher/ui/index.html"), b"panel").expect("panel");

        let destination = tempfile::tempdir().expect("destination");
        let stats =
            extract_to(package.path(), "", "content", destination.path(), None).expect("extract");
        assert_eq!(stats.files, 2);
        assert!(
            destination
                .path()
                .join("Maps/CustomCampaigns/Demo/a.SC2Map")
                .is_file()
        );
        assert!(destination.path().join("launcher/ui/index.html").is_file());
        assert!(!destination.path().join("content").exists());
    }
}
