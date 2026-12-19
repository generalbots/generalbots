use super::support::{regex, strip_comments};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub width: f64,
    pub height: f64,
    pub container_width: f64,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub prelude: String,
    pub body: String,
    pub children: Vec<Rule>,
    pub at_rule: bool,
}

pub fn norm(text: &str) -> String {
    let collapsed = match regex(r"\s+") {
        Ok(re) => re.replace_all(text, " ").into_owned(),
        Err(_) => text.to_string(),
    };
    collapsed.trim().to_string()
}

pub fn px(value: &str) -> Option<f64> {
    let normalized = norm(value);
    let re = regex(r"^(-?[\d.]+)px$").ok()?;
    let captures = re.captures(&normalized)?;
    let raw = captures.get(1)?.as_str();
    raw.parse::<f64>().ok()
}

fn blocks(source: &str) -> Vec<(String, String)> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < source.len() {
        let open = match source[index..].find('{') {
            Some(offset) => index + offset,
            None => break,
        };
        let mut depth = 1i32;
        let mut close = open + 1;
        while close < bytes.len() {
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
        if close >= bytes.len() {
            break;
        }
        out.push((
            norm(&source[index..open]),
            source[open + 1..close].to_string(),
        ));
        index = close + 1;
    }
    out
}

fn parse_rules(text: &str) -> Result<Vec<Rule>, String> {
    let clean = strip_comments(text)?;
    let mut out = Vec::new();
    for (prelude, body) in blocks(&clean) {
        if prelude.starts_with('@') {
            let nested = if prelude.starts_with("@media")
                || prelude.starts_with("@container")
                || prelude.starts_with("@supports")
            {
                parse_rules(&body)?
            } else {
                Vec::new()
            };
            out.push(Rule {
                prelude,
                body,
                children: nested,
                at_rule: true,
            });
        } else {
            out.push(Rule {
                prelude,
                body,
                children: Vec::new(),
                at_rule: false,
            });
        }
    }
    Ok(out)
}

fn read_css(path: &Path, suite_root: &Path) -> Result<String, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let re = regex(r#"@import\s+url\(\s*["']?([^"')]+)["']?\s*\)\s*;"#)?;
    let mut out = String::new();
    let mut last = 0usize;
    for captures in re.captures_iter(&source) {
        let full = match captures.get(0) {
            Some(value) => value,
            None => continue,
        };
        let href = match captures.get(1) {
            Some(value) => value.as_str(),
            None => continue,
        };
        out.push_str(&source[last..full.start()]);
        let target = match href.split('?').next() {
            Some(value) => value,
            None => href,
        };
        let absolute: PathBuf = if let Some(rest) = target.strip_prefix("/suite/") {
            suite_root.join(rest)
        } else {
            match path.parent() {
                Some(parent) => parent.join(target),
                None => PathBuf::from(target),
            }
        };
        out.push_str(&read_css(&absolute, suite_root)?);
        last = full.end();
    }
    out.push_str(&source[last..]);
    Ok(out)
}

pub fn load_stylesheet(root: &Path, rel: &str) -> Result<Vec<Rule>, String> {
    let suite_root = root.join("botui/ui/suite");
    let path = suite_root.join(rel);
    let css = read_css(&path, &suite_root)?;
    parse_rules(&css)
}

fn media_allows(prelude: &str, view: &View) -> Result<bool, String> {
    let max_w = regex(r"max-width:\s*([\d.]+)px")?;
    let min_w = regex(r"min-width:\s*([\d.]+)px")?;
    let max_h = regex(r"max-height:\s*([\d.]+)px")?;
    let min_h = regex(r"min-height:\s*([\d.]+)px")?;
    if let Some(captures) = max_w.captures(prelude) {
        if let Some(raw) = captures.get(1) {
            let value: f64 = raw
                .as_str()
                .parse()
                .map_err(|error| format!("bad max-width: {error}"))?;
            if view.width > value {
                return Ok(false);
            }
        }
    }
    if let Some(captures) = min_w.captures(prelude) {
        if let Some(raw) = captures.get(1) {
            let value: f64 = raw
                .as_str()
                .parse()
                .map_err(|error| format!("bad min-width: {error}"))?;
            if view.width < value {
                return Ok(false);
            }
        }
    }
    if let Some(captures) = max_h.captures(prelude) {
        if let Some(raw) = captures.get(1) {
            let value: f64 = raw
                .as_str()
                .parse()
                .map_err(|error| format!("bad max-height: {error}"))?;
            if view.height > value {
                return Ok(false);
            }
        }
    }
    if let Some(captures) = min_h.captures(prelude) {
        if let Some(raw) = captures.get(1) {
            let value: f64 = raw
                .as_str()
                .parse()
                .map_err(|error| format!("bad min-height: {error}"))?;
            if view.height < value {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn container_allows(prelude: &str, view: &View) -> Result<bool, String> {
    let condition_re = regex(r"@container\b[^(]*\(([^)]*)\)")?;
    let condition = match condition_re.captures(prelude) {
        Some(captures) => match captures.get(1) {
            Some(value) => value.as_str().to_string(),
            None => return Ok(true),
        },
        None => return Ok(true),
    };
    let max_w = regex(r"max-(?:inline-)?(?:size|width):\s*([\d.]+)px")?;
    let min_w = regex(r"min-(?:inline-)?(?:size|width):\s*([\d.]+)px")?;
    if let Some(captures) = max_w.captures(&condition) {
        if let Some(raw) = captures.get(1) {
            let value: f64 = raw
                .as_str()
                .parse()
                .map_err(|error| format!("bad container max: {error}"))?;
            if view.container_width > value {
                return Ok(false);
            }
        }
    }
    if let Some(captures) = min_w.captures(&condition) {
        if let Some(raw) = captures.get(1) {
            let value: f64 = raw
                .as_str()
                .parse()
                .map_err(|error| format!("bad container min: {error}"))?;
            if view.container_width < value {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn specificity(part: &str) -> usize {
    let chars: Vec<char> = part.chars().collect();
    let mut ids = 0usize;
    let mut classes = 0usize;
    let mut index = 0usize;
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    while index < chars.len() {
        let current = chars[index];
        if current == '#' {
            let mut next = index + 1;
            if next < chars.len() && is_word(chars[next]) {
                ids += 1;
                while next < chars.len() && is_word(chars[next]) {
                    next += 1;
                }
                index = next;
                continue;
            }
        }
        if current == '.' {
            let mut next = index + 1;
            if next < chars.len() && is_word(chars[next]) {
                classes += 1;
                while next < chars.len() && is_word(chars[next]) {
                    next += 1;
                }
                index = next;
                continue;
            }
        }
        if current == '[' {
            classes += 1;
            let mut next = index + 1;
            while next < chars.len() && chars[next] != ']' {
                next += 1;
            }
            index = (next + 1).min(chars.len());
            continue;
        }
        if current == ':' {
            if index + 1 < chars.len() && chars[index + 1] == ':' {
                index += 2;
                continue;
            }
            let mut next = index + 1;
            if next < chars.len() && is_word(chars[next]) {
                classes += 1;
                while next < chars.len() && is_word(chars[next]) {
                    next += 1;
                }
                index = next;
                continue;
            }
        }
        index += 1;
    }
    ids * 100 + classes * 10
}

fn declarations(body: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for piece in body.split(';') {
        let colon = match piece.find(':') {
            Some(value) if value > 0 => value,
            _ => continue,
        };
        let property = norm(&piece[..colon]).to_lowercase();
        let value = norm(&piece[colon + 1..]);
        out.insert(property, value);
    }
    out
}

fn walk(
    rules: &[Rule],
    view: &View,
    wanted: &[String],
    result: &mut BTreeMap<String, String>,
    winners: &mut BTreeMap<String, usize>,
) -> Result<(), String> {
    for rule in rules {
        if rule.at_rule {
            if rule.prelude.starts_with("@media") && media_allows(&rule.prelude, view)? {
                walk(&rule.children, view, wanted, result, winners)?;
            } else if rule.prelude.starts_with("@container")
                && container_allows(&rule.prelude, view)?
            {
                walk(&rule.children, view, wanted, result, winners)?;
            }
            continue;
        }
        for part in rule.prelude.split(',') {
            let candidate = norm(part);
            if !wanted.iter().any(|item| item == &candidate) {
                continue;
            }
            let score = specificity(&candidate);
            for (property, value) in declarations(&rule.body) {
                let better = match winners.get(&property) {
                    Some(existing) => *existing <= score,
                    None => true,
                };
                if !better {
                    continue;
                }
                winners.insert(property.clone(), score);
                result.insert(property, value);
            }
        }
    }
    Ok(())
}

pub fn resolve_rules(
    rules: &[Rule],
    view: &View,
    selectors: &[&str],
) -> Result<BTreeMap<String, String>, String> {
    let wanted: Vec<String> = selectors.iter().map(|item| norm(item)).collect();
    let mut result = BTreeMap::new();
    let mut winners = BTreeMap::new();
    walk(rules, view, &wanted, &mut result, &mut winners)?;
    Ok(result)
}
