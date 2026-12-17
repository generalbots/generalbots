//! Minimal CSS cascade model for the #4502 Mail narrow-window regression.

mod selector;

use selector::{matches_layout_selector, specificity, split_top_level};
use std::fs;
use std::path::{Path, PathBuf};

const VIEWPORT_W: f64 = 1440.0;
const VIEWPORT_H: f64 = 940.0;

pub struct StyleRule {
    selector: String,
    declarations: Vec<(String, String)>,
    media: Vec<String>,
    containers: Vec<String>,
    order: usize,
}

fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(next) = chars.next() {
                if next == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn expand_imports(
    suite_root: &Path,
    path: &Path,
) -> Result<String, Box<dyn std::error::Error>> {
    let source = strip_comments(&fs::read_to_string(path)?);
    let mut out = String::with_capacity(source.len());
    let mut cursor = 0usize;
    loop {
        let Some(relative) = source[cursor..].find("@import") else {
            out.push_str(&source[cursor..]);
            break;
        };
        let start = cursor + relative;
        let Some(semi) = source[start..].find(';') else {
            out.push_str(&source[cursor..]);
            break;
        };
        let end = start + semi + 1;
        out.push_str(&source[cursor..start]);
        let statement = &source[start..end];
        if let Some(quote_at) = statement.find(|ch| ch == '"' || ch == '\'') {
            let rest = &statement[quote_at + 1..];
            if let Some(quote_char) = statement[quote_at..].chars().next() {
                if let Some(close_rel) = rest.find(quote_char) {
                    let href = &rest[..close_rel];
                    let target = match href.split('?').next() {
                        Some(value) => value,
                        None => href,
                    };
                    let absolute = match target.strip_prefix("/suite/") {
                        Some(rest) => suite_root.join(rest),
                        None => match path.parent() {
                            Some(parent) => parent.join(target),
                            None => PathBuf::from(target),
                        },
                    };
                    out.push_str(&expand_imports(suite_root, &absolute)?);
                }
            }
        }
        cursor = end;
    }
    Ok(out)
}

fn parse_declarations(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for piece in body.split(';') {
        let Some(colon) = piece.find(':') else {
            continue;
        };
        if colon == 0 {
            continue;
        }
        let property = collapse_ws(&piece[..colon]).to_lowercase();
        let value = collapse_ws(&piece[colon + 1..]);
        if !property.is_empty() && !value.is_empty() {
            out.push((property, value));
        }
    }
    out
}

fn parse_rules(
    source: &str,
    media: &mut Vec<String>,
    containers: &mut Vec<String>,
    order: &mut usize,
    out: &mut Vec<StyleRule>,
) {
    let bytes = source.as_bytes();
    let mut index = 0usize;
    while index < source.len() {
        let Some(open_rel) = source[index..].find('{') else {
            break;
        };
        let open = index + open_rel;
        let raw_prelude = source[index..open]
            .trim_matches(|c: char| c.is_whitespace() || c == ';');
        let prelude = collapse_ws(raw_prelude);
        let mut depth = 1i32;
        let mut close = open + 1;
        while close < bytes.len() {
            match bytes[close] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            close += 1;
        }
        if close >= bytes.len() {
            break;
        }
        let body = &source[open + 1..close];
        if prelude.starts_with("@media") {
            media.push(prelude);
            parse_rules(body, media, containers, order, out);
            media.pop();
        } else if prelude.starts_with("@container") {
            containers.push(prelude);
            parse_rules(body, media, containers, order, out);
            containers.pop();
        } else if prelude.starts_with("@supports") || prelude.starts_with("@layer") {
            parse_rules(body, media, containers, order, out);
        } else if !prelude.starts_with('@') && !prelude.is_empty() {
            let declarations = parse_declarations(body);
            if !declarations.is_empty() {
                *order += 1;
                out.push(StyleRule {
                    selector: prelude.clone(),
                    declarations,
                    media: media.clone(),
                    containers: containers.clone(),
                    order: *order,
                });
            }
        }
        index = close + 1;
    }
}

pub fn load_cascade(
    suite_root: &Path,
    stylesheets: &[&str],
) -> Result<Vec<StyleRule>, Box<dyn std::error::Error>> {
    let mut rules = Vec::new();
    let mut order = 0usize;
    for stylesheet in stylesheets {
        let source = expand_imports(suite_root, &suite_root.join(stylesheet))?;
        parse_rules(
            &source,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut order,
            &mut rules,
        );
    }
    Ok(rules)
}

fn parse_px(value: &str) -> Option<f64> {
    value
        .trim()
        .strip_suffix("px")?
        .trim()
        .parse::<f64>()
        .ok()
}

fn conditions_match(prelude: &str, width: f64, height: f64) -> bool {
    let mut rest = prelude;
    while let Some(open) = rest.find('(') {
        let Some(close_rel) = rest[open + 1..].find(')') else {
            break;
        };
        let content = rest[open + 1..open + 1 + close_rel].trim();
        if let Some((raw_property, raw_value)) = content.split_once(':') {
            let property = raw_property.trim();
            let value = raw_value.trim();
            let allowed = match property {
                "max-width" | "max-inline-size" => match parse_px(value) {
                    Some(limit) => width <= limit,
                    None => true,
                },
                "min-width" | "min-inline-size" => match parse_px(value) {
                    Some(limit) => width >= limit,
                    None => true,
                },
                "max-height" | "max-block-size" => match parse_px(value) {
                    Some(limit) => height <= limit,
                    None => true,
                },
                "min-height" | "min-block-size" => match parse_px(value) {
                    Some(limit) => height >= limit,
                    None => true,
                },
                _ => true,
            };
            if !allowed {
                return false;
            }
        }
        rest = &rest[open + 1 + close_rel + 1..];
    }
    true
}

pub fn resolve_property(
    rules: &[StyleRule],
    container_width: f64,
    collapsed: bool,
    property: &str,
) -> Option<(String, String)> {
    let mut winner: Option<((usize, usize), usize, String, String)> = None;
    for rule in rules {
        if !rule
            .media
            .iter()
            .all(|prelude| conditions_match(prelude, VIEWPORT_W, VIEWPORT_H))
        {
            continue;
        }
        if !rule
            .containers
            .iter()
            .all(|prelude| conditions_match(prelude, container_width, VIEWPORT_H))
        {
            continue;
        }
        let mut best_selector: Option<((usize, usize), String)> = None;
        for part in split_top_level(&rule.selector, ',') {
            if !matches_layout_selector(part, collapsed) {
                continue;
            }
            let score = specificity(part);
            let better = match &best_selector {
                None => true,
                Some((current, _)) => {
                    score.0 > current.0 || (score.0 == current.0 && score.1 > current.1)
                }
            };
            if better {
                best_selector = Some((score, part.to_string()));
            }
        }
        let Some((score, selector)) = best_selector else {
            continue;
        };
        let Some(value) = rule
            .declarations
            .iter()
            .find(|(name, _)| name == property)
            .map(|(_, value)| value.clone())
        else {
            continue;
        };
        let wins = match &winner {
            None => true,
            Some((current_score, current_order, _, _)) => {
                score.0 > current_score.0
                    || (score.0 == current_score.0
                        && (score.1 > current_score.1
                            || (score.1 == current_score.1 && rule.order >= *current_order)))
            }
        };
        if wins {
            winner = Some((score, rule.order, selector, value));
        }
    }
    winner.map(|(_, _, selector, value)| (selector, value))
}

pub fn nav_width(container_width: f64) -> f64 {
    (container_width * 0.20).clamp(208.0, 280.0)
}

pub fn tracks(grid: &str, container_width: f64) -> Option<Vec<f64>> {
    match grid {
        "minmax(0, 1fr)" => Some(vec![container_width]),
        "var(--gb-panel-nav-w) minmax(0, 1fr)" => {
            let rail = nav_width(container_width);
            Some(vec![rail, container_width - rail])
        }
        "52px minmax(0, 1fr)" => Some(vec![52.0, container_width - 52.0]),
        _ => None,
    }
}

pub fn rule_has(
    rules: &[StyleRule],
    container_fragment: Option<&str>,
    media_fragment: Option<&str>,
    selector_fragment: &str,
    property: &str,
    value: &str,
) -> bool {
    rules.iter().any(|rule| {
        let container_ok = match container_fragment {
            Some(fragment) => rule
                .containers
                .iter()
                .any(|prelude| prelude.contains(fragment)),
            None => true,
        };
        let media_ok = match media_fragment {
            Some(fragment) => rule
                .media
                .iter()
                .any(|prelude| prelude.contains(fragment)),
            None => true,
        };
        container_ok
            && media_ok
            && split_top_level(&rule.selector, ',')
                .iter()
                .any(|part| part.contains(selector_fragment))
            && rule
                .declarations
                .iter()
                .any(|(name, current)| name == property && current == value)
    })
}
