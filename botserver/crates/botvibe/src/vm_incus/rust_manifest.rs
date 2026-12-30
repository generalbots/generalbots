//! Minimal Cargo.toml reader for Rust target resolution (#4521).
//!
//! Parses only the manifest fields Vibe needs (`[package]`, `[workspace]`
//! members/default-members/exclude and `[[bin]]`) without adding a TOML
//! dependency, so `web_entry.rs` can be included standalone by botcheck.

use serde_json::Value;

#[derive(Debug, Default, Clone)]
pub(crate) struct BinDecl {
    pub(crate) name: Option<String>,
    pub(crate) path: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub(crate) struct ParsedManifest {
    pub(crate) has_package: bool,
    pub(crate) package_name: Option<String>,
    pub(crate) has_workspace: bool,
    pub(crate) workspace_members: Vec<String>,
    pub(crate) workspace_default_members: Vec<String>,
    pub(crate) workspace_exclude: Vec<String>,
    pub(crate) bins: Vec<BinDecl>,
}

pub(crate) fn manifest_path_for_dir(dir: &str) -> String {
    if dir == "." || dir.is_empty() {
        "Cargo.toml".to_string()
    } else {
        format!("{dir}/Cargo.toml")
    }
}

pub(crate) fn manifest_dir(path: &str) -> String {
    if path == "Cargo.toml" {
        ".".to_string()
    } else {
        path.strip_suffix("/Cargo.toml").unwrap_or(path).to_string()
    }
}

pub(crate) fn manifest_text(files: &[Value], path: &str) -> Option<String> {
    let file = files
        .iter()
        .find(|file| file.get("path").and_then(|v| v.as_str()) == Some(path))?;
    let content = file.get("content")?;
    if let Some(text) = content.as_str() {
        return Some(text.to_string());
    }
    let array = content.as_array()?;
    let bytes: Vec<u8> = array
        .iter()
        .filter_map(|v| {
            v.as_u64()
                .filter(|n| *n <= u8::MAX as u64)
                .map(|n| n as u8)
        })
        .collect();
    String::from_utf8(bytes).ok()
}

fn strip_comments(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' && q == '"' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            out.push(ch);
        } else if ch == '#' {
            while let Some(&next) = chars.peek() {
                if next == '\n' {
                    break;
                }
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn bracket_depth(text: &str) -> i32 {
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' && q == '"' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '[' {
            depth += 1;
        } else if ch == ']' {
            depth -= 1;
        }
    }
    depth
}

fn statements(text: &str) -> Vec<String> {
    let cleaned = strip_comments(text);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    for line in cleaned.lines() {
        let trimmed = line.trim();
        if depth == 0 && trimmed.is_empty() {
            continue;
        }
        if depth == 0 && trimmed.starts_with('[') {
            out.push(trimmed.to_string());
            continue;
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(trimmed);
        depth = bracket_depth(&current);
        if depth <= 0 {
            if !current.trim().is_empty() {
                out.push(current.trim().to_string());
            }
            current.clear();
            depth = 0;
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

pub(crate) fn parse_manifest(text: &str) -> ParsedManifest {
    let mut parsed = ParsedManifest::default();
    let mut section = String::new();
    let mut current_bin: Option<usize> = None;
    for statement in statements(text) {
        let trimmed = statement.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let name = if trimmed.starts_with("[[") && trimmed.ends_with("]]") {
                trimmed[2..trimmed.len() - 2].trim()
            } else {
                trimmed[1..trimmed.len() - 1].trim()
            };
            if name == "bin" {
                parsed.bins.push(BinDecl::default());
                current_bin = Some(parsed.bins.len() - 1);
                section = "bin".to_string();
            } else {
                section = name.to_string();
                current_bin = None;
            }
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match section.as_str() {
            "package" => {
                parsed.has_package = true;
                if key == "name" {
                    if let Some(name) = parse_string_value(value) {
                        parsed.package_name = Some(name);
                    }
                }
            }
            "workspace" => {
                parsed.has_workspace = true;
                match key {
                    "members" => parsed.workspace_members = parse_array_values(value),
                    "default-members" => {
                        parsed.workspace_default_members = parse_array_values(value)
                    }
                    "exclude" => parsed.workspace_exclude = parse_array_values(value),
                    _ => {}
                }
            }
            "bin" => {
                if let Some(index) = current_bin {
                    if key == "name" {
                        parsed.bins[index].name = parse_string_value(value);
                    } else if key == "path" {
                        parsed.bins[index].path = parse_string_value(value);
                    }
                }
            }
            _ => {}
        }
    }
    parsed
}

fn parse_string_value(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let mut chars = raw.chars();
    let quote = chars.next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in chars {
        if quote == '"' && escaped {
            match ch {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                other => out.push(other),
            }
            escaped = false;
            continue;
        }
        if quote == '"' && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == quote {
            return Some(out);
        }
        out.push(ch);
    }
    None
}

fn parse_array_values(raw: &str) -> Vec<String> {
    let Some(start) = raw.find('[') else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut current = String::new();
    for ch in raw[start + 1..].chars() {
        if let Some(q) = quote {
            if escaped {
                match ch {
                    'n' => current.push('\n'),
                    't' => current.push('\t'),
                    'r' => current.push('\r'),
                    '\\' => current.push('\\'),
                    '"' => current.push('"'),
                    other => current.push(other),
                }
                escaped = false;
            } else if ch == '\\' && q == '"' {
                escaped = true;
            } else if ch == q {
                out.push(current.clone());
                current.clear();
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            current.clear();
        } else if ch == ']' {
            break;
        }
    }
    out
}

pub(crate) fn glob_match(pattern: &str, value: &str) -> bool {
    let pattern = pattern.trim().trim_start_matches("./").trim_end_matches('/');
    let pattern = if pattern.is_empty() { "." } else { pattern };
    let value = value.trim().trim_start_matches("./").trim_end_matches('/');
    let parts: Vec<_> = value.split('/').collect();
    // reachable[i] means the pattern so far matches i complete path segments.
    // Only a standalone ** can cross separators, including zero directories.
    let mut reachable = vec![false; parts.len() + 1];
    reachable[0] = true;
    for segment in pattern.split('/') {
        if segment == "**" {
            for i in 1..=parts.len() {
                reachable[i] |= reachable[i - 1];
            }
        } else {
            for i in (1..=parts.len()).rev() {
                reachable[i] = reachable[i - 1] && wildcard_segment(segment, parts[i - 1]);
            }
            reachable[0] = false;
        }
    }
    reachable[parts.len()]
}

fn wildcard_segment(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let v: Vec<char> = value.chars().collect();
    fn go(p: &[char], v: &[char]) -> bool {
        match (p.first().copied(), v.first().copied()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], v) || (!v.is_empty() && go(p, &v[1..])),
            (Some(pc), Some(vc)) if pc == vc => go(&p[1..], &v[1..]),
            _ => false,
        }
    }
    go(&p, &v)
}

#[cfg(test)]
mod glob_tests {
    use super::glob_match;

    #[test]
    fn recursive_segment_matches_zero_or_many_directories() {
        assert!(glob_match("crates/**/server", "crates/server"));
        assert!(glob_match("crates/**/server", "crates/apps/api/server"));
        assert!(!glob_match("crates/*/server", "crates/apps/api/server"));
        assert!(!glob_match("crates/**/server", "crates/apps/api/client"));
        assert!(!glob_match("crates/**/server", "other/apps/server"));
    }
}
