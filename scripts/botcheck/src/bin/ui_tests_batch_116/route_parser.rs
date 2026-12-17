//! Parser half of the route-contract harness (00_harness.js).

use super::route_harness::{
    curated_catalog_files, inventory_files, line_of, paren_block, regex, rust_files,
    top_level_comma, Gap, InventoryEntry, RouteRegistration, ANY_VERBS, CATALOG_MOD, METHODS,
};
use super::support::read;
use std::collections::HashMap;
use std::sync::OnceLock;

fn read_consts() -> HashMap<String, String> {
    let decl_rx = match regex(
        r#"\b(?:pub(?:\([^)]*\))?\s+)?const\s+([A-Z][A-Z0-9_]*)\s*:\s*&\s*'?static\s+str\s*=\s*([\s\S]*?);"#,
    ) {
        Some(rx) => rx,
        None => return HashMap::new(),
    };
    let literal_rx = match regex(r#"^"([^"]*)"$"#) {
        Some(rx) => rx,
        None => return HashMap::new(),
    };
    let concat_rx = match regex(r#"^concat!\(([\s\S]*)\)$"#) {
        Some(rx) => rx,
        None => return HashMap::new(),
    };
    let quoted_rx = match regex(r#"^"[^"]*"$"#) {
        Some(rx) => rx,
        None => return HashMap::new(),
    };
    let mut values: HashMap<String, String> = HashMap::new();
    for rel in rust_files() {
        let text = read(&rel);
        for caps in decl_rx.captures_iter(&text) {
            let name = match caps.get(1) {
                Some(found) => found.as_str().to_string(),
                None => continue,
            };
            let expr = match caps.get(2) {
                Some(found) => found.as_str().trim(),
                None => continue,
            };
            if let Some(literal) = literal_rx.captures(expr) {
                if let Some(value) = literal.get(1) {
                    values.insert(name, value.as_str().to_string());
                    continue;
                }
            }
            if let Some(concat) = concat_rx.captures(expr) {
                let inner = match concat.get(1) {
                    Some(found) => found.as_str(),
                    None => continue,
                };
                let parts: Vec<&str> = inner.split(',').map(|part| part.trim()).collect();
                let all_quoted = !parts.is_empty()
                    && parts.iter().all(|part| quoted_rx.is_match(part));
                if all_quoted {
                    let mut joined = String::new();
                    for part in parts {
                        joined.push_str(part.trim_matches('"'));
                    }
                    values.insert(name, joined);
                }
            }
        }
    }
    values
}

fn resolve_path(expr: &str, consts: &HashMap<String, String>) -> Option<String> {
    let value = expr.trim().trim_start_matches('&');
    let literal_rx = regex(r#"^"([^"]*)"$"#);
    if let Some(rx) = literal_rx {
        if let Some(caps) = rx.captures(value) {
            if let Some(literal) = caps.get(1) {
                return Some(literal.as_str().to_string());
            }
        }
    }
    let name_rx = regex(r"^(?:[A-Za-z_][A-Za-z0-9_]*::)*([A-Z][A-Z0-9_]*)$");
    if let Some(rx) = name_rx {
        if let Some(caps) = rx.captures(value) {
            if let Some(name) = caps.get(1) {
                if let Some(found) = consts.get(name.as_str()) {
                    return Some(found.clone());
                }
            }
        }
    }
    let format_rx = regex(r#"^format!\("([^"]*)"\)$"#);
    if let Some(rx) = format_rx {
        if let Some(caps) = rx.captures(value) {
            if let Some(formatted) = caps.get(1) {
                let placeholder_rx = regex(r"\{([A-Z][A-Z0-9_]*)\}");
                let replaced = match placeholder_rx {
                    Some(prx) => prx
                        .replace_all(formatted.as_str(), |caps: &regex::Captures<'_>| {
                            let key = match caps.get(1) {
                                Some(found) => found.as_str(),
                                None => return String::new(),
                            };
                            match consts.get(key) {
                                Some(found) => found.clone(),
                                None => format!("{{{key}}}"),
                            }
                        })
                        .to_string(),
                    None => formatted.as_str().to_string(),
                };
                return Some(replaced);
            }
        }
    }
    None
}

fn compute_route_registrations(consts: &HashMap<String, String>) -> Vec<RouteRegistration> {
    let macro_rx = match regex(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*\(") {
        Some(rx) => rx,
        None => return Vec::new(),
    };
    let handler_rx = match regex(r"^\s*([A-Za-z_][A-Za-z0-9_:]+)") {
        Some(rx) => rx,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for rel in rust_files() {
        let text = read(&rel);
        let mut position = 0usize;
        loop {
            let index = match text.get(position..).and_then(|tail| tail.find(".route(")) {
                Some(at) => position + at,
                None => break,
            };
            let paren = paren_block(&text, index + ".route".len());
            position = paren.1;
            let comma = match top_level_comma(&paren.0) {
                Some(at) => at,
                None => continue,
            };
            let route_path = match resolve_path(&paren.0[..comma], consts) {
                Some(path) => path,
                None => continue,
            };
            let tail = &paren.0[comma + 1..];
            for found in macro_rx.captures_iter(tail) {
                let whole = match found.get(0) {
                    Some(m) => m,
                    None => continue,
                };
                let fn_name = match found.get(1) {
                    Some(m) => m.as_str(),
                    None => continue,
                };
                let paren_start = whole.start() + whole.as_str().len() - 1;
                let inner = paren_block(tail, paren_start).0;
                let verb = if fn_name == "any" {
                    "any".to_string()
                } else {
                    fn_name
                        .strip_prefix("axum_")
                        .unwrap_or(fn_name)
                        .to_string()
                };
                if verb != "any" && !METHODS.contains(&verb.as_str()) {
                    continue;
                }
                let handler = match handler_rx.captures(&inner) {
                    Some(caps) => match caps.get(1) {
                        Some(m) => m.as_str().to_string(),
                        None => "?".to_string(),
                    },
                    None => "?".to_string(),
                };
                let verbs: Vec<String> = if verb == "any" {
                    ANY_VERBS.iter().map(|v| v.to_string()).collect()
                } else {
                    vec![verb.to_uppercase()]
                };
                for method in verbs {
                    out.push(RouteRegistration {
                        method,
                        path: route_path.clone(),
                        handler: handler.clone(),
                        source: rel.clone(),
                        line: line_of(&text, index),
                    });
                }
            }
        }
    }
    out
}

static ROUTES: OnceLock<Vec<RouteRegistration>> = OnceLock::new();

pub fn route_registrations() -> &'static Vec<RouteRegistration> {
    ROUTES.get_or_init(|| {
        let consts = read_consts();
        compute_route_registrations(&consts)
    })
}

pub fn parse_inventory(files: &[String]) -> Vec<InventoryEntry> {
    let field_rx = match regex(r#"\b(method|path|summary)\s*:\s*"([^"]*)""#) {
        Some(rx) => rx,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for rel in files {
        let text = read(rel);
        let mut position = 0usize;
        loop {
            let index = match text
                .get(position..)
                .and_then(|tail| tail.find("ApiEndpoint"))
            {
                Some(at) => position + at,
                None => break,
            };
            let brace = match text.get(index..).and_then(|tail| tail.find('{')) {
                Some(at) => index + at,
                None => break,
            };
            let mut depth = 0i32;
            let mut in_string = false;
            let mut escaped = false;
            let mut end = brace;
            for (offset, ch) in text.get(brace..).unwrap_or("").char_indices() {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        in_string = false;
                    }
                    continue;
                }
                if ch == '"' {
                    in_string = true;
                } else if ch == '{' {
                    depth += 1;
                } else if ch == '}' {
                    depth -= 1;
                    if depth == 0 {
                        end = brace + offset + 1;
                        break;
                    }
                }
            }
            let block = text.get(brace..end).unwrap_or("");
            let mut fields: HashMap<String, String> = HashMap::new();
            for caps in field_rx.captures_iter(block) {
                let key = match caps.get(1) {
                    Some(m) => m.as_str().to_string(),
                    None => continue,
                };
                let value = match caps.get(2) {
                    Some(m) => m.as_str().to_string(),
                    None => continue,
                };
                fields.insert(key, value);
            }
            if end <= index {
                break;
            }
            position = end;
            if let (Some(method), Some(path)) = (fields.get("method"), fields.get("path")) {
                out.push(InventoryEntry {
                    method: method.clone(),
                    path: path.clone(),
                    summary: fields.get("summary").cloned().unwrap_or_default(),
                    source: rel.clone(),
                    line: line_of(&text, index),
                });
            }
        }
    }
    out
}

static INVENTORY: OnceLock<Vec<InventoryEntry>> = OnceLock::new();
static CURATED: OnceLock<Vec<InventoryEntry>> = OnceLock::new();

pub fn inventory() -> &'static Vec<InventoryEntry> {
    INVENTORY.get_or_init(|| parse_inventory(&inventory_files()))
}

pub fn curated_inventory() -> &'static Vec<InventoryEntry> {
    CURATED.get_or_init(|| parse_inventory(&curated_catalog_files()))
}
fn ident_len(chars: &[char], start: usize) -> Option<usize> {
    let first = match chars.get(start) {
        Some(ch) => *ch,
        None => return None,
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let mut len = 1usize;
    while let Some(ch) = chars.get(start + len) {
        if ch.is_ascii_alphanumeric() || *ch == '_' {
            len += 1;
        } else {
            break;
        }
    }
    Some(len)
}
pub fn canonical(route_path: &str) -> String {
    let chars: Vec<char> = route_path.chars().collect();
    let mut out = String::new();
    let mut index = 0usize;
    while index < chars.len() {
        let current = match chars.get(index) {
            Some(ch) => *ch,
            None => break,
        };
        if current == ':' {
            if let Some(len) = ident_len(&chars, index + 1) {
                if let Some(segment) = chars.get(index + 1..index + 1 + len) {
                    out.push('{');
                    out.extend(segment.iter().copied());
                    out.push('}');
                }
                index += 1 + len;
                continue;
            }
        } else if current == '{' {
            if let Some(len) = ident_len(&chars, index + 1) {
                if chars.get(index + 1 + len) == Some(&'}') {
                    if let Some(segment) = chars.get(index + 1..index + 1 + len) {
                        out.push('{');
                        out.extend(segment.iter().copied());
                        out.push('}');
                    }
                    index += 1 + len + 1;
                    continue;
                }
            }
        } else if current == '*' {
            if let Some(len) = ident_len(&chars, index + 1) {
                if let Some(segment) = chars.get(index + 1..index + 1 + len) {
                    out.push('{');
                    out.extend(segment.iter().copied());
                    out.push('}');
                }
                index += 1 + len;
                continue;
            }
        }
        out.push(current);
        index += 1;
    }
    out
}
pub fn param_style(route_path: &str) -> String {
    let chars: Vec<char> = route_path.chars().collect();
    let mut styles: Vec<&'static str> = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let current = match chars.get(index) {
            Some(ch) => *ch,
            None => break,
        };
        if current == ':' {
            if let Some(len) = ident_len(&chars, index + 1) {
                styles.push(":");
                index += 1 + len;
                continue;
            }
        } else if current == '{' {
            if let Some(len) = ident_len(&chars, index + 1) {
                if chars.get(index + 1 + len) == Some(&'}') {
                    styles.push("{}");
                    index += 1 + len + 1;
                    continue;
                }
            }
        } else if current == '*' {
            if let Some(len) = ident_len(&chars, index + 1) {
                styles.push("*");
                index += 1 + len;
                continue;
            }
        }
        index += 1;
    }
    styles.join(",")
}
fn compute_declared_gaps() -> Vec<Gap> {
    let text = read(CATALOG_MOD);
    let marker = "NOT_IMPLEMENTED_ENDPOINTS: &[(&str, &str, &str)]";
    let marker_at = match text.find(marker) {
        Some(at) => at,
        None => {
            assert!(false, "declared gap constant missing from api_catalog/mod.rs");
            return Vec::new();
        }
    };
    let bracket = match text.get(marker_at..).and_then(|tail| tail.find('[')) {
        Some(at) => marker_at + at,
        None => return Vec::new(),
    };
    let end = match text.get(bracket..).and_then(|tail| tail.find("];")) {
        Some(at) => bracket + at,
        None => return Vec::new(),
    };
    let block = match text.get(bracket..end + 1) {
        Some(value) => value,
        None => return Vec::new(),
    };
    let string_rx = match regex(r#""([^"]*)""#) {
        Some(rx) => rx,
        None => return Vec::new(),
    };
    let mut values: Vec<(String, usize)> = Vec::new();
    for caps in string_rx.captures_iter(block) {
        let value = match caps.get(1) {
            Some(found) => found.as_str().to_string(),
            None => continue,
        };
        let start = match caps.get(0) {
            Some(found) => found.start(),
            None => continue,
        };
        values.push((value, line_of(&text, bracket + start)));
    }
    assert_eq!(values.len() % 3, 0, "declared gaps are method/path/owner triples");
    let mut gaps = Vec::new();
    let mut index = 0usize;
    while index + 2 < values.len() {
        gaps.push(Gap {
            method: values[index].0.clone(),
            path: values[index + 1].0.clone(),
            owner: values[index + 2].0.clone(),
            line: values[index + 1].1,
        });
        index += 3;
    }
    gaps
}
static GAPS: OnceLock<Vec<Gap>> = OnceLock::new();
pub fn declared_gaps() -> &'static Vec<Gap> {
    GAPS.get_or_init(compute_declared_gaps)
}
