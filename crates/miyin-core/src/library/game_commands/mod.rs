//! 从当前版本实际生效的地图与模组静态识别聊天指令。不会运行 Galaxy 脚本。
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::incremental_patch::{self, paths};
use super::{Library, binding_key, compose, require_slot};
use crate::error::{Error, Result};

mod galaxy;
mod hints;
mod sources;
#[cfg(test)]
mod tests;

const MAX_COMMANDS: usize = 512;
const MAX_CACHE: u64 = 2 << 20;

/// 作者在聊天事件中注册的指令，不包括参数占位符。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCommand {
    /// 可直接复制的指令文字。
    pub command: String,
    /// 同一处理分支接受的其他写法。
    pub aliases: Vec<String>,
    /// 可从提示或具体动作确认的用途，未知时为空。
    pub description: String,
    /// 仅供调试或需要开发者条件。
    pub developer: bool,
    /// 关卡名，模组公共指令为空。
    pub scope: String,
    /// 需要追加的参数提示，无已知参数时为空。
    pub usage: String,
}

/// 当前版本的静态识别结果。
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCommands {
    /// 合并别名后的指令。
    pub commands: Vec<GameCommand>,
    /// 遇到不支持的成员、无法读取的来源或扫描上限。
    pub partial: bool,
}

impl Library {
    /// 按需扫描说明页。缓存只保留结果与指纹，不保存脚本或本地化表。
    pub fn variant_game_commands(
        &self,
        slot: &str,
        id: &str,
        refresh: bool,
    ) -> Result<GameCommands> {
        scan(self, slot, id, refresh, self.root())
    }
}

fn scan(
    lib: &Library,
    slot: &str,
    id: &str,
    refresh: bool,
    cache_root: &Path,
) -> Result<GameCommands> {
    // 同时打开同一版本的面板时复用第一份结果，限制并发扫描的峰值内存。
    static SCAN: Mutex<()> = Mutex::new(());
    let _guard = SCAN.lock().unwrap_or_else(|e| e.into_inner());
    let root = incremental_patch::variant_root(lib, slot, id)?;
    let mut index = lib.panel_index()?;
    // 合成使用记录内的目录名。拒绝手改索引把绑定重定向到另一份补丁。
    index
        .patches
        .retain(|key, patch| key == &patch.id && paths::component(key).is_ok());
    let variant = index
        .slots
        .get(slot)
        .and_then(|s| s.variants.iter().find(|v| v.id == id))
        .ok_or_else(|| Error::CampaignNotFound(id.into()))?;
    let bindings = index
        .bindings
        .get(&binding_key(slot, id))
        .into_iter()
        .flatten()
        .filter(|binding| binding.enabled)
        .map(|binding| (binding, index.patches.get(&binding.patch_id)))
        .collect::<Vec<_>>();
    let sub = variant
        .target_sub
        .as_deref()
        .or_else(|| require_slot(slot).ok()?.sub_directory());
    let composition = compose::compose_with_index(lib, &index, slot, variant, sub);
    let mut partial = bindings.iter().any(|(_, p)| p.is_none()) || variant.payloads.is_empty();
    let inventory = sources::inventory(lib, slot, id, &root, composition.files, &mut partial);
    let fingerprint = Sha256::digest(serde_json::to_vec(&(
        variant, bindings, &inventory, partial,
    ))?);
    let fingerprint = format!("{fingerprint:x}");
    let key = Sha256::digest(root.as_os_str().as_encoded_bytes());
    let cache = cache_root
        .join("cache/game-commands-v1")
        .join(format!("{key:x}.json"));
    if !refresh
        && safe_cache(cache_root, false)
        && let Some(result) = read_cache(&cache, &fingerprint)
    {
        return Ok(result);
    }
    let result = sources::scan(inventory, partial);
    if safe_cache(cache_root, true) {
        // 只读安装、磁盘满或缓存损坏都不能妨碍本次阅读。
        let _ = write_cache(&cache, &fingerprint, &result);
    }
    Ok(result)
}

fn safe_cache(root: &Path, create: bool) -> bool {
    if !matches!(paths::metadata(root), Ok(Some(meta)) if meta.is_dir()) {
        return false;
    }
    let mut dir = root.to_owned();
    for part in ["cache", "game-commands-v1"] {
        dir.push(part);
        if create && matches!(paths::metadata(&dir), Ok(None)) {
            let _ = fs::create_dir(&dir);
        }
        if !matches!(paths::metadata(&dir), Ok(Some(meta)) if meta.is_dir()) {
            return false;
        }
    }
    true
}

fn read_cache(path: &Path, fingerprint: &str) -> Option<GameCommands> {
    let meta = paths::metadata(path).ok()??;
    if !meta.is_file() || meta.len() > MAX_CACHE {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_CACHE)
        .read_to_end(&mut bytes)
        .ok()?;
    let (stamp, data): (String, GameCommands) = serde_json::from_slice(&bytes).ok()?;
    (stamp == fingerprint && data.commands.len() <= MAX_COMMANDS).then_some(data)
}

fn write_cache(path: &Path, fingerprint: &str, result: &GameCommands) -> Result<()> {
    if paths::metadata(path)?.is_some_and(|m| !m.is_file()) {
        return Ok(());
    }
    let bytes = serde_json::to_vec(&(fingerprint, result))?;
    if bytes.len() as u64 <= MAX_CACHE
        && let Some(dir) = path.parent()
    {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&bytes)?;
        file.persist(path).map_err(|e| Error::Io(e.error))?;
    }
    Ok(())
}
