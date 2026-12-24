//! 只用与触发器相关的游戏提示和明确的动作补充用途。提示本身不会生成指令。
use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::GameCommand;
use super::galaxy::literal;

// 同一提示的中文清单可能少几行，保留次选语言用于补齐已注册的指令。
pub(super) struct Texts<'a>(HashMap<&'a str, (&'a str, Option<&'a str>)>);

impl<'a> Texts<'a> {
    pub(super) fn new(tables: &'a [String], partial: &mut bool) -> Self {
        let mut values = HashMap::new();
        for (i, line) in tables.iter().flat_map(|table| table.lines()).enumerate() {
            if i >= 65536 {
                *partial = true;
                break;
            }
            if let Some((key, value)) = line.split_once('=')
                && !value.trim().is_empty()
                && value.len() <= 8192
            {
                let (first, next) = values.entry(key.trim()).or_insert((value.trim(), None));
                if *first != value.trim() && next.is_none() {
                    *next = Some(value.trim());
                }
            }
        }
        Self(values)
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(|entry| entry.0)
    }
}

// SC2 的颜色标签、换行和双语文本。只保留可读的文字。
fn plain(raw: &str) -> String {
    let mut out = String::new();
    let mut text = raw.split("///").next().unwrap_or_default();
    while let Some((left, rest)) = text.split_once('<') {
        out.push_str(left);
        let Some((tag, right)) = rest.split_once('>') else {
            return out;
        };
        if matches!(tag, "n" | "n/" | "br" | "br/") {
            out.push('\n');
        }
        text = right;
    }
    out.push_str(text);
    out
}

fn safe(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 180
        && !text.chars().any(char::is_control)
        && !text.contains(['<', '>', '{', '}', ';', '\\', '=', '@'])
        && !text.contains("://")
        && ![
            "token",
            "password",
            "secret",
            "api_key",
            "密码",
            "密钥",
            "提取码",
        ]
        .iter()
        .any(|s| text.to_ascii_lowercase().contains(s))
}

pub(super) fn map_name(tables: &[String], root: &Path) -> String {
    for line in tables.iter().flat_map(|s| s.lines()).take(65536) {
        if let Some(title) = line.strip_prefix("DocInfo/Name=")
            && title.len() <= 512
        {
            let title = plain(title);
            if safe(title.trim()) {
                return title.trim().to_owned();
            }
        }
    }
    root.file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| safe(name))
        .unwrap_or("未命名关卡")
        .to_string()
}

#[derive(Default)]
pub(super) struct Help(HashMap<String, (String, String)>);

fn chinese(value: &str) -> bool {
    value
        .chars()
        .any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
}

fn label(text: &str) -> String {
    if !safe(text) {
        return String::new();
    }
    if chinese(text) {
        return text.to_owned();
    }
    match text.to_ascii_lowercase().as_str() {
        "talent name" => "天赋名称",
        "class name" => "职业名称",
        "class name / none" => "职业名称或 none",
        "class number" => "职业编号",
        "amount" | "number" | "value" => "数值",
        "unit name" => "单位名称",
        "unit id" => "单位 ID",
        "player" => "玩家",
        "exit talent screen" => "退出天赋界面",
        "give curse/talent" => "赋予诅咒或天赋",
        "remove talent/curse" => "移除天赋或诅咒",
        "give specific talent" => "赋予指定天赋",
        "switch class" => "切换职业",
        "pick not unlocked class" => "选择未解锁的职业",
        "force select class (starting screen only)" => "在初始界面选择职业",
        "ignore all unit mission requirements" => "忽略单位的任务要求",
        "show help" => "显示帮助",
        "show commands" | "show cheats" => "显示指令列表",
        "reveal map" => "显示全图",
        _ => "",
    }
    .to_owned()
}

impl Help {
    // 说明常用「用途：指令 [参数]、另一条指令」或「-指令：用途」。
    fn record(&mut self, message: &str) -> bool {
        let text = plain(message);
        let mut found = false;
        for part in text.split(['。', '；', ';', '\n', '.']) {
            let Some((prefix, list)) = part.rsplit_once([':', '：']) else {
                continue;
            };
            let title = prefix.rsplit([':', '：']).next().unwrap_or_default().trim();
            let (title, list) = if title.starts_with(['-', '!', '/']) {
                (list.trim(), title)
            } else {
                (title, list)
            };
            if !safe(title) {
                continue;
            }
            for item in list.split([',', '，', '、']) {
                let (name, param) = item.trim().split_once(['[', '【']).unwrap_or((item, ""));
                let usage = label(param.trim_end_matches([']', '】']).trim());
                let key = name.trim().to_ascii_lowercase();
                if key.is_empty()
                    || key.len() > 96
                    || !key
                        .chars()
                        .all(|c| c.is_alphanumeric() || "-_ !/+".contains(c))
                {
                    continue;
                }
                if self.0.len() >= 1024 {
                    break;
                }
                self.0.entry(key).or_insert_with(|| (label(title), usage));
                found = true;
            }
        }
        found
    }

    pub(super) fn apply(self, commands: &mut Vec<GameCommand>) {
        let mut seen = HashSet::new();
        commands.retain_mut(|entry| {
            if let Some((description, usage)) = std::iter::once(&entry.command)
                .chain(&entry.aliases)
                .find_map(|word| self.0.get(&word.to_ascii_lowercase()))
            {
                if entry.description.is_empty() {
                    entry.description.clone_from(description);
                }
                if !usage.is_empty() {
                    entry.usage.clone_from(usage);
                }
            }
            seen.insert((
                entry.command.clone(),
                entry.scope.clone(),
                entry.usage.clone(),
                entry.developer,
            ))
        });
        commands.sort_by_key(|c| (c.developer, !c.scope.is_empty()));
    }
}

fn resources(body: &[&str]) -> Option<String> {
    let mut changes = Vec::new();
    for (i, &token) in body.iter().enumerate() {
        if token != "PlayerModifyPropertyInt" {
            continue;
        }
        let args = &body[i + 1..body.len().min(i + 18)];
        let index = args.iter().position(|&s| s == ",")?;
        let [prop, ",", operation, ",", amount, ")", ..] = &args[index + 1..] else {
            return None;
        };
        let prop = match *prop {
            "c_playerPropMinerals" => "晶矿",
            "c_playerPropVespene" => "瓦斯",
            "c_playerPropSuppliesMade" => "补给上限",
            _ => return None,
        };
        let amount = amount.parse::<u32>().ok()?;
        let change = match *operation {
            "c_playerPropOperAdd" => format!("增加 {amount} {prop}"),
            "c_playerPropOperSetTo" => format!("将{prop}设为 {amount}"),
            _ => return None,
        };
        if !changes.contains(&change) {
            changes.push(change);
        }
        if changes.len() > 3 {
            return None;
        }
    }
    if changes.is_empty() {
        return None;
    }
    let who = if body.contains(&"c_playerGroupAlly") {
        "为盟友"
    } else {
        ""
    };
    Some(format!("{who}{}", changes.join("，")))
}

fn increase(body: &[&str], suffix: &str) -> Option<u32> {
    body.windows(4).find_map(|row| match row {
        [key, "+=", amount, ";"] if key.to_ascii_lowercase().ends_with(suffix) => {
            amount.parse().ok()
        }
        _ => None,
    })
}

fn effect(body: &[&str], handler: &str, texts: &Texts) -> Option<String> {
    if let (Some(rerolls), Some(bans)) = (increase(body, "rerolls"), increase(body, "bans")) {
        return Some(if rerolls == bans {
            format!("增加重骰和禁用次数各 {rerolls} 次")
        } else {
            format!("增加 {rerolls} 次重骰和 {bans} 次禁用")
        });
    }
    if body.contains(&"BankValueSetFromFlag")
        && body.contains(&"BankSave")
        && handler.contains("unlockall")
    {
        let target = if handler.ends_with("commanders") {
            "全部指挥官"
        } else if handler.ends_with("units") {
            "全部单位"
        } else if handler.ends_with("bonuses") {
            "全部奖励"
        } else {
            "多项战役内容"
        };
        return Some(format!("解锁{target}并保存"));
    }
    if body.contains(&"c_unitPropResources") && body.contains(&"UnitSetPropertyFixed") {
        return Some("设置资源量".into());
    }
    if handler.contains("mutation")
        && handler.contains("check")
        && body.contains(&"UIDisplayMessage")
    {
        return Some("查看突变点数".into());
    }
    if handler.ends_with("allchallenges")
        && body.contains(&"BankSave")
        && body.contains(&"\"Challenge\"")
    {
        return Some("获得全部挑战并保存".into());
    }
    if body.contains(&"VisRevealArea") && body.contains(&"RegionEntireMap") {
        return Some("显示全图".into());
    }
    if body.contains(&"UnitKill") && body.contains(&"c_unitAllianceEnemy") {
        return Some("击杀敌方单位".into());
    }
    if handler.ends_with("report") && body.contains(&"UIDisplayMessage") {
        return Some("显示调试信息".into());
    }
    if body.contains(&"PlayerGetPropertyInt")
        && body.contains(&"c_playerGroupAlly")
        && body.contains(&"UIDisplayMessage")
    {
        return Some("显示盟友资源".into());
    }
    if body.contains(&"BankSave")
        && body.contains(&"BankValueSetFromText")
        && handler.ends_with("list")
    {
        return Some("将列表写入存档".into());
    }
    if body.iter().any(|s| s.ends_with("_gf_CurseTime")) && !body.contains(&"EventChatMessage") {
        return Some("赋予诅咒".into());
    }
    if body.iter().any(|s| s.ends_with("_gf_TalentTime")) {
        for (suffix, rarity) in [
            ("givecommon", "普通"),
            ("giveuncommon", "精良"),
            ("giverare", "稀有"),
            ("giveepic", "史诗"),
            ("givelegend", "传说"),
        ] {
            if handler.ends_with(suffix) {
                return Some(format!("赋予{rarity}天赋"));
            }
        }
    }
    if let Some(resource) = resources(body) {
        return Some(resource);
    }
    for row in body.windows(7) {
        match row {
            ["UnitXPAddXP", "(", _, ",", "null", ",", value] => {
                if let Ok(n) = value.parse::<u32>() {
                    return Some(format!("增加 {n} 点单位经验"));
                }
            }
            [name, "(", count, ",", unit, ",", _]
                if name.ends_with("_gf_CreateUnitsWithDefaultFacing")
                    && body.contains(&"CameraGetTarget") =>
            {
                let id = literal(unit)?;
                let display = texts
                    .get(&format!("Unit/Name/{id}"))
                    .map(plain)
                    .unwrap_or_else(|| id.to_string());
                if safe(&display)
                    && let Ok(n) = count.parse::<u32>()
                {
                    return Some(format!("创建 {n} 个{display}"));
                }
            }
            _ => {}
        }
    }
    None
}

fn usage(body: &[&str]) -> &'static str {
    if !body.contains(&"EventChatMessage") {
        return "";
    }
    let variable = |word: &str| body.iter().any(|s| s.to_ascii_lowercase().ends_with(word));
    if variable("talentname") {
        "天赋名称"
    } else if variable("class") && body.contains(&"StringToInt") {
        "职业编号"
    } else if variable("class") && body.contains(&"StringSub") {
        "职业名称"
    } else if body.contains(&"StringToInt") || body.contains(&"StringToFixed") {
        "数值"
    } else if body.contains(&"StringSub") || body.contains(&"StringWord") {
        "参数"
    } else {
        ""
    }
}

// 判断聊天中实际输入的调试标记，不能因为作者将普通回调命名为 Debug 就隐藏指令。
pub(super) fn diagnostic(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    let name = lower.trim_start_matches(['-', '+', '!', '/', '.', '?', '_', ' ']);
    name.starts_with("debug")
        || name.starts_with("dbg")
        || matches!(
            name,
            "dev" | "developer" | "devmode" | "调试" | "调试模式" | "开发者模式"
        )
        || (name != lower && matches!(name, "test" | "测试"))
}

fn reset_save(command: &str) -> bool {
    ["bank", "save", "progress", "存档"]
        .iter()
        .any(|word| command.contains(word))
        && ["reset", "wipe", "delete", "clear", "重置", "清空", "删除"]
            .iter()
            .any(|word| command.contains(word))
}

pub(super) fn describe(
    command: &str,
    callback: &str,
    body: &[&str],
    exact: bool,
    gated: bool,
    texts: &Texts,
    help: &mut Help,
) -> Option<GameCommand> {
    let handler = callback.trim_end_matches("_Func").to_ascii_lowercase();
    let lower = command.to_ascii_lowercase();
    let mut developer = gated
        || diagnostic(command)
        || (handler.ends_with("report") && body.contains(&"UIDisplayMessage"));
    let mut description = String::new();
    for w in body.windows(4) {
        let message = match w {
            ["StringExternal", "(", key, ")"] => literal(key).and_then(|key| texts.get(key)),
            ["StringToText", "(", value, ")"] => literal(value),
            _ => None,
        };
        let Some(message) = message.filter(|s| s.len() <= 8192) else {
            continue;
        };
        let compact = plain(message);
        let line = compact
            .split(['。', '\n'])
            .next()
            .unwrap_or_default()
            .trim();
        let title = line.to_ascii_lowercase();
        if (title.contains("作弊码")
            || title.contains("指令")
            || title.contains("cheats")
            || title.contains("commands")
            || handler.contains("cheatlist")
            || handler.ends_with("help"))
            && help.record(message)
        {
            if w[0] == "StringExternal"
                && let Some(key) = literal(w[2])
                && let Some((_, Some(fallback))) = texts.0.get(key)
            {
                help.record(fallback);
            }
            description = "显示指令列表".into();
            break;
        }
        if title.contains("调试解锁") {
            developer = true;
            description = "切换调试解锁".into();
        } else if title.contains("难度") && safe(line) {
            let mut difficulty = line;
            for prefix in ["难度已设置为", "难度设置为", "难度设为"] {
                if let Some(name) = line.strip_prefix(prefix) {
                    difficulty = name.trim_start_matches(['：', ':', ' ']);
                }
            }
            if difficulty.chars().count() <= 15 {
                description = if difficulty.contains("难度") {
                    format!("切换至{difficulty}")
                } else {
                    format!("将难度设为{difficulty}")
                };
                if body.contains(&"RestartGame") {
                    description.push_str("并重新开始");
                }
            }
        }
    }
    if description.is_empty() {
        description = effect(body, &handler, texts).unwrap_or_default();
    }
    if body.contains(&"BankSectionRemove") && body.contains(&"BankSave") {
        description = "删除存档分区并保存，请谨慎使用".into();
        developer = true;
    } else if reset_save(&lower) {
        description = "可能重置存档，请谨慎使用".into();
        developer = true;
    }
    let usage = if exact { "" } else { usage(body) };
    if description.is_empty() && usage.is_empty() && handler.starts_with("gt_debug") {
        developer = true;
    }
    if description.is_empty()
        && !developer
        && usage.is_empty()
        && !lower.starts_with(['-', '!', '/'])
        && !"cheat debug command report unlock mutation bank challenge"
            .split_ascii_whitespace()
            .any(|key| handler.contains(key))
    {
        return None;
    }
    Some(GameCommand {
        command: command.into(),
        description,
        usage: usage.into(),
        developer,
        ..Default::default()
    })
}
