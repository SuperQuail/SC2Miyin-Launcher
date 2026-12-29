//! 只在版本切换完成后加载专有按键。显式启动失败时不带着上一战役的键继续。
use super::{Installation, Library, Result, require_slot};
use crate::error::Error;
use crate::hotkeys::isolated;
use std::path::Path;

fn change(
    lib: &Library,
    game: &Installation,
    target: Option<&str>,
    leave: Option<&str>,
) -> Result<()> {
    isolated::switch(lib.root(), game.documents_root.as_deref(), target, leave)
}

/// 已确定要启动的版本。普通激活和复用已安装地图都经过这里。
pub fn prepare_variant_hotkeys(
    lib: &Library,
    game: &Installation,
    slot: &str,
    id: Option<&str>,
) -> Result<()> {
    require_slot(slot)?;
    let target = id.map(|id| format!("{slot}/{id}"));
    change(lib, game, target.as_deref(), None)
}

/// 战网入口根据明确指定的槽位确定版本。普通首页仅在能唯一定位时自动选择。
pub fn prepare_launch_hotkeys(
    lib: &Library,
    game: &Installation,
    slot: Option<&str>,
) -> Result<()> {
    if !lib.root().join("campaign-hotkeys").try_exists()? {
        return Ok(());
    }
    let index = lib.read_index()?;
    let slug = if let Some(slug) = slot {
        slug
    } else {
        let mut enabled = index.slots.iter().filter(|(_, s)| s.active.is_some());
        let Some((slug, _)) = enabled.next() else {
            return change(lib, game, None, None);
        };
        if enabled.next().is_some() {
            if let Some(docs) = game.documents_root.as_deref() {
                for p in crate::hotkeys::scan(docs)? {
                    if p.current != Some(false)
                        && isolated::has_settings(lib.root(), Path::new(&p.path))?
                    {
                        return Err(Error::Parse(
                            "多部战役已启用，请从目标战役页启动以加载对应按键".into(),
                        ));
                    }
                }
            }
            return Ok(());
        }
        slug.as_str()
    };
    let selected = index.slots.get(slug);
    let target = selected.and_then(|s| s.active.as_deref());
    if let (Some(s), Some(id)) = (selected, target)
        && !s.variants.iter().any(|v| v.id == id)
    {
        return Err(Error::CampaignNotFound(id.to_string()));
    }
    prepare_variant_hotkeys(lib, game, slug, target)
}

// 非启动操作的战役文件已经切换，不能把热键失败误报成安装失败。
pub(super) fn notify(warnings: &mut Vec<String>, result: Result<()>) {
    if let Err(error) = result {
        warnings.push(format!("战役按键未同步，请在启动前核对热键档。{error}"));
    }
}

pub(super) fn all_off(lib: &Library, game: &Installation, warnings: &mut Vec<String>) {
    notify(warnings, change(lib, game, None, None))
}

pub(super) fn removed(
    lib: &Library,
    game: &Installation,
    slot: &str,
    id: &str,
    warnings: &mut Vec<String>,
) {
    notify(
        warnings,
        change(lib, game, None, Some(&format!("{slot}/{id}"))),
    )
}
