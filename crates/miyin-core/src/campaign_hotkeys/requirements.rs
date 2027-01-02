//! Requirements 的 Show、Use 和可静态判断的验证器。
//! 只证明常量、共同前提和直接矛盾。不同科技可否共存不由名称推断。
use super::catalog::{Catalogs, Kind, Node};
use super::dependencies::Package;
use std::collections::BTreeSet;

#[derive(Default, Debug)]
pub(super) struct Gate {
    pub terms: BTreeSet<String>,
    pub reason: Option<String>,
    pub hidden: bool,
}

impl Gate {
    pub fn review(&mut self, message: impl Into<String>) {
        if self.reason.is_none() {
            self.reason = Some(message.into())
        }
    }
    fn term(&mut self, key: String, positive: bool) {
        let inverse = format!("!{key}");
        self.hidden |= self.terms.contains(if positive { &inverse } else { &key });
        self.terms.insert(if positive { key } else { inverse });
    }

    pub fn read(&mut self, books: &Catalogs<'_>, layers: &[&Package], row: &Node) {
        self.hidden |= row.removed()
            || row.flag("Hidden")
            || row.flag("IgnoreUser")
            || matches!(row.get("State"), "Hidden" | "Suppressed");
        if row.incomplete {
            self.review("继承数据不完整");
        }
        if !matches!(row.get("State"), "" | "Available" | "Enabled") {
            self.review(format!("命令状态受限（{}）", row.get("State")));
        }
        if row.flag("Disabled") || matches!(row.get("Enabled"), "0" | "false") {
            self.review("命令尚未启用");
        }
        let mut budget = 96;
        for field in ["Requirements", "Requirement", "Use", "Show"] {
            for id in std::iter::once(row.get(field)).chain(row.children(field).map(link)) {
                if id.is_empty() {
                    continue;
                }
                if let Some(reason) = layers.iter().find_map(|p| p.triggers.requirement.get(id)) {
                    // 脚本可以临时关闭整个前提，不能再用静态表达式证明互斥或隐藏。
                    self.review(reason.clone());
                } else {
                    self.requirement(books, id, true, &mut budget)
                }
            }
        }
        for field in [
            "ValidatorArray",
            "Validator",
            "Validators",
            "DisplayCondition",
        ] {
            if !row.get(field).is_empty() {
                self.validator(books, row.get(field), true, &mut budget)
            }
            for cond in row.children(field) {
                if cond.field("value") == Some("") {
                    continue;
                }
                self.validator(books, link(cond), true, &mut budget);
            }
        }
    }

    fn requirement(&mut self, books: &Catalogs<'_>, id: &str, positive: bool, budget: &mut usize) {
        if *budget == 0 {
            self.review("条件层数过多或存在循环");
            return;
        }
        *budget -= 1;
        let Some(rule) = books.resolve(Kind::Requirement, id) else {
            self.node(books, id, positive, budget);
            return;
        };
        if rule.incomplete {
            self.review("条件继承不完整");
            return;
        }
        let mut links = Vec::new();
        for field in ["Show", "Use"] {
            if !rule.get(field).is_empty() {
                links.push(rule.get(field))
            }
            for elem in rule.children(field) {
                links.push(link(elem))
            }
            if let Some(elem) = rule.child("NodeArray", field).filter(|e| !e.removed()) {
                links.push(link(elem))
            }
        }
        links.retain(|s| !s.is_empty());
        if links.is_empty() || (!positive && links.len() > 1) {
            self.review(format!("条件需核对（{id}）"));
            return;
        }
        for key in links {
            self.node(books, key, positive, budget)
        }
    }

    fn node(&mut self, books: &Catalogs<'_>, id: &str, positive: bool, budget: &mut usize) {
        if *budget == 0 {
            self.review("条件过多或存在循环");
            return;
        }
        *budget -= 1;
        let Some(n) = books.resolve(Kind::Node, id) else {
            self.review(format!("条件尚未解析（{id}）"));
            return;
        };
        let ops: Vec<_> = n.children("OperandArray").map(link).collect();
        let op = n.tag.trim_start_matches("CRequirement");
        if n.incomplete {
            self.review("条件节点继承不完整");
            return;
        }
        match op {
            "Const" => {
                match n
                    .field("Value")
                    .or_else(|| n.field("value"))
                    .unwrap_or(id)
                    .parse::<i32>()
                {
                    Ok(v) => self.hidden |= (v != 0) != positive,
                    _ => self.review("条件常量未知"),
                }
            }
            "Not" if ops.len() == 1 => self.node(books, ops[0], !positive, budget),
            "And" | "Or" if !ops.is_empty() && ((op == "And") == positive || ops.len() == 1) => {
                for child in ops {
                    self.node(books, child, positive, budget)
                }
            }
            "Eq" | "NE" | "GT" | "LTE" | "LT" | "GTE" if ops.len() == 2 => {
                let constant = |s: &str| {
                    books
                        .resolve(Kind::Node, s)
                        .filter(|n| n.tag == "CRequirementConst")
                        .and_then(|n| {
                            n.field("Value")
                                .or_else(|| n.field("value"))
                                .unwrap_or(s)
                                .parse::<i32>()
                                .ok()
                        })
                        .or_else(|| s.parse::<i32>().ok())
                };
                let (operand, truth) = match (constant(ops[0]), constant(ops[1]), op) {
                    (_, Some(0), "Eq" | "LTE") | (_, Some(1), "LT") => (ops[0], false),
                    (_, Some(0), "NE" | "GT") | (_, Some(1), "GTE") => (ops[0], true),
                    (Some(0), _, "Eq" | "GTE") | (Some(1), _, "GT") => (ops[1], false),
                    (Some(0), _, "NE" | "LT") | (Some(1), _, "LTE") => (ops[1], true),
                    _ => {
                        self.review(format!("数量条件需核对（{id}）"));
                        return;
                    }
                };
                self.node(books, operand, truth == positive, budget)
            }
            "CountUpgrade" | "CountUnit" | "CountBehavior" | "CountAbil" => {
                let count = n.children("Count").next().unwrap_or(&n);
                let name = count.get("Link");
                if name.is_empty() || name.contains('#') {
                    self.review("计数条件目标未知");
                    return;
                }
                self.term(
                    format!(
                        "{op}/{name}/{}/{}",
                        count.get("State"),
                        count.get("Location")
                    ),
                    positive,
                );
            }
            "AllowAbil" | "AllowUnit" | "AllowBehavior" | "AllowUpgrade"
                if !n.get("Link").is_empty() =>
            {
                self.term(format!("{op}/{}", n.get("Link")), positive);
            }
            _ => self.review(format!("复合条件需核对（{id}）")),
        }
    }

    fn validator(&mut self, books: &Catalogs<'_>, id: &str, positive: bool, budget: &mut usize) {
        if *budget == 0 {
            self.review("验证器过多或存在循环");
            return;
        }
        *budget -= 1;
        let Some(row) = books.resolve(Kind::Validator, id) else {
            self.review(format!("验证器尚未解析（{id}）"));
            return;
        };
        let yes = positive != row.flag("Negate");
        match row.tag.as_str() {
            "CValidatorPlayerRequirement"
                if !row.get("Value").is_empty() && row.field("Find").is_some() =>
            {
                self.requirement(books, row.get("Value"), yes == row.flag("Find"), budget)
            }
            "CValidatorCombine"
                if matches!((row.get("Type"), yes), ("And", true) | ("Or", false))
                    && row.children("CombineArray").next().is_some() =>
            {
                for child in row.children("CombineArray") {
                    self.validator(books, link(child), yes, budget)
                }
            }
            _ => self.review(format!("验证器依赖游戏状态（{id}）")),
        }
    }
}

pub(super) fn link(row: &Node) -> &str {
    row.field("Link")
        .or_else(|| row.field("value"))
        .or_else(|| row.field("Value"))
        .unwrap_or_default()
}
