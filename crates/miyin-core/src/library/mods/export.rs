//! 把模组打包导出成 zip（单条 / 多版本）。
//!
//! 打包统一交给内置 7-Zip（见 crate::archive）：先把内容铺进暂存目录再一次压好。

use std::path::Path;

use crate::archive::Staging;
use crate::error::{Error, Result};
use crate::safety;

use super::StandaloneMod;
use super::index::{get, mods_root};

/// 把模组打包导出成一个 zip。
pub fn export(data: &Path, id: &str, target: &Path) -> Result<()> {
    let record = get(data, id).ok_or_else(|| Error::CampaignNotFound(id.to_string()))?;
    let root = mods_root(data);
    let dir = safety::ensure_within(&root, &root.join(&record.id))?;
    if !dir.is_dir() {
        return Err(Error::PackageRejected("模组文件已不存在".to_string()));
    }

    let staging = Staging::new()?;
    let wrote = staging.add_path(&dir, &record.id)?;
    staging.pack(target)?;

    if wrote == 0 {
        let _ = std::fs::remove_file(target);
        return Err(Error::PackageRejected("模组目录为空".to_string()));
    }
    Ok(())
}

/// 导出**选中的若干版本**到一个 zip。
///
/// 为什么要能挑：一个模组攒了十几个版本之后，全打包出去又大又没人要；
/// 而「把 1.0 和 1.3 一起发过去让人对比」是很实际的需求。
///
/// 包里的摆法：顶层是模组名，下面 mods.txt 索引 + 每个版本一个目录。
pub fn export_many(data: &Path, ids: &[String], target: &Path) -> Result<usize> {
    if ids.is_empty() {
        return Err(Error::PackageRejected("未选择任何版本".to_string()));
    }

    let root = mods_root(data);
    let records: Vec<StandaloneMod> = ids.iter().filter_map(|id| get(data, id)).collect();

    if records.is_empty() {
        return Err(Error::PackageRejected(
            "选中的模组均不在模组库中".to_string(),
        ));
    }

    // 用第一个的名字当顶层目录 —— 同 modid 的多个版本本来就是一家人
    let title = crate::campaign::sanitize::sanitize_dir_name(&records[0].name)
        .unwrap_or_else(|| "mod".to_string());

    let staging = Staging::new()?;

    // 索引
    let mut index = String::from("# 该模组包包含以下版本\n");
    if let Some(modid) = records[0].modid.as_deref() {
        index.push_str(&format!("modid={modid}\n"));
    }
    index.push_str(&format!("title={title}\n"));
    for record in &records {
        index.push_str(&format!(
            "version={}    # 原始目录 {}，{} MB\n",
            record
                .version
                .clone()
                .unwrap_or_else(|| "未标版本".to_string()),
            record.id,
            record.size_bytes / 1024 / 1024
        ));
    }
    staging.write_text(&format!("{title}/mods.txt"), &index)?;

    let mut written = 0usize;
    for record in &records {
        let dir = safety::ensure_within(&root, &root.join(&record.id))?;
        if !dir.is_dir() {
            continue;
        }

        let label = record.version.clone().unwrap_or_else(|| record.id.clone());
        let label = crate::campaign::sanitize::sanitize_dir_name(&label)
            .unwrap_or_else(|| record.id.clone());

        written += staging.add_path(&dir, &format!("{title}/{label}"))?;
    }

    staging.pack(target)?;

    if written == 0 {
        let _ = std::fs::remove_file(target);
        return Err(Error::PackageRejected("选中的版本目录均为空".to_string()));
    }

    Ok(written)
}
