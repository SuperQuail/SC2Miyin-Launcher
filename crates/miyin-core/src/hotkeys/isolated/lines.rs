//! 只替换 [Commands] 中被战役接管的行。缺行、显式空值和普通值是三种状态。
use super::{Values, invalid, validate_id};
use crate::error::{Error, Result};
use crate::hotkeys::section_name;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Original {
    // 只保存覆盖前的原始行，不复制全局设置、账号或其他模组的键表。
    pub rows: Values,
    created: bool,
    bare: bool,
}

fn body(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

fn key(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.starts_with([';', '#', '[']) {
        return None;
    }
    Some(line.split_once('=')?.0.trim())
}

fn value(line: &str) -> Option<String> {
    Some(line.split_once('=')?.1.trim().to_string())
}

fn capture(text: &str, ids: &Values) -> Result<Values> {
    let mut rows: Values = ids.keys().map(|id| (id.clone(), None)).collect();
    let mut commands = false;
    for line in body(text).lines() {
        if line.trim_start().starts_with('[') {
            commands = section_name(line.trim()).as_deref() == Some("commands");
        } else if commands
            && let Some(id) = key(line)
            && let Some(row) = rows.get_mut(id)
            && row.replace(line.to_string()).is_some()
        {
            return Err(Error::Parse(format!(
                "热键档含有重复的命令 {id}，未切换按键。请核对该条目"
            )));
        }
    }
    Ok(rows)
}

fn values(rows: Values) -> Values {
    rows.into_iter()
        .map(|(id, line)| (id, line.as_deref().and_then(value)))
        .collect()
}

/// 替换时保留未改行、注释和各自的换行符。只移除之前为本次覆盖新增的段头。
fn patch(text: &str, rows: &Values, restore: Option<&Original>) -> String {
    let bom = &text[..text.len() - body(text).len()];
    let text = body(text);
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(text.len());
    let mut remaining = rows.clone();
    let mut commands = false;
    let mut header = None;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        if line.trim_start().starts_with('[') {
            commands = section_name(line.trim()).as_deref() == Some("commands");
            if commands && header.is_none() {
                header = Some((out.len(), out.len() + raw.len()));
            }
        } else if commands
            && let Some(id) = key(line)
            && let Some(replacement) = remaining.remove(id)
        {
            if let Some(new) = replacement {
                out.push_str(&new);
                out.push_str(&raw[line.len()..]);
            }
            continue;
        }
        out.push_str(raw);
    }
    let mut extra = String::new();
    for line in remaining.values().flatten() {
        extra.push_str(line);
        extra.push_str(eol);
    }
    if !extra.is_empty() {
        if let Some((_, mut pos)) = header {
            if pos == out.len() && !out.ends_with('\n') {
                out.push_str(eol);
                pos = out.len();
            }
            out.insert_str(pos, &extra);
        } else {
            out.insert_str(0, &format!("[Commands]{eol}{extra}"));
        }
    }
    if let (Some(original), Some((start, end))) = (restore, header) {
        let empty = out[end..]
            .lines()
            .take_while(|s| !s.trim_start().starts_with('['))
            .all(|s| key(s).is_none());
        if original.created && empty {
            out.replace_range(start..end, "");
        } else if original.bare && out.len() == end && out.ends_with(eol) {
            out.truncate(end - eol.len());
        }
    }
    out.insert_str(0, bom);
    out
}

pub(super) fn apply(base: &str, keys: &Values) -> Result<(String, Original)> {
    if keys.is_empty() {
        return Ok((base.to_owned(), Original::default()));
    }
    let source = body(base);
    let header = source
        .lines()
        .find(|line| section_name(line.trim()).as_deref() == Some("commands"));
    let original = Original {
        rows: capture(base, keys)?,
        created: header.is_none(),
        bare: header.is_some_and(|line| source.ends_with(line) && !source.ends_with('\n')),
    };
    let rows = keys
        .iter()
        .map(|(id, v)| (id.clone(), v.as_ref().map(|key| format!("{id}={key}"))))
        .collect();
    let result = patch(base, &rows, None);
    if &values(capture(&result, keys)?) != keys {
        return Err(invalid());
    }
    Ok((result, original))
}

/// 仅观察已经确认的战役命令；观察本身不往游戏档添加按键。
pub(super) fn observe(
    base: &str,
    original: &mut Original,
    ids: &std::collections::BTreeSet<String>,
) -> Result<()> {
    let watched = ids
        .iter()
        .filter(|id| !original.rows.contains_key(*id))
        .map(|id| (id.clone(), None))
        .collect();
    original.rows.extend(capture(base, &watched)?);
    Ok(())
}

/// 读取期间客户端也可能保存过。已接管的行跟随原战役，其余行以当前文件为准。
pub(super) fn peel(text: &str, original: &Original, keys: &Values) -> Result<(String, Values)> {
    if keys.keys().any(|id| !original.rows.contains_key(id)) {
        return Err(invalid());
    }
    for (id, line) in &original.rows {
        validate_id(id)?;
        if line
            .as_deref()
            .is_some_and(|s| key(s) != Some(id.as_str()) || s.contains(['\r', '\n', '\0']))
        {
            return Err(invalid());
        }
    }
    let mut actual = values(capture(text, &original.rows)?);
    // 只把相对启用时确实发生了变化的命令收回本版。未改行保留客户端最新格式。
    actual.retain(|id, v| {
        keys.contains_key(id) || *v != original.rows[id].as_deref().and_then(value)
    });
    let mut restore = original.rows.clone();
    restore.retain(|id, _| actual.contains_key(id));
    let clean = patch(text, &restore, Some(original));
    if capture(&clean, &restore)? != restore {
        return Err(invalid());
    }
    Ok((clean, actual))
}
