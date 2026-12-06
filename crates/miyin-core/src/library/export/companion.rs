//! 控制面板资产：保留版本目录里的非载荷文件，并改写清单的内容根。

use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::archive::Staging;
use crate::error::{Error, Result};
use crate::library::Variant;

use super::scnexus::safe_target;

#[derive(Debug, Clone)]
pub(super) struct CompanionPlan {
    pub(super) files: Vec<Asset>,
    pub(super) manifest: Manifest,
}

#[derive(Debug, Clone)]
pub(super) struct Asset {
    pub(super) source: PathBuf,
    pub(super) name: String,
}

#[derive(Debug, Clone)]
pub(super) struct Manifest {
    pub(super) name: String,
    pub(super) text: String,
}

/// 收集面板资产；载荷、元数据、封面/文档源与运行日志不重复带进去。
pub(super) fn plan(
    root: &Path,
    variant: &Variant,
    used: &mut Vec<String>,
) -> Result<Option<CompanionPlan>> {
    let Some(extension) = &variant.companion else {
        return Ok(None);
    };
    let manifest_name = safe_target(&extension.manifest_path()).ok_or_else(|| {
        Error::PackageRejected(format!(
            "控制面板清单路径不合法：{}",
            extension.manifest_path()
        ))
    })?;
    let manifest_path = crate::safety::ensure_within(
        root,
        &root.join(manifest_name.replace('/', std::path::MAIN_SEPARATOR_STR)),
    )?;
    let source = std::fs::read_to_string(&manifest_path).map_err(|error| {
        Error::Companion(format!(
            "读取控制面板清单失败（{}）：{error}",
            manifest_path.display()
        ))
    })?;
    let mut document: serde_json::Value = serde_json::from_str(&source).map_err(|error| {
        Error::Companion(format!(
            "控制面板清单格式错误（{}）：{error}",
            manifest_path.display()
        ))
    })?;
    crate::companion::parse_manifest(&source)
        .map_err(|error| Error::Companion(format!("{}（{}）", error, manifest_path.display())))?;
    document["content"]["root"] = serde_json::json!(".");
    let text = serde_json::to_string_pretty(&document).map_err(|error| {
        Error::Companion(format!(
            "改写控制面板清单失败（{}）：{error}",
            manifest_path.display()
        ))
    })?;

    reserve(used, &manifest_name)?;
    let payloads: Vec<String> = variant
        .payloads
        .iter()
        .filter_map(|payload| relative_name(&payload.source))
        .collect();
    let extras: Vec<String> = [variant.cover.as_deref(), variant.doc.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(relative_name)
        .collect();
    let mut files = Vec::new();
    for entry in WalkDir::new(root).sort_by_file_name() {
        let entry = entry.map_err(|error| {
            Error::Companion(format!(
                "读取控制面板资产失败（{}）：{error}",
                root.display()
            ))
        })?;
        if entry.file_type().is_dir() {
            continue;
        }
        if !entry.file_type().is_file() {
            return Err(Error::Companion(format!(
                "控制面板资产不是普通文件：{}",
                entry.path().display()
            )));
        }
        let relative = entry.path().strip_prefix(root).map_err(|error| {
            Error::Companion(format!(
                "控制面板资产路径错误（{}）：{error}",
                entry.path().display()
            ))
        })?;
        let name = relative.to_string_lossy().replace('\\', "/");
        if name.eq_ignore_ascii_case(&manifest_name)
            || relative.components().count() == 1
                && (name.eq_ignore_ascii_case("metadata.json")
                    || name.eq_ignore_ascii_case("metadata.txt"))
            || entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(".miyin-companion.log")
            // 面板的用户数据不属于包，导出去就是把人家的东西打进别人的包
            || name
                .split('/')
                .next()
                .is_some_and(|first| first.eq_ignore_ascii_case(crate::library::PANEL_DATA_DIR))
        {
            continue;
        }
        if payloads
            .iter()
            .chain(&extras)
            .any(|source| same_or_under(&name, source))
        {
            continue;
        }
        let name = safe_target(&name).ok_or_else(|| {
            Error::PackageRejected(format!(
                "控制面板资产路径不合法：{}",
                entry.path().display()
            ))
        })?;
        reserve(used, &name)?;
        files.push(Asset {
            source: entry.path().to_path_buf(),
            name,
        });
    }

    Ok(Some(CompanionPlan {
        files,
        manifest: Manifest {
            name: manifest_name,
            text,
        },
    }))
}

/// 把面板资产与改写后的清单写进包根。
pub(super) fn write(staging: &Staging, plan: &CompanionPlan, files: &mut usize) -> Result<()> {
    for asset in &plan.files {
        *files += staging.add_path(&asset.source, &asset.name)?;
    }
    staging.write_text(&plan.manifest.name, &plan.manifest.text)?;
    *files += 1;
    Ok(())
}

fn relative_name(value: &str) -> Option<String> {
    let mut parts = Vec::new();
    for component in Path::new(value).components() {
        match component {
            std::path::Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn same_or_under(name: &str, source: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let source = source.to_ascii_lowercase();
    name == source || name.strip_prefix(&(source + "/")).is_some()
}

/// 同名、文件/目录前缀相同都算冲突；不能靠覆盖或静默去重丢掉资产。
fn reserve(used: &mut Vec<String>, name: &str) -> Result<()> {
    let candidate = name.to_ascii_lowercase();
    if let Some(existing) = used.iter().find(|existing| {
        let existing = existing.to_ascii_lowercase();
        existing == candidate
            || existing.starts_with(&(candidate.clone() + "/"))
            || candidate.starts_with(&(existing + "/"))
    }) {
        return Err(Error::PackageRejected(format!(
            "控制面板资产与导出内容冲突：「{name}」与「{existing}」不能同时写入包根"
        )));
    }
    used.push(name.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::CompanionExtension;
    use crate::library::Variant;

    fn variant() -> Variant {
        Variant {
            companion: Some(CompanionExtension {
                version: 1,
                manifest: Some("package.json".into()),
                error: None,
                exe: None,
                title: None,
                launch: None,
                panel: None,
            }),
            payloads: vec![crate::campaign::package::Payload {
                source: "content/Maps/Campaign/a.SC2Map".into(),
                target: crate::campaign::package::PayloadTarget::GamePath {
                    path: "Maps/Campaign/a.SC2Map".into(),
                },
                expanded: false,
                is_mod: false,
            }],
            ..Variant::default()
        }
    }

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    }

    fn manifest() -> String {
        r#"{
          "content": {"root": "content"},
          "launcher": {"dir": "launcher", "ui": "launcher/ui"},
          "panel": {
            "command": ["runtime/python/python.exe", "launcher/server.js", "--port", "{port}"],
            "cwd": "launcher",
            "url": "http://127.0.0.1:{port}/",
            "health": {"path": "/api/health", "expect": {"ok": true}},
            "ready_timeout_ms": 30000
          },
          "runtime": {"kind": "portable-python", "root": "runtime", "required": true},
          "requirements": {"os": ["windows"], "arch": ["x64"], "network": false}
        }"#
        .into()
    }

    #[test]
    fn companion_plan_preserves_assets_and_rewrites_root() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "package.json", &manifest());
        write(root.path(), "content/Maps/Campaign/a.SC2Map", "map");
        write(root.path(), "launcher/ui/index.html", "panel");
        write(root.path(), "launcher/metadata.json", "nested metadata");
        write(root.path(), "Payload/icon.png", "icon");
        write(root.path(), "runtime/python/python.exe", "runtime");
        write(root.path(), "docs/readme.md", "docs");
        write(root.path(), "metadata.json", "{}");
        write(root.path(), "metadata.txt", "title=demo");
        write(root.path(), "cover.png", "cover");
        write(root.path(), "manual.pdf", "manual");
        write(root.path(), ".miyin-companion.log", "log");

        let mut variant = variant();
        variant.cover = Some("cover.png".into());
        variant.doc = Some("manual.pdf".into());
        let mut used = vec![
            "metadata.json".into(),
            "metadata.txt".into(),
            "Miyin".into(),
        ];
        used.extend(
            variant
                .payloads
                .iter()
                .map(|payload| payload.source.rsplit('/').next().expect("name").to_string()),
        );
        let plan = plan(root.path(), &variant, &mut used)
            .expect("plan")
            .expect("companion");
        let names: Vec<&str> = plan.files.iter().map(|asset| asset.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Payload/icon.png",
                "docs/readme.md",
                "launcher/metadata.json",
                "launcher/ui/index.html",
                "runtime/python/python.exe",
            ]
        );
        let manifest: serde_json::Value =
            serde_json::from_str(&plan.manifest.text).expect("manifest json");
        assert_eq!(manifest["content"]["root"], ".");
        assert_eq!(manifest["panel"]["health"]["expect"]["ok"], true);
        assert_eq!(manifest["requirements"]["arch"][0], "x64");
    }

    #[test]
    fn companion_conflicts_are_rejected_instead_of_overwritten() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "package.json", &manifest());
        write(root.path(), "launcher/ui/index.html", "panel");
        let mut used = vec!["launcher/ui/index.html".into()];
        let error = plan(root.path(), &variant(), &mut used).expect_err("conflict");
        assert!(error.to_string().contains("冲突"), "{error}");
    }
}
