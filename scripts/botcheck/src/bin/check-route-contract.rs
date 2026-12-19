//! Port of scripts/check_route_contract.py (#2546), including the status-aware
//! guards from scripts/route_contract_status.py (410 tombstones and 501 handlers).

use regex::{Captures, Regex};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const METHODS: [&str; 7] = ["get", "post", "put", "patch", "delete", "options", "head"];

#[derive(Clone)]
struct Endpoint {
    method: String,
    path: String,
    source: String,
}

#[derive(Clone)]
struct Registration {
    method: String,
    path: String,
    handler: String,
    source: String,
}

fn ident_len(chars: &[char], start: usize) -> Option<usize> {
    let first = *chars.get(start)?;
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

fn canonical(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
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
                    for ch in segment {
                        out.push(*ch);
                    }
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
                        for ch in segment {
                            out.push(*ch);
                        }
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
                    for ch in segment {
                        out.push(*ch);
                    }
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

fn param_style(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    let mut markers: Vec<&'static str> = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let current = match chars.get(index) {
            Some(ch) => *ch,
            None => break,
        };
        if current == ':' {
            if let Some(len) = ident_len(&chars, index + 1) {
                markers.push(":");
                index += 1 + len;
                continue;
            }
        } else if current == '{' {
            if let Some(len) = ident_len(&chars, index + 1) {
                if chars.get(index + 1 + len) == Some(&'}') {
                    markers.push("{}");
                    index += 1 + len + 1;
                    continue;
                }
            }
        } else if current == '*' {
            if let Some(len) = ident_len(&chars, index + 1) {
                markers.push("*");
                index += 1 + len;
                continue;
            }
        }
        index += 1;
    }
    markers.join(",")
}

fn code_slice(text: &str, start: usize, end: usize) -> String {
    if start > end || end > text.len() {
        return String::new();
    }
    match text.get(start..end) {
        Some(slice) => slice.to_string(),
        None => String::new(),
    }
}

fn paren_block(text: &str, start: usize) -> (String, usize) {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let inner_start = start + 1;
    let tail = match text.get(start..) {
        Some(tail) => tail,
        None => return (String::new(), text.len()),
    };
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
                return (code_slice(text, inner_start, index), index + 1);
            }
        }
    }
    (code_slice(text, inner_start, text.len()), text.len())
}

fn top_level_comma(text: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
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
        } else if ch == '(' || ch == '[' || ch == '{' {
            depth += 1;
        } else if ch == ')' || ch == ']' || ch == '}' {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            return Some(index);
        }
    }
    None
}

fn rel_string(root: &Path, file: &Path) -> String {
    match file.strip_prefix(root) {
        Ok(relative) => relative
            .components()
            .filter_map(|component| match component {
                Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<String>>()
            .join("/"),
        Err(_) => file.to_string_lossy().replace('\\', "/"),
    }
}

struct IntroRegexes {
    const_decl: Regex,
    literal: Regex,
    concat: Regex,
    quoted: Regex,
}

struct PathResolvers {
    literal: Regex,
    name: Regex,
    formatted: Regex,
    placeholder: Regex,
}

fn read_intro(text: &str, regexes: &IntroRegexes) -> HashMap<String, String> {
    let mut values: HashMap<String, String> = HashMap::new();
    for captures in regexes.const_decl.captures_iter(text) {
        let name = match captures.get(1) {
            Some(found) => found.as_str().to_string(),
            None => continue,
        };
        let expr = match captures.get(2) {
            Some(found) => found.as_str().trim(),
            None => continue,
        };
        if let Some(literal) = regexes.literal.captures(expr) {
            if let Some(value) = literal.get(1) {
                values.insert(name, value.as_str().to_string());
                continue;
            }
        }
        if let Some(concat) = regexes.concat.captures(expr) {
            if let Some(inner) = concat.get(1) {
                let parts: Vec<&str> = inner.as_str().split(',').map(|part| part.trim()).collect();
                let mut all_literal = true;
                let mut joined = String::new();
                for part in parts {
                    match regexes.quoted.captures(part).and_then(|found| found.get(0)) {
                        Some(found) => {
                            let matched = found.as_str();
                            if matched.len() >= 2 {
                                if let Some(inner_text) =
                                    matched.get(1..matched.len().saturating_sub(1))
                                {
                                    joined.push_str(inner_text);
                                }
                            }
                        }
                        None => {
                            all_literal = false;
                            break;
                        }
                    }
                }
                if all_literal {
                    values.insert(name, joined);
                }
            }
        }
    }
    values
}

fn resolve_path(
    expr: &str,
    consts: &HashMap<String, String>,
    resolvers: &PathResolvers,
) -> Option<String> {
    let expr = expr.trim().trim_start_matches('&');
    if let Some(literal) = resolvers.literal.captures(expr) {
        return literal.get(1).map(|found| found.as_str().to_string());
    }
    if let Some(name) = resolvers.name.captures(expr) {
        if let Some(found) = name.get(1) {
            return consts.get(found.as_str()).cloned();
        }
        return None;
    }
    if let Some(formatted) = resolvers.formatted.captures(expr) {
        if let Some(inner) = formatted.get(1) {
            let replaced = resolvers.placeholder.replace_all(
                inner.as_str(),
                |captures: &Captures<'_>| match captures
                    .get(1)
                    .and_then(|found| consts.get(found.as_str()))
                {
                    Some(value) => value.clone(),
                    None => captures
                        .get(0)
                        .map(|found| found.as_str().to_string())
                        .unwrap_or_default(),
                },
            );
            return Some(replaced.into_owned());
        }
    }
    None
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn iter_rs_files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for sub in ["botserver/src", "botserver/crates"] {
        let directory = root.join(sub);
        if directory.exists() {
            collect_rs(&directory, &mut out);
        }
    }
    out
}

fn parse_routes(root: &Path) -> Result<Vec<Registration>, String> {
    let intro_regexes = IntroRegexes {
        const_decl: Regex::new(
            r"(?s)\b(?:pub(?:\([^)]*\))?\s+)?const\s+([A-Z][A-Z0-9_]*)\s*:\s*&\s*(?:'static\s+)?str\s*=\s*(.*?);",
        )
        .map_err(|error| error.to_string())?,
        literal: Regex::new(r#"\A"([^"]*)"\z"#).map_err(|error| error.to_string())?,
        concat: Regex::new(r#"(?s)\Aconcat!\((.*)\)\z"#).map_err(|error| error.to_string())?,
        quoted: Regex::new(r#"\A"[^"]*"\z"#).map_err(|error| error.to_string())?,
    };
    let resolvers = PathResolvers {
        literal: Regex::new(r#"\A"([^"]*)"\z"#).map_err(|error| error.to_string())?,
        name: Regex::new(
            r"\A(?:[A-Za-z_][A-Za-z0-9_]*::)*([A-Z][A-Z0-9_]*)\z",
        )
        .map_err(|error| error.to_string())?,
        formatted: Regex::new(r#"\Aformat!\("([^"]*)"\)\z"#)
            .map_err(|error| error.to_string())?,
        placeholder: Regex::new(r"\{([A-Z][A-Z0-9_]*)\}")
            .map_err(|error| error.to_string())?,
    };
    let method_call = Regex::new(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*\(")
        .map_err(|error| error.to_string())?;
    let handler_re = Regex::new(r"\A\s*([A-Za-z_][A-Za-z0-9_:]+)")
        .map_err(|error| error.to_string())?;
    let files = iter_rs_files(root);
    let mut texts: Vec<(PathBuf, String)> = Vec::with_capacity(files.len());
    for file in files {
        let bytes = fs::read(&file)
            .map_err(|error| format!("{}: {error}", file.to_string_lossy()))?;
        texts.push((file, String::from_utf8_lossy(&bytes).into_owned()));
    }
    let mut consts: HashMap<String, String> = HashMap::new();
    for (_, text) in &texts {
        for (name, value) in read_intro(text, &intro_regexes) {
            consts.insert(name, value);
        }
    }
    let mut registrations: Vec<Registration> = Vec::new();
    for (file, text) in &texts {
        let source = rel_string(root, file);
        let mut position = 0usize;
        loop {
            let rest = match text.get(position..) {
                Some(rest) => rest,
                None => break,
            };
            let index = match rest.find(".route(") {
                Some(offset) => position + offset,
                None => break,
            };
            let (body, next) = paren_block(text, index + ".route".len());
            position = next;
            let comma = match top_level_comma(&body) {
                Some(comma) => comma,
                None => continue,
            };
            let path_expr = body.get(..comma).unwrap_or("");
            let path = match resolve_path(path_expr, &consts, &resolvers) {
                Some(path) => path,
                None => continue,
            };
            let tail = body.get(comma + 1..).unwrap_or("");
            for captures in method_call.captures_iter(tail) {
                let fn_name = match captures.get(1) {
                    Some(found) => found.as_str(),
                    None => continue,
                };
                let known = METHODS.contains(&fn_name)
                    || fn_name == "any"
                    || fn_name.strip_prefix("axum_").map_or(false, |name| {
                        METHODS.contains(&name)
                    });
                if !known {
                    continue;
                }
                let open_index = match captures.get(0) {
                    Some(found) => found.end().saturating_sub(1),
                    None => continue,
                };
                let (inner, _) = paren_block(tail, open_index);
                let handler = handler_re
                    .captures(&inner)
                    .and_then(|found| found.get(1))
                    .map(|found| found.as_str().to_string())
                    .unwrap_or_else(|| "?".to_string());
                let method = if fn_name == "any" {
                    "any".to_string()
                } else {
                    fn_name.replace("axum_", "")
                };
                let verbs: Vec<String> = if method == "any" {
                    ["get", "post", "put", "patch", "delete"]
                        .iter()
                        .map(|verb| verb.to_string())
                        .collect()
                } else {
                    vec![method.clone()]
                };
                for verb in verbs {
                    registrations.push(Registration {
                        method: verb.to_uppercase(),
                        path: path.clone(),
                        handler: handler.clone(),
                        source: source.clone(),
                    });
                }
            }
        }
    }
    Ok(registrations)
}

fn parse_inventory(root: &Path) -> Result<Vec<Endpoint>, String> {
    let inventory_root = root.join("botserver/src/core/bot");
    let field_re = Regex::new(r#"\b(method|path|summary)\s*:\s*"([^"]*)""#)
        .map_err(|error| error.to_string())?;
    let mut files: Vec<PathBuf> = Vec::new();
    let entries = fs::read_dir(&inventory_root)
        .map_err(|error| format!("{}: {error}", inventory_root.to_string_lossy()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    for path in &paths {
        let name = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name,
            None => continue,
        };
        if name.starts_with("endpoint_inventory") && name.ends_with(".rs") {
            files.push(path.clone());
        }
    }
    let mut directories: Vec<PathBuf> = Vec::new();
    for path in &paths {
        let name = match path.file_name().and_then(|name| name.to_str()) {
            Some(name) => name,
            None => continue,
        };
        if name.starts_with("endpoint_inventory_") && path.is_dir() {
            directories.push(path.clone());
        }
    }
    for directory in directories {
        let mut nested: Vec<PathBuf> = Vec::new();
        collect_rs(&directory, &mut nested);
        nested.sort();
        files.extend(nested);
    }
    let mut endpoints: Vec<Endpoint> = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file)
            .map_err(|error| format!("{}: {error}", file.to_string_lossy()))?;
        let source = rel_string(root, &file);
        let mut position = 0usize;
        loop {
            let rest = match text.get(position..) {
                Some(rest) => rest,
                None => break,
            };
            let index = match rest.find("ApiEndpoint") {
                Some(offset) => position + offset,
                None => break,
            };
            let brace = match text
                .get(index..)
                .and_then(|tail| tail.find('{'))
                .map(|offset| index + offset)
            {
                Some(brace) => brace,
                None => break,
            };
            let mut depth = 0i32;
            let mut in_string = false;
            let mut escaped = false;
            let mut end = brace;
            if let Some(tail) = text.get(brace..) {
                for (offset, ch) in tail.char_indices() {
                    let cursor = brace + offset;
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
                            end = cursor + 1;
                            break;
                        }
                    }
                }
            }
            let block = text.get(brace..end).unwrap_or("");
            let mut fields: HashMap<String, String> = HashMap::new();
            for captures in field_re.captures_iter(block) {
                if let (Some(key), Some(value)) = (captures.get(1), captures.get(2)) {
                    fields.insert(key.as_str().to_string(), value.as_str().to_string());
                }
            }
            position = end;
            if let (Some(method), Some(path)) = (fields.get("method"), fields.get("path")) {
                endpoints.push(Endpoint {
                    method: method.clone(),
                    path: path.clone(),
                    source: source.clone(),
                });
            }
        }
    }
    Ok(endpoints)
}

fn parse_not_implemented(root: &Path) -> Result<Vec<(String, String, String)>, String> {
    let catalog = root.join("botserver/src/core/bot/api_catalog/mod.rs");
    let text = fs::read_to_string(&catalog)
        .map_err(|error| format!("{}: {error}", catalog.to_string_lossy()))?;
    let marker = "NOT_IMPLEMENTED_ENDPOINTS";
    let index = match text.find(marker) {
        Some(index) => index,
        None => {
            return Err(format!("{marker} missing from {}", catalog.to_string_lossy()));
        }
    };
    let assignment = text
        .get(index..)
        .and_then(|tail| tail.find("= &["))
        .map(|offset| index + offset);
    let bracket = match assignment {
        Some(assignment) => text
            .get(assignment..)
            .and_then(|tail| tail.find('['))
            .map(|offset| assignment + offset),
        None => None,
    };
    let bracket = match bracket {
        Some(bracket) => bracket,
        None => return Ok(Vec::new()),
    };
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut end = bracket;
    if let Some(tail) = text.get(bracket..) {
        for (offset, ch) in tail.char_indices() {
            let cursor = bracket + offset;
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
            } else if ch == '[' {
                depth += 1;
            } else if ch == ']' {
                depth -= 1;
                if depth == 0 {
                    end = cursor + 1;
                    break;
                }
            }
        }
    }
    let values_re = Regex::new(r#""([^"]*)""#).map_err(|error| error.to_string())?;
    let block = text.get(bracket..end).unwrap_or("");
    let values: Vec<String> = values_re
        .captures_iter(block)
        .filter_map(|captures| captures.get(1).map(|found| found.as_str().to_string()))
        .collect();
    if values.len() % 3 != 0 {
        return Err(format!(
            "malformed {marker}: expected triples, got {} strings",
            values.len()
        ));
    }
    let mut out: Vec<(String, String, String)> = Vec::new();
    for chunk in values.chunks(3) {
        if let (Some(method), Some(path), Some(owner)) =
            (chunk.get(0), chunk.get(1), chunk.get(2))
        {
            out.push((method.clone(), path.clone(), owner.clone()));
        }
    }
    Ok(out)
}

fn parse_allowlist(raw: &str) -> HashMap<(String, String), String> {
    let mut entries: HashMap<(String, String), String> = HashMap::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (left, owner) = match line.split_once('|') {
            Some((left, owner)) => (left, owner),
            None => (line, ""),
        };
        let left = left.trim();
        let (method, path) = match left.split_once(' ') {
            Some((method, path)) => (method, path),
            None => (left, ""),
        };
        let owner = owner.trim();
        let owner_value = if owner.is_empty() {
            "unspecified".to_string()
        } else {
            owner.to_string()
        };
        entries.insert(
            (method.trim().to_uppercase(), canonical(path.trim())),
            owner_value,
        );
    }
    entries
}

// Baseline gaps. Each line is ``METHOD PATH | owner/reason``. New drift fails.
const KNOWN_MISSING_RAW: &str = r#"
# Nested routers: the prefix is applied at mount time and not visible to a
# static .route() scan; these need a mount-aware guard before they can be removed.
POST /api/ui/skills/install | botsources (nested router under /api/ui/skills)
POST /api/integrations/connectors/:id/connect | botsources (nested router)
POST /api/integrations/connectors/:id/disconnect | botsources (nested router)
GET /api/integrations/etl | botsources (nested router)
POST /api/oauth/github/connect | botsecurity-auth (provider router mounted by prefix)
POST /api/oauth/google/connect | botsecurity-auth (provider router mounted by prefix)
POST /api/oauth/microsoft/connect | botsecurity-auth (provider router mounted by prefix)
# Genuinely stale catalog entries: no mounted handler.
POST /api/vibe/run/:run_id/approve | botvibe (route removed, catalog entry stale)
POST /api/canvas/ai/design | botcanvas (route removed, catalog entry stale)
"#;

const KNOWN_STYLE_RAW: &str = r#"
# The catalog uses {} templates for api.exec; axum mounts use :param/*param.
# api_exec::fill_path accepts both, so these are intentional, not broken.
GET /api/jukebox/jobs/{job_id} | endpoint-inventory
POST /api/video/clips/{from_id}/transition/{to_id} | endpoint-inventory
PUT /api/video/layers/{id} | endpoint-inventory
GET /api/video/layers/{id}/keyframes | endpoint-inventory
GET /api/video/projects/{id} | endpoint-inventory
GET /api/video/projects/{id}/analytics | endpoint-inventory
GET /api/video/projects/{id}/audio | endpoint-inventory
POST /api/video/projects/{id}/beat-sync | endpoint-inventory
POST /api/video/projects/{id}/captions | endpoint-inventory
GET /api/video/projects/{id}/clips | endpoint-inventory
GET /api/video/projects/{id}/layers | endpoint-inventory
POST /api/video/projects/{id}/remove-background | endpoint-inventory
POST /api/video/projects/{id}/template | endpoint-inventory
POST /api/video/projects/{id}/transcribe | endpoint-inventory
POST /api/video/projects/{id}/waveform | endpoint-inventory
GET /api/workspaces/{workspace_id} | endpoint-inventory
DELETE /api/workspaces/{workspace_id}/members/{user_id} | endpoint-inventory
GET /api/workspaces/{workspace_id}/pages | endpoint-inventory
POST /api/git/branch/:name | endpoint-inventory (:name vs axum *name)
GET /api/calendar/calendars/{id} | endpoint-inventory
GET /api/canvas/{canvas_id} | endpoint-inventory
GET /api/canvas/{canvas_id}/collaborate | endpoint-inventory
GET /api/canvas/{canvas_id}/collaborators | endpoint-inventory
DELETE /api/canvas/{canvas_id}/collaborators/{user_id} | endpoint-inventory
GET /api/canvas/{canvas_id}/comments | endpoint-inventory
PUT /api/canvas/{canvas_id}/comments/{comment_id}/resolve | endpoint-inventory
GET /api/canvas/{canvas_id}/elements | endpoint-inventory
PUT /api/canvas/{canvas_id}/elements/{element_id} | endpoint-inventory
GET /api/canvas/{canvas_id}/versions | endpoint-inventory
POST /api/security/protection/clamav/quarantine/{id} | endpoint-inventory
POST /api/security/protection/lmd/quarantine/{id} | endpoint-inventory
POST /api/security/protection/{tool}/disable | endpoint-inventory
POST /api/security/protection/{tool}/enable | endpoint-inventory
GET /api/security/protection/{tool}/status | endpoint-inventory
POST /api/security/protection/{tool}/uninstall | endpoint-inventory
POST /api/security/protection/{tool}/update | endpoint-inventory
DELETE /api/settings/security/users/{user_id}/sessions | endpoint-inventory
GET /api/pages/{page_id} | endpoint-inventory
GET /api/plan/{plan_id}/collaborators | endpoint-inventory
GET /api/plan/{plan_id}/presence | endpoint-inventory
GET /api/slides/mentions/{user_id} | endpoint-inventory
GET /api/slides/{id}/collaborators | endpoint-inventory
GET /api/slides/{presentation_id}/presence | endpoint-inventory
GET /api/slides/{presentation_id}/selections | endpoint-inventory
GET /api/slides/{presentation_id}/typing | endpoint-inventory
GET /api/rbac/groups/{group_id} | endpoint-inventory
POST /api/rbac/groups/{group_id}/roles/{role_id} | endpoint-inventory
GET /api/rbac/roles/{role_id} | endpoint-inventory
GET /api/rbac/roles/{role_id}/permissions | endpoint-inventory
POST /api/rbac/users/{user_id}/groups/{group_id} | endpoint-inventory
POST /api/rbac/users/{user_id}/roles/{role_id} | endpoint-inventory
"#;

const KNOWN_DUPLICATES_RAW: &str = r#"
# Two routers mount the same method+path with different handlers.
GET /api/product | product-handlers (legacy + current router both mounted)
GET /api/retail/branches | botretail (retail/mod.rs + botretail/lib.rs)
GET /api/retail/promotions | botretail (retail/mod.rs + botretail/lib.rs)
GET /api/retail/suppliers | botretail (retail/mod.rs + botretail/lib.rs)
GET /api/retail/stock | botretail (#2955 GET added to botretail/lib.rs; unmounted src/retail/mod.rs stub still declares it)
GET /api/retail/top-products | botretail (#2955 GET added to botretail/lib.rs; unmounted src/retail/mod.rs stub still declares it)
POST /api/dns/register | misc-handlers (duplicate legacy router)
POST /api/dns/remove | misc-handlers (duplicate legacy router)
"#;

fn py_repr_str(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}'")
}

fn check_contract(
    endpoints: &[Endpoint],
    registrations: &[Registration],
    not_implemented: &[(String, String, String)],
    missing: &HashMap<(String, String), String>,
    style: &HashMap<(String, String), String>,
    duplicates: &HashMap<(String, String), String>,
) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    for (method, path, owner) in not_implemented {
        if owner.is_empty() || owner.starts_with("unspecified") {
            problems.push(format!("NOT_IMPLEMENTED {method} {path} has no owner"));
        }
    }
    let mut by_route: HashMap<(String, String), Vec<&Registration>> = HashMap::new();
    for registration in registrations {
        by_route
            .entry((registration.method.clone(), canonical(&registration.path)))
            .or_default()
            .push(registration);
    }
    let mut documented: HashSet<(String, String)> = HashSet::new();
    for endpoint in endpoints {
        let key = (endpoint.method.to_uppercase(), canonical(&endpoint.path));
        if documented.contains(&key) {
            problems.push(format!(
                "duplicate catalog entry {} {}",
                endpoint.method, endpoint.path
            ));
            continue;
        }
        documented.insert(key.clone());
        let empty: Vec<&Registration> = Vec::new();
        let matches = by_route.get(&key).unwrap_or(&empty);
        if matches.is_empty() {
            if missing.contains_key(&key) {
                continue;
            }
            problems.push(format!(
                "documented {} {} ({}) has no matching router registration",
                endpoint.method, endpoint.path, endpoint.source
            ));
            continue;
        }
        let first = match matches.first() {
            Some(entry) => *entry,
            None => continue,
        };
        if param_style(&endpoint.path) != param_style(&first.path) && !style.contains_key(&key) {
            problems.push(format!(
                "param-style mismatch: catalog {} ({}) vs router {} ({})",
                endpoint.path,
                param_style(&endpoint.path),
                first.path,
                param_style(&first.path)
            ));
        }
        let handlers: BTreeSet<String> = matches
            .iter()
            .filter(|entry| entry.handler.as_str() != "?")
            .map(|entry| entry.handler.clone())
            .collect();
        if handlers.len() > 1 && !duplicates.contains_key(&key) {
            let listed: Vec<String> = handlers.iter().map(|handler| py_repr_str(handler)).collect();
            problems.push(format!(
                "duplicate handler for {} {}: [{}]",
                endpoint.method,
                endpoint.path,
                listed.join(", ")
            ));
        }
    }
    problems
}

fn source_key(source: &str) -> String {
    let normalized = source.replace('\\', "/");
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if let Some(index) = parts.iter().position(|part| *part == "src") {
        return parts.get(..index).map(|head| head.join("/")).unwrap_or_default();
    }
    let take = parts.len().min(2);
    parts.get(..take).map(|head| head.join("/")).unwrap_or_default()
}

fn route_matches(catalog_path: &str, router_path: &str) -> bool {
    let catalog = canonical(catalog_path);
    let router = canonical(router_path);
    catalog == router || (router.matches('/').count() >= 2 && catalog.ends_with(&router))
}

fn mounted<'a>(
    by_method: &'a HashMap<String, Vec<&'a Registration>>,
    method: &str,
    path: &str,
) -> Vec<&'a Registration> {
    match by_method.get(&method.to_uppercase()) {
        Some(entries) => entries
            .iter()
            .filter(|entry| route_matches(path, &entry.path))
            .copied()
            .collect(),
        None => Vec::new(),
    }
}

fn check_status_contract(
    endpoints: &[Endpoint],
    registrations: &[Registration],
    not_implemented: &[(String, String, String)],
    retired_handlers: &HashSet<(String, String)>,
    handler_names: &HashSet<(String, String)>,
) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let mut documented_order: Vec<(String, String)> = Vec::new();
    let mut documented_index: HashMap<(String, String), usize> = HashMap::new();
    let mut documented_endpoint: Vec<usize> = Vec::new();
    for (index, endpoint) in endpoints.iter().enumerate() {
        let key = (
            endpoint.method.to_uppercase(),
            canonical(&endpoint.path),
        );
        if let Some(position) = documented_index.get(&key).copied() {
            if let Some(slot) = documented_endpoint.get_mut(position) {
                *slot = index;
            }
        } else {
            documented_index.insert(key.clone(), documented_order.len());
            documented_order.push(key);
            documented_endpoint.push(index);
        }
    }
    let declared: HashSet<(String, String)> = not_implemented
        .iter()
        .map(|(method, path, _owner)| (method.to_uppercase(), canonical(path)))
        .collect();
    let mut by_method: HashMap<String, Vec<&Registration>> = HashMap::new();
    for registration in registrations {
        by_method
            .entry(registration.method.to_uppercase())
            .or_default()
            .push(registration);
    }
    for (method, path, _owner) in not_implemented {
        if mounted(&by_method, method, path).is_empty() {
            problems.push(format!(
                "not-implemented gap {method} {path} has no mounted route"
            ));
        }
    }
    for (position, (method, path)) in documented_order.iter().enumerate() {
        let endpoint_index = match documented_endpoint.get(position) {
            Some(index) => *index,
            None => continue,
        };
        let endpoint = match endpoints.get(endpoint_index) {
            Some(endpoint) => endpoint,
            None => continue,
        };
        let found = mounted(&by_method, method, path);
        let mut handlers: BTreeSet<(String, String)> = BTreeSet::new();
        for entry in &found {
            let short = entry.handler.rsplit("::").next().unwrap_or(&entry.handler);
            handlers.insert((source_key(&entry.source), short.to_string()));
        }
        if !found.is_empty()
            && handlers
                .iter()
                .all(|pair| retired_handlers.contains(pair))
        {
            problems.push(format!(
                "retired 410 route advertised: {} {} ({})",
                endpoint.method, endpoint.path, endpoint.source
            ));
            continue;
        }
        if declared.contains(&(method.clone(), path.clone())) {
            continue;
        }
        for pair in &handlers {
            if !handler_names.contains(pair) {
                continue;
            }
            let (_crate, handler) = pair;
            problems.push(format!(
                "NOT_IMPLEMENTED handler {handler} advertised without owner: {} {} ({})",
                endpoint.method, endpoint.path, endpoint.source
            ));
        }
    }
    problems
}

fn parse_retired_handlers(
    root: &Path,
    files: &[PathBuf],
) -> Result<HashSet<(String, String)>, String> {
    let retired = Regex::new(r"\bgone_handler!\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*,")
        .map_err(|error| error.to_string())?;
    let mut names: HashSet<(String, String)> = HashSet::new();
    for path in files {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&bytes);
        let crate_key = source_key(&rel_string(root, path));
        for captures in retired.captures_iter(&text) {
            if let Some(name) = captures.get(1) {
                names.insert((crate_key.clone(), name.as_str().to_string()));
            }
        }
    }
    Ok(names)
}

fn parse_not_implemented_handlers(
    root: &Path,
    files: &[PathBuf],
) -> Result<HashSet<(String, String)>, String> {
    let fn_start = Regex::new(
        r"(?m)^[ \t]*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+",
    )
    .map_err(|error| error.to_string())?;
    let fn_name = Regex::new(
        r"\A(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .map_err(|error| error.to_string())?;
    let mut names: HashSet<(String, String)> = HashSet::new();
    for path in files {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&bytes);
        if !text.contains("StatusCode::NOT_IMPLEMENTED") {
            continue;
        }
        let crate_key = source_key(&rel_string(root, path));
        let starts: Vec<usize> = fn_start
            .find_iter(&text)
            .map(|found| found.start())
            .collect();
        for (index, start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(text.len());
            let segment = match text.get(*start..end) {
                Some(segment) => segment,
                None => continue,
            };
            if !segment.contains("StatusCode::NOT_IMPLEMENTED") {
                continue;
            }
            let rest = match text.get(*start..) {
                Some(rest) => rest.trim_start(),
                None => continue,
            };
            if let Some(captures) = fn_name.captures(rest) {
                if let Some(name) = captures.get(1) {
                    names.insert((crate_key.clone(), name.as_str().to_string()));
                }
            }
        }
    }
    Ok(names)
}

fn make_set(pairs: &[(&str, &str)]) -> HashSet<(String, String)> {
    pairs
        .iter()
        .map(|(crate_name, handler)| (crate_name.to_string(), handler.to_string()))
        .collect()
}

fn status_self_test() -> i32 {
    let mut failures: Vec<String> = Vec::new();
    let gone = Endpoint {
        method: "POST".to_string(),
        path: "/api/sales/email/webhook".to_string(),
        source: "inv.rs".to_string(),
    };
    let gone_route = vec![Registration {
        method: "POST".to_string(),
        path: "/api/sales/email/webhook".to_string(),
        handler: "gone_webhook".to_string(),
        source: "route.rs".to_string(),
    }];
    let unimplemented = Endpoint {
        method: "POST".to_string(),
        path: "/api/auth/2fa/verify".to_string(),
        source: "inv.rs".to_string(),
    };
    let nested = vec![Registration {
        method: "POST".to_string(),
        path: "/2fa/verify".to_string(),
        handler: "verify_2fa".to_string(),
        source: "route.rs".to_string(),
    }];
    let clean = vec![Endpoint {
        method: "GET".to_string(),
        path: "/api/ok".to_string(),
        source: "inv.rs".to_string(),
    }];
    let empty_ni: Vec<(String, String, String)> = Vec::new();
    let empty_sets: HashSet<(String, String)> = HashSet::new();
    let declare = |declared: &[(&str, &str, &str)]| -> Vec<(String, String, String)> {
        declared
            .iter()
            .map(|(method, path, owner)| {
                (method.to_string(), path.to_string(), owner.to_string())
            })
            .collect()
    };
    let gone_key = make_set(&[("route.rs", "gone_webhook")]);
    if !check_status_contract(
        &[gone.clone()],
        &gone_route,
        &empty_ni,
        &gone_key,
        &empty_sets,
    )
    .iter()
    .any(|problem| problem.contains("retired 410 route advertised"))
    {
        failures.push("tombstone not detected".to_string());
    }
    if !check_status_contract(
        &[gone.clone()],
        &gone_route,
        &empty_ni,
        &empty_sets,
        &gone_key,
    )
    .iter()
    .any(|problem| problem.contains("without owner"))
    {
        failures.push("unowned 501 not detected".to_string());
    }
    if !check_status_contract(
        &[gone.clone()],
        &gone_route,
        &declare(&[("POST", "/api/sales/email/webhook", "owner.rs")]),
        &empty_sets,
        &empty_sets,
    )
    .is_empty()
    {
        failures.push("owner list ignored".to_string());
    }
    if !check_status_contract(
        &[],
        &[],
        &declare(&[("GET", "/api/nope", "owner.rs")]),
        &empty_sets,
        &empty_sets,
    )
    .iter()
    .any(|problem| problem.contains("no mounted route"))
    {
        failures.push("stale gap not detected".to_string());
    }
    let nested_handlers = make_set(&[("route.rs", "verify_2fa")]);
    if !check_status_contract(
        &[unimplemented],
        &nested,
        &empty_ni,
        &empty_sets,
        &nested_handlers,
    )
    .iter()
    .any(|problem| problem.contains("without owner"))
    {
        failures.push("nested 501 not detected".to_string());
    }
    let ok_route = vec![Registration {
        method: "GET".to_string(),
        path: "/api/ok".to_string(),
        handler: "ok".to_string(),
        source: "route.rs".to_string(),
    }];
    if !check_status_contract(
        &clean,
        &ok_route,
        &empty_ni,
        &empty_sets,
        &empty_sets,
    )
    .is_empty()
    {
        failures.push("clean contract rejected".to_string());
    }
    if !failures.is_empty() {
        for failure in failures {
            eprintln!("status self-test FAIL: {failure}");
        }
        return 1;
    }
    println!("status guard self-test: 6 checks passed");
    0
}

fn route_self_check(
    endpoints: &[Endpoint],
    not_implemented: &[(&str, &str, &str)],
    missing: &HashMap<(String, String), String>,
    style: &HashMap<(String, String), String>,
    duplicates: &HashMap<(String, String), String>,
) -> Vec<String> {
    let routes = vec![
        Registration {
            method: "GET".to_string(),
            path: "/api/ok".to_string(),
            handler: "handler_a".to_string(),
            source: "route.rs".to_string(),
        },
        Registration {
            method: "GET".to_string(),
            path: "/api/item/:id".to_string(),
            handler: "handler_b".to_string(),
            source: "route.rs".to_string(),
        },
        Registration {
            method: "GET".to_string(),
            path: "/api/retail/branches".to_string(),
            handler: "list_branches".to_string(),
            source: "route.rs".to_string(),
        },
        Registration {
            method: "GET".to_string(),
            path: "/api/retail/branches".to_string(),
            handler: "mutations::list_branches".to_string(),
            source: "route.rs".to_string(),
        },
    ];
    let ni: Vec<(String, String, String)> = not_implemented
        .iter()
        .map(|(method, path, owner)| {
            (method.to_string(), path.to_string(), owner.to_string())
        })
        .collect();
    check_contract(endpoints, &routes, &ni, missing, style, duplicates)
}

fn one_owner(method: &str, path: &str) -> HashMap<(String, String), String> {
    let mut map: HashMap<(String, String), String> = HashMap::new();
    map.insert((method.to_string(), path.to_string()), "owner".to_string());
    map
}

fn route_self_test() -> i32 {
    let empty: HashMap<(String, String), String> = HashMap::new();
    let good = vec![Endpoint {
        method: "GET".to_string(),
        path: "/api/ok".to_string(),
        source: "inv.rs".to_string(),
    }];
    let bad_missing = vec![Endpoint {
        method: "POST".to_string(),
        path: "/api/missing".to_string(),
        source: "inv.rs".to_string(),
    }];
    let bad_style = vec![Endpoint {
        method: "GET".to_string(),
        path: "/api/item/{id}".to_string(),
        source: "inv.rs".to_string(),
    }];
    let bad_duplicate = vec![Endpoint {
        method: "GET".to_string(),
        path: "/api/retail/branches".to_string(),
        source: "inv.rs".to_string(),
    }];
    if !route_self_check(&good, &[], &empty, &empty, &empty).is_empty() {
        eprintln!("self-test FAIL: clean contract must pass");
        return 1;
    }
    if !route_self_check(&bad_missing, &[], &empty, &empty, &empty)
        .iter()
        .any(|problem| problem.contains("no matching router"))
    {
        eprintln!("self-test FAIL: missing route not detected");
        return 1;
    }
    if !route_self_check(&bad_style, &[], &empty, &empty, &empty)
        .iter()
        .any(|problem| problem.contains("param-style mismatch"))
    {
        eprintln!("self-test FAIL: style drift not detected");
        return 1;
    }
    if !route_self_check(&bad_duplicate, &[], &empty, &empty, &empty)
        .iter()
        .any(|problem| problem.contains("duplicate handler"))
    {
        eprintln!("self-test FAIL: duplicate not detected");
        return 1;
    }
    let style_map = one_owner("GET", "/api/item/{id}");
    if !route_self_check(&bad_style, &[], &empty, &style_map, &empty).is_empty() {
        eprintln!("self-test FAIL: style allowlist ignored");
        return 1;
    }
    let duplicate_map = one_owner("GET", "/api/retail/branches");
    if !route_self_check(&bad_duplicate, &[], &empty, &empty, &duplicate_map).is_empty() {
        eprintln!("self-test FAIL: duplicate allowlist ignored");
        return 1;
    }
    if !route_self_check(&good, &[("GET", "/api/ok", "")], &empty, &empty, &empty)
        .iter()
        .any(|problem| problem.contains("has no owner"))
    {
        eprintln!("self-test FAIL: missing not-implemented owner not detected");
        return 1;
    }
    if !route_self_check(
        &good,
        &[("GET", "/api/ok", "crate.rs:1")],
        &empty,
        &empty,
        &empty,
    )
    .is_empty()
    {
        eprintln!("self-test FAIL: owned gap must pass");
        return 1;
    }
    if status_self_test() != 0 {
        return 1;
    }
    println!("self-test: all 7 checks passed");
    0
}

fn run(root: &Path) -> Result<u8, String> {
    let endpoints = parse_inventory(root)?;
    let registrations = parse_routes(root)?;
    let not_implemented = parse_not_implemented(root)?;
    let known_missing = parse_allowlist(KNOWN_MISSING_RAW);
    let known_style = parse_allowlist(KNOWN_STYLE_RAW);
    let known_duplicates = parse_allowlist(KNOWN_DUPLICATES_RAW);
    let mut problems = check_contract(
        &endpoints,
        &registrations,
        &not_implemented,
        &known_missing,
        &known_style,
        &known_duplicates,
    );
    let files = iter_rs_files(root);
    let retired = parse_retired_handlers(root, &files)?;
    let handlers = parse_not_implemented_handlers(root, &files)?;
    problems.extend(check_status_contract(
        &endpoints,
        &registrations,
        &not_implemented,
        &retired,
        &handlers,
    ));
    println!(
        "route contract: {} catalog entries, {} router registrations, {} not-implemented gaps",
        endpoints.len(),
        registrations.len(),
        not_implemented.len()
    );
    for problem in &problems {
        eprintln!("FAIL: {problem}");
    }
    if !problems.is_empty() {
        eprintln!("route contract FAILED ({} violations)", problems.len());
        return Ok(1);
    }
    println!("route contract OK");
    Ok(0)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--self-test") {
        let code = route_self_test();
        return if code == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match run(&root) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::from(1),
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}
