use crate::apps_ui::batch_59::folder_root::support::{regex, strip_comments, suite};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Elem {
    pub tag: String,
    pub classes: Vec<String>,
}

impl Elem {
    pub fn new(tag: &str, classes: &[&str]) -> Self {
        Self {
            tag: tag.to_string(),
            classes: classes.iter().map(|value| value.to_string()).collect(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selectors: Vec<String>,
    pub declarations: Vec<(String, String)>,
    pub order: usize,
}

#[derive(Clone, Debug)]
pub struct Sides {
    pub top: String,
    pub right: String,
    pub bottom: String,
    pub left: String,
}

const ROOT_FONT_PX: f64 = 16.0;

fn css_blocks(source: &str) -> Vec<(String, String)> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < source.len() {
        let Some(relative) = source[index..].find('{') else {
            break;
        };
        let open = index + relative;
        let mut depth = 1usize;
        let mut close = open + 1;
        while close < source.len() {
            if bytes[close] == b'{' {
                depth += 1;
            } else if bytes[close] == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            close += 1;
        }
        let prelude = source[index..open].trim().to_string();
        let body = if close < source.len() {
            source[open + 1..close].to_string()
        } else {
            source[open + 1..].to_string()
        };
        out.push((prelude, body));
        index = if close < source.len() {
            close + 1
        } else {
            source.len()
        };
    }
    out
}

fn media_allows(prelude: &str, width: f64) -> bool {
    let max = regex(r"max-width:\s*([\d.]+)px")
        .captures(prelude)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<f64>().ok());
    let min = regex(r"min-width:\s*([\d.]+)px")
        .captures(prelude)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<f64>().ok());
    if max.is_none() && min.is_none() {
        return false;
    }
    if let Some(maximum) = max {
        if width > maximum {
            return false;
        }
    }
    if let Some(minimum) = min {
        if width < minimum {
            return false;
        }
    }
    true
}

pub fn collect_rules(source: &str, width: f64, out: &mut Vec<Rule>) {
    for (prelude, body) in css_blocks(source) {
        if prelude.starts_with('@') {
            if prelude.starts_with("@media") && media_allows(&prelude, width) {
                collect_rules(&body, width, out);
            }
            continue;
        }
        let declarations = body
            .split(';')
            .filter_map(|part| {
                let (name, value) = part.split_once(':')?;
                Some((name.trim().to_lowercase(), value.trim().to_string()))
            })
            .collect::<Vec<_>>();
        let selectors = prelude
            .split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect::<Vec<_>>();
        let order = out.len();
        out.push(Rule {
            selectors,
            declarations,
            order,
        });
    }
}

fn specificity(selector: &str) -> usize {
    let ids = regex(r"#[\w-]+").find_iter(selector).count();
    let classes = regex(r"\.[\w-]+|\[[^\]]*\]").find_iter(selector).count();
    let stripped = regex(r"#[\w-]+|\.[\w-]+|\[[^\]]*\]").replace_all(selector, " ");
    let tags = regex(r"[a-zA-Z][\w-]*").find_iter(&stripped).count();
    ids * 100 + classes * 10 + tags
}

pub fn token_map() -> BTreeMap<String, String> {
    let source = strip_comments(&suite("css/identity-tokens.css"));
    let re = regex(r"(--id-[\w-]+)\s*:\s*([^;]+);");
    let mut map = BTreeMap::new();
    for captures in re.captures_iter(&source) {
        if let (Some(name), Some(value)) = (captures.get(1), captures.get(2)) {
            map.entry(name.as_str().to_string())
                .or_insert_with(|| value.as_str().trim().to_string());
        }
    }
    map
}

fn resolve_vars(value: &str, tokens: &BTreeMap<String, String>) -> String {
    let re = regex(r"var\(\s*(--[\w-]+)\s*(?:,\s*([^)]*))?\)");
    let mut out = String::new();
    let mut cursor = 0usize;
    for captures in re.captures_iter(value) {
        let Some(whole) = captures.get(0) else {
            continue;
        };
        out.push_str(&value[cursor..whole.start()]);
        let name = captures.get(1).map(|value| value.as_str()).unwrap_or("");
        if let Some(resolved) = tokens.get(name) {
            out.push_str(resolved);
        } else if let Some(fallback) = captures.get(2) {
            out.push_str(fallback.as_str().trim());
        } else {
            out.push_str(whole.as_str());
        }
        cursor = whole.end();
    }
    out.push_str(&value[cursor..]);
    out
}

fn compound_matches(elem: &Elem, compound: &str) -> bool {
    if compound.is_empty() || compound.contains(':') || compound.starts_with('#') {
        return false;
    }
    let mut parts = compound.split('.');
    let first = parts.next().unwrap_or("");
    if !first.is_empty() && first != "*" && first != elem.tag {
        return false;
    }
    for class in parts {
        if class.is_empty() || !elem.classes.iter().any(|name| name == class) {
            return false;
        }
    }
    true
}

fn selector_matches(elem: &Elem, ancestors: &[&Elem], selector: &str) -> bool {
    if selector.contains(':') {
        return false;
    }
    let parts: Vec<&str> = selector.split_whitespace().collect();
    let Some((last, rest)) = parts.split_last() else {
        return false;
    };
    if !compound_matches(elem, last) {
        return false;
    }
    let mut cursor = ancestors.len();
    for part in rest.iter().rev() {
        let mut matched = false;
        while cursor > 0 {
            cursor -= 1;
            if compound_matches(ancestors[cursor], part) {
                matched = true;
                break;
            }
        }
        if !matched {
            return false;
        }
    }
    true
}

pub fn computed_style(
    elem: &Elem,
    ancestors: &[&Elem],
    source: &str,
    width: f64,
    tokens: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut rules: Vec<Rule> = Vec::new();
    collect_rules(source, width, &mut rules);
    let mut winners: BTreeMap<String, (usize, usize, String)> = BTreeMap::new();
    for rule in &rules {
        for selector in &rule.selectors {
            if !selector_matches(elem, ancestors, selector) {
                continue;
            }
            let spec = specificity(selector);
            for (name, value) in &rule.declarations {
                let replace = match winners.get(name) {
                    None => true,
                    Some((previous_spec, previous_order, _)) => {
                        spec > *previous_spec
                            || (spec == *previous_spec && rule.order >= *previous_order)
                    }
                };
                if replace {
                    winners.insert(name.clone(), (spec, rule.order, value.clone()));
                }
            }
        }
    }
    let mut style = BTreeMap::new();
    for (name, (_, _, value)) in winners {
        style.insert(name, resolve_vars(&value, tokens));
    }
    style
}

pub fn css_px(value: &str) -> f64 {
    let text = value.trim();
    if text == "0" {
        return 0.0;
    }
    let re = regex(r"^(-?[\d.]+)(px|rem)?$");
    let Some(captures) = re.captures(text) else {
        return f64::NAN;
    };
    let number = captures
        .get(1)
        .and_then(|value| value.as_str().parse::<f64>().ok())
        .unwrap_or(f64::NAN);
    let unit = captures.get(2).map(|value| value.as_str()).unwrap_or("");
    number * if unit == "rem" { ROOT_FONT_PX } else { 1.0 }
}

pub fn box_sides(value: &str) -> Sides {
    let parts: Vec<&str> = value.split_whitespace().filter(|part| !part.is_empty()).collect();
    if parts.is_empty() {
        return Sides {
            top: "0".to_string(),
            right: "0".to_string(),
            bottom: "0".to_string(),
            left: "0".to_string(),
        };
    }
    let top = parts[0];
    let right = parts.get(1).copied().unwrap_or(top);
    let bottom = parts.get(2).copied().unwrap_or(top);
    let left = parts.get(3).copied().unwrap_or(right);
    Sides {
        top: top.to_string(),
        right: right.to_string(),
        bottom: bottom.to_string(),
        left: left.to_string(),
    }
}

pub fn task_geometry(style: &BTreeMap<String, String>) -> (f64, f64) {
    let padding = box_sides(style.get("padding").map(String::as_str).unwrap_or("0"));
    let pad_block = css_px(&padding.top) + css_px(&padding.bottom);
    let minimum_text = style
        .get("min-block-size")
        .or_else(|| style.get("min-height"))
        .map(String::as_str)
        .unwrap_or("0");
    let minimum = css_px(minimum_text);
    let minimum = if minimum.is_finite() { minimum } else { 0.0 };
    let block_size = minimum.max(12.0 * 1.2 + pad_block);
    (pad_block, block_size)
}

pub fn border_px(style: &BTreeMap<String, String>) -> f64 {
    let Some(border) = style.get("border") else {
        return 0.0;
    };
    regex(r"(?:^|\s)([\d.]+)px")
        .captures(border)
        .and_then(|captures| captures.get(1))
        .and_then(|value| value.as_str().parse::<f64>().ok())
        .unwrap_or(0.0)
}

pub fn declarations_of(rule: &Rule) -> BTreeMap<String, String> {
    rule.declarations.iter().cloned().collect()
}
