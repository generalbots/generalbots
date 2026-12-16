//! Static audit of the office chat-verb bindings (#2448).
//!
//! Offline audit of every `bind(...)` in office_endpoints.rs: UNIQUE (no
//! duplicate verb/signature), REAL (verb in curated cmd() catalog), BACKED
//! ((method,path) in endpoint inventory), PARAMS (each curated cmd() param is a
//! typed request field, a rename/default key, or an untyped Json<Value> route;
//! otherwise FAIL/[GAP]). Paths are normalised; 3 documented aliases are
//! allowlisted, any NEW duplicate pair fails (`--verbose` lists them).
//! Exit 0 only on a clean audit.

use regex::{Regex, RegexBuilder};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const REL_BINDINGS: &str =
    "botserver/src/apps/commands/verb_endpoints/table/office_endpoints.rs";
const REL_CATALOG: &str = "botserver/src/apps/commands";
const REL_INVENTORY: &str = "botserver/src/core/bot";
const REL_CRATES: &str = "botserver/crates";
const SKIP_CATALOG_FILES: [&str; 1] = ["app_command.rs"];
const SKIP_NAME_PARTS: [&str; 1] = ["tests"];

#[derive(Debug)]
struct Bind {
    index: usize,
    line: usize,
    verb: String,
    method: String,
    path: String,
    renames: Vec<(String, String)>,
    defaults: Vec<(String, String)>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn intentional_alias(pair: &(String, String)) -> Option<&'static [&'static str]> {
    match (pair.0.as_str(), pair.1.as_str()) {
        ("POST", "api/docs/save") => Some(&["docs.update", "docs.save"]),
        ("POST", "api/sheet/cells") => Some(&["sheet.cells.set", "sheet.merge"]),
        ("POST", "api/slides/element/add") => {
            Some(&["slides.element.add", "slides.media.add"])
        }
        _ => None,
    }
}

fn py_repr(value: &str) -> String {
    let use_double = value.contains('\'') && !value.contains('"');
    let quote = if use_double { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

fn line_at(text: &str, offset: usize) -> usize {
    text.as_bytes()
        .get(..offset)
        .map_or(0, |bytes| bytes.iter().filter(|&&b| b == b'\n').count())
        + 1
}

fn after_string(text: &str, i: usize) -> Result<usize, String> {
    let bytes = text.as_bytes();
    let mut j = i + 1;
    while j < bytes.len() {
        if bytes[j] == b'\\' {
            j += 2;
            continue;
        }
        if bytes[j] == b'"' {
            return Ok(j + 1);
        }
        j += 1;
    }
    Err(format!("unterminated string literal at offset {i}"))
}

fn mask_comments(text: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut out = bytes.to_vec();
    let mut i = 0usize;
    let n = bytes.len();
    while i < n {
        let ch = bytes[i];
        if ch == b'"' {
            i = after_string(text, i)?;
            continue;
        }
        if bytes[i..].starts_with(b"//") {
            while i < n && bytes[i] != b'\n' {
                out[i] = b' ';
                i += 1;
            }
            continue;
        }
        if bytes[i..].starts_with(b"/*") {
            let mut depth = 1usize;
            out[i] = b' ';
            out[i + 1] = b' ';
            i += 2;
            while i < n && depth > 0 {
                if bytes[i..].starts_with(b"/*") {
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                    depth += 1;
                } else if bytes[i..].starts_with(b"*/") {
                    out[i] = b' ';
                    out[i + 1] = b' ';
                    i += 2;
                    depth -= 1;
                } else {
                    if bytes[i] != b'\n' {
                        out[i] = b' ';
                    }
                    i += 1;
                }
            }
            if depth > 0 {
                return Err("unterminated block comment".to_string());
            }
            continue;
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|e| e.to_string())
}

fn balanced_blocks(masked: &str, pattern: &Regex) -> Result<Vec<(usize, String)>, String> {
    let bytes = masked.as_bytes();
    let mut blocks = Vec::new();
    for matched in pattern.find_iter(masked) {
        let start = matched.end().saturating_sub(1);
        let opener = *bytes
            .get(start)
            .ok_or_else(|| format!("unbalanced '(' at offset {start}"))?;
        let closer = if opener == b'(' { b')' } else { b'}' };
        let mut depth = 0usize;
        let mut j = start;
        let mut end: Option<usize> = None;
        while j < bytes.len() {
            let ch = bytes[j];
            if ch == b'"' {
                j = after_string(masked, j)?;
                continue;
            }
            if ch == opener {
                depth += 1;
            } else if ch == closer {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    end = Some(j + 1);
                    break;
                }
            }
            j += 1;
        }
        let Some(end) = end else {
            return Err(format!(
                "unbalanced '{}{}' at offset {start}",
                opener as char, closer as char
            ));
        };
        let block = masked
            .get(matched.start()..end)
            .ok_or_else(|| format!("invalid slice at offset {}", matched.start()))?;
        blocks.push((matched.start(), block.to_string()));
    }
    Ok(blocks)
}

fn unescape(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            out.push(match next {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '"' => '"',
                '\\' => '\\',
                '\'' => '\'',
                other => other,
            });
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn string_arg(arg: &str) -> Result<String, String> {
    let value = arg.trim();
    if value.chars().count() < 2 || !value.starts_with('"') || !value.ends_with('"') {
        return Err(format!("expected string literal, got {}", py_repr(arg)));
    }
    let end = value.len().saturating_sub(1);
    match value.get(1..end) {
        Some(inner) => Ok(unescape(inner)),
        None => Err(format!("expected string literal, got {}", py_repr(arg))),
    }
}

fn split_args(body: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut instr = false;
    let mut esc = false;
    let mut cur = String::new();
    for ch in body.chars() {
        if instr {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                instr = false;
            }
            continue;
        }
        if ch == '"' {
            instr = true;
            cur.push(ch);
        } else if ch == '(' || ch == '[' || ch == '{' {
            depth += 1;
            cur.push(ch);
        } else if ch == ')' || ch == ']' || ch == '}' {
            depth -= 1;
            cur.push(ch);
        } else if ch == ',' && depth == 0 {
            parts.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    parts
}

fn pairs_arg(arg: &str) -> Result<Vec<(String, String)>, String> {
    let pair_re = Regex::new(r#"\(\s*"([^"]*)"\s*,\s*"([^"]*)"\s*\)"#)
        .map_err(|e| e.to_string())?;
    let raw = arg.trim();
    let value = match raw.strip_prefix('&') {
        Some(rest) => rest.trim(),
        None => raw,
    };
    if !(value.starts_with('[') && value.ends_with(']')) {
        return Err(format!("expected a slice literal, got {}", py_repr(arg)));
    }
    let end = value.len().saturating_sub(1);
    let inner = value
        .get(1..end)
        .ok_or_else(|| format!("expected a slice literal, got {}", py_repr(arg)))?;
    let mut pairs = Vec::new();
    for caps in pair_re.captures_iter(inner) {
        let a = caps.get(1).map_or("", |m| m.as_str());
        let b = caps.get(2).map_or("", |m| m.as_str());
        pairs.push((unescape(a), unescape(b)));
    }
    let without_pairs = pair_re.replace_all(inner, "");
    let residue: String = without_pairs
        .chars()
        .filter(|ch| *ch != ',' && !ch.is_whitespace())
        .collect();
    if !residue.is_empty() {
        return Err(format!(
            "unparsed content in slice {}: {}",
            py_repr(arg),
            py_repr(&residue)
        ));
    }
    Ok(pairs)
}

fn robust_pairs(arg: &str) -> Result<Vec<(String, String)>, String> {
    let raw = arg.trim().trim_start_matches('&').trim();
    if !(raw.starts_with('[') && raw.ends_with(']')) {
        return Err(format!(
            "expected a slice, got {}",
            py_repr(&truncate_chars(arg, 80))
        ));
    }
    let end = raw.len().saturating_sub(1);
    let inner = raw
        .get(1..end)
        .ok_or_else(|| format!("expected a slice, got {}", py_repr(&truncate_chars(arg, 80))))?;
    let mut out = Vec::new();
    for item in split_args(inner) {
        let stripped = item.trim();
        let inner_slice = match stripped.chars().count() {
            0 | 1 => String::new(),
            _ => {
                let start = stripped
                    .char_indices()
                    .nth(1)
                    .map_or(stripped.len(), |(idx, _)| idx);
                let last = stripped
                    .char_indices()
                    .next_back()
                    .map_or(stripped.len(), |(idx, _)| idx);
                if start <= last {
                    stripped.get(start..last).map_or_else(String::new, |s| s.to_string())
                } else {
                    String::new()
                }
            }
        };
        let parts = split_args(&inner_slice);
        if parts.len() < 2 {
            return Err("list index out of range".to_string());
        }
        let a = string_arg(&parts[0])?;
        let b = string_arg(&parts[1])?;
        out.push((a, b));
    }
    Ok(out)
}

fn read_masked(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    mask_comments(&text)
}

fn parse_binds(masked: &str) -> Result<Vec<Bind>, String> {
    let bind_re = Regex::new(r"\bbind\s*\(").map_err(|e| e.to_string())?;
    let mut binds = Vec::new();
    for (index, (offset, block)) in balanced_blocks(masked, &bind_re)?.iter().enumerate() {
        let line = line_at(masked, *offset);
        let open = block
            .find('(')
            .ok_or_else(|| format!("bind at line {line} has no '('"))?;
        let end = block.len().saturating_sub(1);
        let body = block
            .get(open + 1..end)
            .ok_or_else(|| format!("bind at line {line} has unbalanced body"))?;
        let args = split_args(body);
        if args.len() != 5 {
            return Err(format!(
                "bind at line {} has {} args, expected 5: {}",
                line,
                args.len(),
                py_repr(&truncate_chars(body, 120))
            ));
        }
        binds.push(Bind {
            index,
            line,
            verb: string_arg(&args[0])?,
            method: string_arg(&args[1])?,
            path: string_arg(&args[2])?,
            renames: pairs_arg(&args[3])?,
            defaults: pairs_arg(&args[4])?,
        });
    }
    Ok(binds)
}

fn collect_rs(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, files)?;
        } else if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
    Ok(())
}

fn catalog_file_skipped(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map_or("", |name| name);
    if SKIP_CATALOG_FILES.contains(&name) {
        return true;
    }
    SKIP_NAME_PARTS.iter().any(|part| name.contains(part))
}

fn parse_catalog(catalog_dir: &Path) -> Result<HashSet<String>, String> {
    let cmd_re = Regex::new(r#"\bcmd\(\s*"[^"]*"\s*,\s*"([^"]+)""#)
        .map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    collect_rs(catalog_dir, &mut files)?;
    files.sort();
    let mut names = HashSet::new();
    for path in files {
        if catalog_file_skipped(&path) {
            continue;
        }
        let masked = read_masked(&path)?;
        for caps in cmd_re.captures_iter(&masked) {
            if let Some(verb) = caps.get(1) {
                names.insert(verb.as_str().to_string());
            }
        }
    }
    Ok(names)
}

fn parse_inventory(inventory_dir: &Path) -> Result<HashSet<(String, String)>, String> {
    let method_re = Regex::new(r#"\bmethod\s*:\s*"([^"]+)""#).map_err(|e| e.to_string())?;
    let path_re = Regex::new(r#"\bpath\s*:\s*"([^"]+)""#).map_err(|e| e.to_string())?;
    let endpoint_re = Regex::new(r"\bApiEndpoint\s*\{").map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    collect_rs(inventory_dir, &mut files)?;
    files.sort();
    let mut routes = HashSet::new();
    for path in files {
        let rel = path
            .strip_prefix(inventory_dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map_or("", |name| name);
        if !rel.contains("endpoint_inventory")
            || SKIP_NAME_PARTS.iter().any(|part| name.contains(part))
        {
            continue;
        }
        let masked = read_masked(&path)?;
        for (offset, block) in balanced_blocks(&masked, &endpoint_re)? {
            let line = line_at(&masked, offset);
            let method = method_re
                .captures(&block)
                .and_then(|caps| caps.get(1))
                .map(|m| m.as_str().to_string());
            let route = path_re
                .captures(&block)
                .and_then(|caps| caps.get(1))
                .map(|m| m.as_str().to_string());
            let (Some(method), Some(route)) = (method, route) else {
                return Err(format!("{name}:{line}: ApiEndpoint lacks method/path"));
            };
            routes.insert((method, route.trim_start_matches('/').to_string()));
        }
    }
    Ok(routes)
}

fn parse_catalog_params(catalog_dir: &Path) -> Result<HashMap<String, Vec<String>>, String> {
    let cmd_block_re = Regex::new(r"\bcmd\s*\(").map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    collect_rs(catalog_dir, &mut files)?;
    files.sort();
    let mut result: HashMap<String, Vec<String>> = HashMap::new();
    for path in files {
        if catalog_file_skipped(&path) {
            continue;
        }
        let masked = read_masked(&path)?;
        for (offset, block) in balanced_blocks(&masked, &cmd_block_re)? {
            let line = line_at(&masked, offset);
            let open = block
                .find('(')
                .ok_or_else(|| format!("{}:{line}: cmd() has no '('", path.display()))?;
            let end = block.len().saturating_sub(1);
            let body = block
                .get(open + 1..end)
                .ok_or_else(|| format!("{}:{line}: cmd() has unbalanced body", path.display()))?;
            let args = split_args(body);
            if args.len() != 7 {
                return Err(format!(
                    "{}:{line}: cmd() has {} args, expected 7",
                    path.display(),
                    args.len()
                ));
            }
            let parsed = (|| -> Result<(String, Vec<String>), String> {
                let verb = string_arg(&args[1])?;
                let params = robust_pairs(&args[4])?
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect();
                Ok((verb, params))
            })();
            match parsed {
                Ok((verb, params)) => {
                    result.insert(verb, params);
                }
                Err(error) => {
                    return Err(format!(
                        "{}:{line}: cmd() params: {error}",
                        path.display()
                    ));
                }
            }
        }
    }
    Ok(result)
}

fn parse_request_fields(crates_dir: &Path) -> Result<HashMap<String, HashSet<String>>, String> {
    let struct_re = Regex::new(r"\bstruct\s+(\w+)\s*\{([^{}]*)\}")
        .map_err(|e| e.to_string())?;
    let fn_re = Regex::new(
        r"\b(?:pub\s+)?async\s+fn\s+(\w+)\s*(?:<[^>{}]*>)?\s*\(((?:[^()]|\([^()]*\))*)\)",
    )
    .map_err(|e| e.to_string())?;
    let field_re = RegexBuilder::new(r"^\s*pub\s+(\w+)\s*:")
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())?;
    let req_type_re = Regex::new(r"(?:Json|Query|Form)<(?:\w+::)*(\w+)\s*>")
        .map_err(|e| e.to_string())?;
    let untyped_re = Regex::new(
        r"Json\s*\(\s*\w+\s*\)\s*:\s*Json\s*<\s*(?:serde_json::)?Value\s*>",
    )
    .map_err(|e| e.to_string())?;
    let route_re = Regex::new(r"\.route\s*\(").map_err(|e| e.to_string())?;
    let handler_re = Regex::new(
        r"\b(?:get|post|put|delete|patch|\w+::\w+)\s*\(\s*(\w+)(?:::<[^>]*>)?\s*\)",
    )
    .map_err(|e| e.to_string())?;
    let route_str_re = Regex::new(r#""([^"]+)""#).map_err(|e| e.to_string())?;

    let mut structs: HashMap<String, HashSet<String>> = HashMap::new();
    let mut handlers: HashMap<String, HashSet<String>> = HashMap::new();
    let mut routes: HashMap<String, HashSet<String>> = HashMap::new();

    let mut files = Vec::new();
    collect_rs(crates_dir, &mut files)?;
    files.sort();
    for path in files {
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let clean = text
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("//") {
                    ""
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        for caps in struct_re.captures_iter(&clean) {
            let Some(name) = caps.get(1) else { continue };
            let Some(body) = caps.get(2) else { continue };
            let entry = structs
                .entry(name.as_str().to_string())
                .or_default();
            for field in field_re.captures_iter(body.as_str()) {
                if let Some(field_name) = field.get(1) {
                    entry.insert(field_name.as_str().to_string());
                }
            }
        }
        for caps in fn_re.captures_iter(&text) {
            let Some(name) = caps.get(1) else { continue };
            let Some(sig) = caps.get(2) else { continue };
            let entry = handlers
                .entry(name.as_str().to_string())
                .or_default();
            if untyped_re.is_match(sig.as_str()) {
                entry.insert("*".to_string());
            }
            for req in req_type_re.captures_iter(sig.as_str()) {
                if let Some(ty) = req.get(1) {
                    let ty = ty.as_str();
                    if ty.ends_with("Request") || ty.ends_with("Query") {
                        entry.insert(ty.to_string());
                    }
                }
            }
        }
        let blocks = match balanced_blocks(&text, &route_re) {
            Ok(blocks) => blocks,
            Err(_) => continue,
        };
        for (_, block) in blocks {
            let Some(route) = route_str_re
                .captures(&block)
                .and_then(|caps| caps.get(1))
            else {
                continue;
            };
            let entry = routes.entry(route.as_str().to_string()).or_default();
            for handler in handler_re.captures_iter(&block) {
                if let Some(handler_name) = handler.get(1) {
                    entry.insert(handler_name.as_str().to_string());
                }
            }
        }
    }

    let mut result = HashMap::new();
    for (route, names) in routes {
        let mut has_star = false;
        let mut fields = HashSet::new();
        for name in &names {
            if let Some(handler_types) = handlers.get(name) {
                for handler_type in handler_types {
                    if handler_type.as_str() == "*" {
                        has_star = true;
                    } else if let Some(struct_fields) = structs.get(handler_type) {
                        for field in struct_fields {
                            fields.insert(field.clone());
                        }
                    }
                }
            }
        }
        if has_star {
            let mut wildcard = HashSet::new();
            wildcard.insert("*".to_string());
            result.insert(route, wildcard);
        } else {
            result.insert(route, fields);
        }
    }
    Ok(result)
}

fn norm(path: &str) -> String {
    path.trim_start_matches('/').to_string()
}

fn audit(
    bindings_path: &Path,
    catalog_dir: &Path,
    inventory_dir: &Path,
    crates_dir: &Path,
    verbose: bool,
) -> i32 {
    if !bindings_path.is_file() {
        println!(
            "FAIL audit input error: bindings file not found: {}",
            bindings_path.display()
        );
        return 1;
    }
    if !catalog_dir.is_dir() {
        println!(
            "FAIL audit input error: catalog directory not found: {}",
            catalog_dir.display()
        );
        return 1;
    }
    if !inventory_dir.is_dir() {
        println!(
            "FAIL audit input error: inventory directory not found: {}",
            inventory_dir.display()
        );
        return 1;
    }
    let loaded = (|| -> Result<(Vec<Bind>, HashSet<String>, HashSet<(String, String)>), String> {
        let binds = parse_binds(&read_masked(bindings_path)?)?;
        let catalog = parse_catalog(catalog_dir)?;
        let routes = parse_inventory(inventory_dir)?;
        Ok((binds, catalog, routes))
    })();
    let (binds, catalog, routes) = match loaded {
        Ok(value) => value,
        Err(error) => {
            println!("FAIL audit input error: {error}");
            return 1;
        }
    };
    if binds.is_empty() {
        println!("FAIL no bind(...) calls found - audit would be vacuous");
        return 1;
    }

    let mut by_verb: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut by_pair: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for (idx, bind) in binds.iter().enumerate() {
        by_verb.entry(bind.verb.clone()).or_default().push(idx);
        by_pair
            .entry((bind.method.clone(), norm(&bind.path)))
            .or_default()
            .push(idx);
    }

    let mut violations: Vec<String> = Vec::new();
    for (verb, group) in &by_verb {
        if group.len() > 1 {
            let where_list = group
                .iter()
                .map(|&idx| format!("#{}:{}", binds[idx].index, binds[idx].line))
                .collect::<Vec<_>>()
                .join(", ");
            violations.push(format!(
                "FAIL duplicate verb {}: binds {}",
                py_repr(verb),
                where_list
            ));
        }
    }

    let mut aliases: Vec<(String, String)> = Vec::new();
    for (pair, group) in &by_pair {
        if group.len() < 2 {
            continue;
        }
        let verbs: HashSet<&str> = group
            .iter()
            .map(|&idx| binds[idx].verb.as_str())
            .collect();
        let expected = intentional_alias(pair);
        let is_alias = match expected {
            Some(expected) => {
                verbs.len() == expected.len()
                    && expected.iter().all(|verb| verbs.contains(verb))
                    && verbs.len() == group.len()
            }
            None => false,
        };
        if is_alias {
            aliases.push(pair.clone());
            continue;
        }
        let where_list = group
            .iter()
            .map(|&idx| {
                format!(
                    "{} (#{}:{})",
                    binds[idx].verb, binds[idx].index, binds[idx].line
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        violations.push(format!(
            "FAIL duplicate (method,path) {}: {} - not an allowlisted alias",
            py_repr(&format!("{} {}", pair.0, pair.1)),
            where_list
        ));
    }

    for bind in &binds {
        if !catalog.contains(&bind.verb) {
            violations.push(format!(
                "FAIL verb not in curated catalog: {} (#{}:{})",
                py_repr(&bind.verb),
                bind.index,
                bind.line
            ));
        }
        let pair = (bind.method.clone(), norm(&bind.path));
        if !routes.contains(&pair) {
            violations.push(format!(
                "FAIL route not registered: {} {} (#{}:{}, verb {})",
                bind.method,
                bind.path,
                bind.index,
                bind.line,
                py_repr(&bind.verb)
            ));
        }
    }

    let mut params_checked = 0usize;
    let mut binds_with_params = 0usize;
    let mut param_failures = 0usize;
    let parsed_params = (|| -> Result<
        (
            HashMap<String, Vec<String>>,
            HashMap<String, HashSet<String>>,
        ),
        String,
    > {
        let catalog_params = parse_catalog_params(catalog_dir)?;
        let route_fields = parse_request_fields(crates_dir)?;
        Ok((catalog_params, route_fields))
    })();
    match parsed_params {
        Err(error) => {
            println!("[GAP] params: catalog/struct parse failed: {error}");
            violations.push("FAIL params audit incomplete (see [GAP] above)".to_string());
        }
        Ok((catalog_params, route_fields)) => {
            for bind in &binds {
                match catalog_params.get(&bind.verb) {
                    None => {
                        println!(
                            "[GAP] params: no catalog cmd() params for {} ({}:{})",
                            py_repr(&bind.verb),
                            bindings_path.display(),
                            bind.line
                        );
                    }
                    Some(plist) if plist.is_empty() => {}
                    Some(plist) => {
                        binds_with_params += 1;
                        params_checked += plist.len();
                        let fields = route_fields.get(&bind.path);
                        let wildcard = fields.map_or(false, |set| set.contains("*"));
                        for param in plist {
                            let in_renames =
                                bind.renames.iter().any(|(name, _)| name == param);
                            let in_defaults =
                                bind.defaults.iter().any(|(name, _)| name == param);
                            let in_fields = if wildcard {
                                true
                            } else {
                                fields.map_or(false, |set| set.contains(param))
                            };
                            if !(in_renames || in_defaults || in_fields) {
                                param_failures += 1;
                                violations.push(format!(
                                    "FAIL params dropped: verb {} param {} (bind #{}:{}, {} {})",
                                    py_repr(&bind.verb),
                                    py_repr(param),
                                    bind.index,
                                    bind.line,
                                    bind.method,
                                    bind.path
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    let covered_verbs = binds
        .iter()
        .filter(|bind| catalog.contains(&bind.verb))
        .count();
    let covered_routes = binds
        .iter()
        .filter(|bind| routes.contains(&(bind.method.clone(), norm(&bind.path))))
        .count();
    let renames: usize = binds.iter().map(|bind| bind.renames.len()).sum();
    let defaults: usize = binds.iter().map(|bind| bind.defaults.len()).sum();

    println!("=== Office verb binding audit (#2448) ===");
    println!("  bindings file           : {}", bindings_path.display());
    println!("  bind calls              : {}", binds.len());
    println!("  unique verbs            : {}", by_verb.len());
    println!(
        "  unique (method,path)    : {} ({} intentional aliases)",
        by_pair.len(),
        aliases.len()
    );
    println!("  renames / defaults      : {} / {}", renames, defaults);
    println!("  catalog coverage        : {}/{}", covered_verbs, binds.len());
    println!("  route coverage          : {}/{}", covered_routes, binds.len());
    println!(
        "  params checked          : {} ({} binds)",
        params_checked, binds_with_params
    );
    println!("  param failures          : {}", param_failures);
    if verbose {
        for pair in &aliases {
            let mut expected: Vec<&str> = intentional_alias(pair)
                .map_or_else(Vec::new, |values| values.to_vec());
            expected.sort_unstable();
            println!(
                "  alias                   : {} {} -> {}",
                pair.0,
                pair.1,
                expected.join(", ")
            );
        }
    }
    for violation in &violations {
        println!("{violation}");
    }
    println!("RESULT: {}", if violations.is_empty() { "PASS" } else { "FAIL" });
    if violations.is_empty() {
        0
    } else {
        1
    }
}

struct Cli {
    root: PathBuf,
    bindings: Option<PathBuf>,
    catalog: Option<PathBuf>,
    inventory: Option<PathBuf>,
    verbose: bool,
}

enum ParseOutcome {
    Run(Cli),
    Help,
    Error,
}

fn take_option_value(
    args: &[String],
    i: usize,
    inline: Option<&str>,
    flag: &str,
) -> Result<(String, usize), ()> {
    if let Some(value) = inline {
        return Ok((value.to_string(), i + 1));
    }
    match args.get(i + 1) {
        Some(value) if !value.starts_with('-') => Ok((value.clone(), i + 2)),
        _ => {
            eprintln!("error: argument {flag}: expected one argument");
            Err(())
        }
    }
}

fn parse_args(args: &[String]) -> ParseOutcome {
    let mut root = repo_root();
    let mut bindings = None;
    let mut catalog = None;
    let mut inventory = None;
    let mut verbose = false;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "-h" || arg == "--help" {
            return ParseOutcome::Help;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value)),
            _ => (arg.as_str(), None),
        };
        match name {
            "--root" => match take_option_value(args, i, inline, "--root") {
                Ok((value, next)) => {
                    root = PathBuf::from(value);
                    i = next;
                }
                Err(()) => return ParseOutcome::Error,
            },
            "--bindings" => match take_option_value(args, i, inline, "--bindings") {
                Ok((value, next)) => {
                    bindings = Some(PathBuf::from(value));
                    i = next;
                }
                Err(()) => return ParseOutcome::Error,
            },
            "--catalog" => match take_option_value(args, i, inline, "--catalog") {
                Ok((value, next)) => {
                    catalog = Some(PathBuf::from(value));
                    i = next;
                }
                Err(()) => return ParseOutcome::Error,
            },
            "--inventory" => match take_option_value(args, i, inline, "--inventory") {
                Ok((value, next)) => {
                    inventory = Some(PathBuf::from(value));
                    i = next;
                }
                Err(()) => return ParseOutcome::Error,
            },
            "--verbose" => {
                if inline.is_some() {
                    eprintln!("error: argument --verbose: ignored explicit argument");
                    return ParseOutcome::Error;
                }
                verbose = true;
                i += 1;
            }
            other => {
                eprintln!("error: unrecognized arguments: {other}");
                return ParseOutcome::Error;
            }
        }
    }
    ParseOutcome::Run(Cli {
        root,
        bindings,
        catalog,
        inventory,
        verbose,
    })
}

fn run() -> i32 {
    let args: Vec<String> = env::args().skip(1).collect();
    match parse_args(&args) {
        ParseOutcome::Help => {
            println!("usage: check-office-verb-bindings [-h] [--root ROOT] [--bindings BINDINGS] [--catalog CATALOG] [--inventory INVENTORY] [--verbose]");
            println!();
            println!("Static audit of the office chat-verb bindings (#2448).");
            0
        }
        ParseOutcome::Error => 2,
        ParseOutcome::Run(cli) => {
            let bindings = match cli.bindings {
                Some(bindings) => bindings,
                None => cli.root.join(REL_BINDINGS),
            };
            let catalog = match cli.catalog {
                Some(catalog) => catalog,
                None => cli.root.join(REL_CATALOG),
            };
            let inventory = match cli.inventory {
                Some(inventory) => inventory,
                None => cli.root.join(REL_INVENTORY),
            };
            let crates = cli.root.join(REL_CRATES);
            audit(&bindings, &catalog, &inventory, &crates, cli.verbose)
        }
    }
}

fn main() -> ExitCode {
    let code = run();
    match u8::try_from(code) {
        Ok(value) => ExitCode::from(value),
        Err(_) => ExitCode::FAILURE,
    }
}
