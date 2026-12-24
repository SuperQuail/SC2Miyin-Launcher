//! 版本管理页的随包说明。导入只收集路径，阅读时再校验、限量解码。
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use super::{Library, LibraryIndex, incremental_patch};
use crate::campaign::{metadata::decode_text, sanitize::sanitize_dir_name};
use crate::error::{Error, Result};
use crate::safety;

const MAX_FILES: usize = 12;
const FILE_BYTES: usize = 1024 * 1024;
const TOTAL_BYTES: usize = 4 * 1024 * 1024;

/// 一份只作为纯文本展示的说明。
#[derive(Debug, serde::Serialize)]
pub struct AuthorNote {
    /// 相对版本目录的文件名，或「版本简介」。
    pub source: String,
    /// 文件原文或索引中的简介。
    pub text: String,
}

fn docs_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "doc" | "docs" | "documentation" | "readme" | "说明" | "说明文档" | "文档" | "攻略"
    )
}

fn mentions_notes(lower: &str) -> bool {
    const HINTS: &str = "readme manual guide changelog cheat command instruction notes \
        说明 必读 须知 指南 攻略 教程 安装 玩法 介绍 更新 改动 修改内容 注释 指令 命令 作弊 秘籍 秘技 控制台";
    HINTS
        .split_ascii_whitespace()
        .any(|key| lower.contains(key))
        || lower.contains("read me")
        || lower.contains("change log")
}

// 名字明确的文档排在前面。以战役名命名的 TXT 要在正文里找到说明线索。
fn candidate(path: &str) -> bool {
    let name = match path.split_once('/') {
        Some((dir, name)) if docs_dir(dir) => name,
        Some(_) => return false,
        None => path,
    };
    let lower = name.to_ascii_lowercase();
    if lower == "readme" || lower == "说明" {
        return true;
    }
    let Some(stem) = lower
        .strip_suffix(".txt")
        .or_else(|| lower.strip_suffix(".md"))
    else {
        return false;
    };
    const EXCLUDED: &str = "metadata password secret token credential cookie private apikey api_key \
        密码 密钥 私钥 账号 帐号 网盘 提取码 脚本 script gamestrings objectstrings hotkeys variables \
        banklist config settings license debug crash .bat .cmd .ps1 .js .py .sc2 .galaxy";
    !name.starts_with('.')
        && !EXCLUDED
            .split_ascii_whitespace()
            .any(|key| stem.contains(key))
        && sanitize_dir_name(name).as_deref() == Some(name)
}

/// 只看根目录和一层说明目录，避开展开的地图、模组和面板用户数据。
pub(super) fn collect(root: &Path) -> Option<Vec<String>> {
    let mut files = Vec::new();
    let mut dirs = vec![String::new()];
    let mut remaining = 4096;
    while let Some(prefix) = dirs.pop() {
        for item in fs::read_dir(root.join(&prefix)).ok()? {
            if remaining == 0 {
                break;
            }
            remaining -= 1;
            let item = item.ok()?;
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if prefix.is_empty() && docs_dir(&name) && item.file_type().ok()?.is_dir() {
                let meta = fs::symlink_metadata(item.path()).ok()?;
                if !safety::is_link(&meta) {
                    dirs.push(format!("{name}/"));
                }
            } else {
                let path = format!("{prefix}{name}");
                if candidate(&path) && item.file_type().ok()?.is_file() {
                    files.push(path);
                }
            }
        }
    }
    files.sort();
    files.sort_by_cached_key(|name| !mentions_notes(&name.to_ascii_lowercase()));
    files.truncate(MAX_FILES);
    Some(files)
}

fn readable(text: &str) -> bool {
    if text.trim().is_empty()
        || text
            .chars()
            .any(|c| c == '\u{fffd}' || (c.is_control() && !matches!(c, '\n' | '\r' | '\t')))
    {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    let compact = lower.replace([' ', '\t', '"', '\''], "").replace('：', ":");
    const SECRETS: &str = "password passwd pwd api_key apikey api-key token secret authorization \
        密码 口令 密钥 秘钥 私钥 提取码";
    if lower.contains("private key-----")
        || lower.contains("bearer ")
        || SECRETS
            .split_ascii_whitespace()
            .any(|key| compact.contains(&format!("{key}=")) || compact.contains(&format!("{key}:")))
    {
        return false;
    }
    !lower.lines().any(|line| {
        let line = line.trim_start();
        [
            "#!",
            "@echo ",
            "powershell ",
            "cmd.exe ",
            "function ",
            "import ",
            "print(",
            "console.log(",
            "let ",
            "require(",
            "def ",
            "const ",
            "var ",
            "using system",
            "#include ",
            "void ",
            "<?xml",
            "<script",
        ]
        .iter()
        .any(|part| line.starts_with(part))
    })
}

// 即使路径来自本地索引，也要复核每一层和规范化后的实际落点。
fn load(root: &Path, path: &str, remaining: &mut usize) -> Option<String> {
    let mut file = root.to_path_buf();
    for part in path.split('/') {
        file.push(part);
        let meta = fs::symlink_metadata(&file).ok()?;
        if safety::is_link(&meta) {
            return None;
        }
    }
    let file = safety::ensure_within(root, &file).ok()?;
    let limit = FILE_BYTES.min(*remaining);
    let meta = fs::metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(file)
        .ok()?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    *remaining = remaining.saturating_sub(bytes.len());
    if bytes.len() > limit {
        return None;
    }
    let text = decode_text(&bytes);
    readable(&text).then_some(text)
}

impl Library {
    /// 只读页不调用可能写回迁移结果、补查其他版本的 index()。
    pub(super) fn panel_index(&self) -> Result<LibraryIndex> {
        let index_path = self.index_path();
        if safety::is_link(&fs::symlink_metadata(&index_path)?) {
            return Err(Error::PackageRejected(
                "战役库索引为链接，请检查库目录".into(),
            ));
        }
        let mut index: LibraryIndex = serde_json::from_slice(&fs::read(index_path)?)?;
        super::model::migrate_index(&mut index);
        Ok(index)
    }

    /// 只读取已登记版本，不迁移索引、不访问导入来源或游戏目录。
    pub fn variant_author_notes(&self, slot: &str, id: &str) -> Result<Vec<AuthorNote>> {
        let root = incremental_patch::variant_root(self, slot, id)?;
        let index = self.panel_index()?;
        let variant = index
            .slots
            .get(slot)
            .and_then(|s| s.variants.iter().find(|v| v.id == id))
            .ok_or_else(|| Error::CampaignNotFound(id.to_owned()))?;
        let fallback;
        let files = match &variant.note_files {
            Some(files) => files,
            None => {
                fallback = collect(&root).ok_or_else(|| {
                    Error::PackageRejected("无法读取作者说明，请检查版本目录的读取权限".into())
                })?;
                &fallback
            }
        };
        let mut notes = Vec::new();
        let mut remaining = TOTAL_BYTES;
        let declared = variant.doc.as_deref().filter(|p| candidate(p));
        for path in declared
            .into_iter()
            .chain(
                files
                    .iter()
                    .map(String::as_str)
                    .filter(|p| Some(*p) != declared && candidate(p)),
            )
            .take(MAX_FILES)
        {
            if let Some(text) = load(&root, path, &mut remaining)
                && (Some(path) == declared
                    || mentions_notes(&path.to_ascii_lowercase())
                    || mentions_notes(&text.to_ascii_lowercase())
                    || text.contains("战役"))
            {
                notes.push(AuthorNote {
                    source: path.into(),
                    text,
                });
            }
        }
        if let Some(text) = &variant.description
            && text.len() <= remaining.min(FILE_BYTES)
            && readable(text)
            && !notes.iter().any(|note| note.text.trim() == text.trim())
        {
            notes.push(AuthorNote {
                source: "版本简介".into(),
                text: text.clone(),
            });
        }
        Ok(notes)
    }
}
