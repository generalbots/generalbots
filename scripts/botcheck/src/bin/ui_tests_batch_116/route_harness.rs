//! Port of botui/ui/suite/tests/webtest-route-contract/00_harness.js.

use super::support::repo_root;
use regex::Regex;
use std::fs;
use std::path::Path;

pub const CATALOG_MOD: &str = "botserver/src/core/bot/api_catalog/mod.rs";
pub const FIND_API: &str = "botserver/src/core/bot/api_catalog/find_api_entries.rs";
pub const CI_WORKFLOW: &str = ".github/workflows/ci.yml";
pub const ROUTE_ROOTS: &[&str] = &["botserver/src", "botserver/crates"];
pub const INVENTORY_ROOT: &str = "botserver/src/core/bot";
pub const METHODS: &[&str] = &["get", "post", "put", "patch", "delete", "options", "head"];
pub const ANY_VERBS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];

pub use super::route_parser::{
    canonical, curated_inventory, declared_gaps, inventory, param_style, parse_inventory,
    route_registrations,
};

#[derive(Clone, Debug)]
pub struct RouteRegistration {
    pub method: String,
    pub path: String,
    pub handler: String,
    pub source: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct InventoryEntry {
    pub method: String,
    pub path: String,
    pub summary: String,
    pub source: String,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Gap {
    pub method: String,
    pub path: String,
    pub owner: String,
    pub line: usize,
}

pub fn regex(pattern: &str) -> Option<Regex> {
    match Regex::new(pattern) {
        Ok(rx) => Some(rx),
        Err(error) => {
            assert!(false, "bad scanner regex /{pattern}/: {error}");
            None
        }
    }
}

fn visit(dir: &Path, prefix: &str, suffix: &str, out: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    for name in names {
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let path = dir.join(&name);
        if path.is_dir() {
            if matches!(
                name.as_str(),
                "target" | "node_modules" | "vendor" | ".git"
            ) {
                continue;
            }
            visit(&path, &rel, suffix, out);
        } else if path.is_file() && (suffix.is_empty() || name.ends_with(suffix)) {
            out.push(rel);
        }
    }
}

pub fn walk(rel_root: &str, suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let abs_root = repo_root().join(rel_root);
    visit(&abs_root, rel_root, suffix, &mut out);
    out.sort();
    out
}

pub fn rust_files() -> Vec<String> {
    let mut all = Vec::new();
    for root in ROUTE_ROOTS {
        all.extend(walk(root, ".rs"));
    }
    all.sort();
    all
}

pub fn inventory_files() -> Vec<String> {
    let name_rx = regex(r"^endpoint_inventory[^/]*\.rs$");
    let nested_rx = regex(r"/endpoint_inventory_[^/]+/.*\.rs$");
    let mut out = Vec::new();
    for rel in walk(INVENTORY_ROOT, ".rs") {
        if rel.contains("/endpoint_inventory/") {
            continue;
        }
        let name = rel.rsplit('/').next().unwrap_or(rel.as_str());
        let name_hit = match &name_rx {
            Some(rx) => rx.is_match(name),
            None => false,
        };
        let nested_hit = match &nested_rx {
            Some(rx) => rx.is_match(&rel),
            None => false,
        };
        if name_hit || nested_hit {
            out.push(rel);
        }
    }
    out
}

pub fn curated_catalog_files() -> Vec<String> {
    walk(
        "botserver/src/core/bot/api_catalog/commands_list/endpoints",
        ".rs",
    )
}

pub fn line_of(text: &str, index: usize) -> usize {
    let upto = match text.get(..index) {
        Some(value) => value,
        None => text,
    };
    upto.matches('\n').count() + 1
}

pub fn paren_block(text: &str, start: usize) -> (String, usize) {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let tail = match text.get(start..) {
        Some(value) => value,
        None => return (String::new(), text.len()),
    };
    let inner_start = start + 1;
    for (offset, ch) in tail.char_indices() {
        let index = start + offset;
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
        } else if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                let body = match text.get(inner_start..index) {
                    Some(value) => value.to_string(),
                    None => String::new(),
                };
                return (body, index + 1);
            }
        }
    }
    let body = match text.get(inner_start..) {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    (body, text.len())
}

pub fn top_level_comma(body: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in body.char_indices() {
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
        } else if matches!(ch, '(' | '[' | '{') {
            depth += 1;
        } else if matches!(ch, ')' | ']' | '}') {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            return Some(index);
        }
    }
    None
}
