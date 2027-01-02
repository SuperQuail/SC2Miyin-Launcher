//! Galaxy 只读子集：把聊天注册关联到回调，再识别直接比较聊天内容的分支。
//! 只接受字面量，不求值、不展开 include，也不把注释或字符串中的代码算作事件。
use std::collections::{BTreeMap, HashMap, HashSet};

use super::{GameCommand, MAX_COMMANDS, hints};

const MAX_TOKENS: usize = 1_500_000;
const MAX_BODY: usize = 48_000;

pub(crate) fn tokens(code: &str) -> Option<Vec<&str>> {
    let bytes = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += code[i..].find(['\n', '\r']).unwrap_or(bytes.len() - i);
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 4 + code[i + 2..].find("*/")?;
                continue;
            }
            b'"' | b'\'' => {
                i += 1;
                while *bytes.get(i)? != bytes[start] {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            b if b.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b if b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii() => {
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric()
                        || bytes[i] == b'_'
                        || !bytes[i].is_ascii())
                {
                    i += 1;
                }
            }
            b'=' | b'!' | b'+' | b'-' if bytes.get(i + 1) == Some(&b'=') => i += 2,
            _ => i += 1,
        }
        if out.len() >= MAX_TOKENS {
            return None;
        }
        out.push(&code[start..i]);
    }
    Some(out)
}

pub(crate) fn literal(token: &str) -> Option<&str> {
    let text = token.strip_prefix('"')?.strip_suffix('"')?;
    (!text.contains('\\') && !text.chars().any(char::is_control)).then_some(text)
}

// 传入左括号开始的切片，返回配对的右括号下标。
pub(crate) fn end(tokens: &[&str], close: &str) -> Option<usize> {
    let open = *tokens.first()?;
    let mut level = 0;
    for (i, &token) in tokens.iter().enumerate() {
        if token == open {
            level += 1;
        }
        if token == close {
            level -= 1;
            if level == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn function<'a>(tokens: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let start = end(&tokens[..tokens.len().min(64)], ")")? + 1;
    if tokens.get(start) != Some(&"{") {
        return None;
    }
    let block = &tokens[start..tokens.len().min(start + MAX_BODY)];
    Some(&block[1..end(block, "}")?])
}

fn matches_chat<'a>(condition: &[&'a str], variables: &HashSet<&str>) -> Option<&'a str> {
    let mut expr = condition;
    while let ["(", inner @ .., ")"] = expr {
        expr = inner;
    }
    let chat = |part: &[&str]| match part {
        [name] => variables.contains(name),
        ["EventChatMessage", "(", _, ")"]
        | [
            "StringCase",
            "(",
            "EventChatMessage",
            "(",
            _,
            ")",
            ",",
            _,
            ")",
        ] => true,
        _ => false,
    };
    match expr {
        [left @ .., "==", right] if chat(left) => literal(right),
        [left, "==", right @ ..] if chat(right) => literal(left),
        ["StringEqual", "(", left @ .., ",", right, ",", _, ")"] if chat(left) => literal(right),
        _ => None,
    }
}

struct Branch<'a> {
    at: usize,
    name: &'a str,
    action: &'a [&'a str],
}

fn branches<'a>(body: &'a [&'a str], partial: &mut bool) -> Vec<Branch<'a>> {
    let mut result = Vec::new();
    let mut variables = HashSet::new();
    for (i, &token) in body.iter().enumerate() {
        if token == "=" && i > 0 {
            let assigned = &body[i + 1..];
            variables.remove(body[i - 1]);
            if matches!(
                assigned,
                ["EventChatMessage", "(", _, ")", ";", ..]
                    | [
                        "StringCase",
                        "(",
                        "EventChatMessage",
                        "(",
                        _,
                        ")",
                        ",",
                        _,
                        ")",
                        ";",
                        ..
                    ]
            ) {
                variables.insert(body[i - 1]);
            }
        }
        if token != "if" || body.get(i + 1) != Some(&"(") {
            continue;
        }
        let part = &body[i + 1..];
        let Some(last) = end(&part[..part.len().min(64)], ")") else {
            continue;
        };
        let Some(command) = matches_chat(&part[1..last], &variables) else {
            continue;
        };
        let action = &part[last + 1..];
        let block = if action.first() == Some(&"{") {
            end(action, "}").map(|j| &action[1..j])
        } else {
            action.iter().position(|&t| t == ";").map(|j| &action[..j])
        };
        if let Some(block) = block {
            if result.len() >= MAX_COMMANDS {
                *partial = true;
                break;
            }
            result.push(Branch {
                at: i,
                name: command,
                action: block,
            });
        }
    }
    result
}

fn valid(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text.chars().any(char::is_alphanumeric)
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "-_ !/+.?".contains(c))
        && !text.contains("..")
        && !text.contains("//")
        && !matches!(
            text.to_ascii_lowercase().as_str(),
            "gg" | "gl" | "hf" | "glhf" | "hello" | "hi" | "ggwp" | "bye" | "你好" | "再见"
        )
}

fn gated(body: &[&str]) -> bool {
    body.contains(&"GameCheatsEnabled")
        || body.iter().enumerate().any(|(i, &t)| {
            if t != "if" || body.get(i + 1) != Some(&"(") {
                return false;
            }
            let expr = &body[i + 1..body.len().min(i + 33)];
            end(expr, ")").is_some_and(|j| {
                expr[1..j].iter().any(|name| {
                    let key = name.to_ascii_lowercase();
                    [
                        "_debug",
                        "debugmode",
                        "isfordebug",
                        "developer",
                        "devmode",
                        "cheatsenabled",
                    ]
                    .iter()
                    .any(|flag| key.ends_with(flag))
                })
            })
        })
}

struct Event<'a> {
    text: &'a str,
    exact: bool,
}

pub(super) fn parse(
    code: &str,
    scope: &str,
    tables: &[String],
    help: &mut hints::Help,
    commands: &mut Vec<GameCommand>,
    partial: &mut bool,
) {
    let Some(tokens) = tokens(code) else {
        *partial = true;
        return;
    };
    let mut events = BTreeMap::<&str, Vec<Event>>::new();
    let mut handlers = HashMap::new();
    let mut disabled = HashSet::new();
    let mut count = 0;
    for (i, &token) in tokens.iter().enumerate() {
        let tail = &tokens[i + 1..];
        match token {
            "TriggerAddEventChatMessage" => {
                let ["(", trigger, ",", _, ",", text, ",", exact, ")", ..] = tail else {
                    *partial = true;
                    continue;
                };
                let Some(text) = literal(text) else {
                    *partial = true;
                    continue;
                };
                if !matches!(*exact, "true" | "false") || text.len() > 128 || trigger.len() > 256 {
                    *partial = true;
                    continue;
                }
                count += 1;
                if count > MAX_COMMANDS {
                    *partial = true;
                    break;
                }
                events.entry(*trigger).or_default().push(Event {
                    text,
                    exact: *exact == "true",
                });
            }
            "TriggerCreate" if i >= 2 && tokens[i - 1] == "=" => {
                if let ["(", name, ")", ..] = tail
                    && name.len() <= 256
                    && let Some(name) = literal(name)
                {
                    handlers.insert(tokens[i - 2], name);
                }
            }
            "TriggerEnable" => {
                if let ["(", name, ",", "false", ")", ..] = tail {
                    disabled.insert(*name);
                }
            }
            _ => {}
        }
    }
    // 原版休伯利安号场景自带一整组镜头、房间与动画调试器。
    // 仅在同时存在这些原版入口时过滤该组，其他地图的 Debug* 触发器照常判断。
    if [
        "gt_EnableDebug",
        "gt_DisableDebug",
        "gt_DebugROOM",
        "gt_Debug_Briefing",
    ]
    .iter()
    .all(|key| events.contains_key(key))
    {
        events.retain(|name, _| {
            !name.starts_with("gt_Debug")
                && !matches!(
                    *name,
                    "gt_EnableDebug" | "gt_DisableDebug" | "gt_TerranUptheNight"
                )
        });
    }
    if events.is_empty() {
        return;
    }

    let callbacks: HashSet<_> = events
        .keys()
        .map(|trigger| {
            handlers
                .get(trigger)
                .map_or_else(|| format!("{trigger}_Func"), |s| s.to_string())
        })
        .collect();
    let mut bodies = HashMap::new();
    for (i, head) in tokens.windows(3).enumerate() {
        if matches!(head, ["bool" | "void", _, "("])
            && callbacks.contains(head[1])
            && let Some(body) = function(&tokens[i + 2..])
        {
            bodies.insert(head[1], body);
        }
    }
    let texts = hints::Texts::new(tables, partial);
    let mut budget = MAX_TOKENS;
    for (trigger, group) in events {
        let default = format!("{trigger}_Func");
        let callback = handlers.get(trigger).copied().unwrap_or(&default);
        let Some(&body) = bodies.get(callback).filter(|body| !body.is_empty()) else {
            *partial = true;
            continue;
        };
        let Some(left) = budget.checked_sub(body.len()) else {
            *partial = true;
            break;
        };
        budget = left;
        let branches = branches(body, partial);
        let shared = branches.first().map_or(body, |branch| &body[..branch.at]);
        let common_gate = disabled.contains(trigger) || gated(shared);
        let mut rows: Vec<(&str, bool, &[&str])> = Vec::new();
        for event in &group {
            let before = rows.len();
            for branch in &branches {
                let matches = if event.exact {
                    branch.name.eq_ignore_ascii_case(event.text)
                } else {
                    branch.name.starts_with(event.text)
                };
                if matches {
                    if rows.len() >= MAX_COMMANDS {
                        *partial = true;
                        break;
                    }
                    rows.push((
                        if event.exact { event.text } else { branch.name },
                        true,
                        branch.action,
                    ));
                }
            }
            if rows.len() == before {
                if !event.exact && (!branches.is_empty() || !valid(event.text.trim())) {
                    *partial = true;
                } else if valid(event.text.trim()) {
                    rows.push((event.text.trim(), event.exact, body));
                }
            }
        }
        let merge = !body.contains(&"EventChatMessage");
        let mut rows = rows
            .into_iter()
            .filter(|(text, _, _)| valid(text))
            .peekable();
        while let Some((name, exact, action)) = rows.next() {
            if commands.len() >= MAX_COMMANDS {
                *partial = true;
                return;
            }
            let Some(left) = budget.checked_sub(action.len()) else {
                *partial = true;
                return;
            };
            budget = left;
            let mut aliases = Vec::new();
            // 只有同一回调不读取消息内容且匹配方式相同，才能确认是别名。
            if merge {
                while let Some(&(alias, alias_exact, _)) = rows.peek() {
                    if alias_exact != exact {
                        break;
                    }
                    if alias != name && !aliases.iter().any(|a| a == alias) {
                        if aliases.len() < 16 {
                            aliases.push(alias.to_string());
                        } else {
                            *partial = true;
                        }
                    }
                    rows.next();
                }
            }
            let developer = common_gate
                || (!branches.is_empty() && gated(action))
                || aliases.iter().any(|alias| hints::diagnostic(alias));
            if let Some(mut entry) =
                hints::describe(name, callback, action, exact, developer, &texts, help)
            {
                entry.scope = scope.to_owned();
                entry.aliases = aliases;
                commands.push(entry);
            }
        }
    }
}
