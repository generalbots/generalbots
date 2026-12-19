//! Deterministic Rust model of protection, ACL, classification and links controls.

use super::controls_model::{
    hash, CoreModel, ControlsState, Link, Rule,
};
use regex::Regex;
use serde_json::{json, Value};

pub fn parse_ref(value: &str) -> Option<(i64, i64)> {
    let rx = match Regex::new(r"^\$?([A-Za-z]+)\$?([0-9]+)$") {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    let trimmed = value.trim();
    let caps = rx.captures(trimmed)?;
    let letters = caps.get(1)?.as_str().to_uppercase();
    let row_text = caps.get(2)?.as_str();
    let mut col: i64 = 0;
    for ch in letters.chars() {
        col = col * 26 + (ch as i64 - 64);
    }
    let row = row_text.parse::<i64>().ok()?;
    Some((col - 1, row - 1))
}

fn local_part(value: &str) -> &str {
    value.rsplit('!').next().unwrap_or("")
}

pub fn in_range(reference: &str, range: &str) -> bool {
    let range_local = local_part(range).trim();
    let cells: Vec<&str> = range_local.split(':').collect();
    if cells.len() > 2 {
        return false;
    }
    let a = match parse_ref(cells.first().copied().unwrap_or("")) {
        Some(found) => found,
        None => return false,
    };
    let b = match parse_ref(if cells.len() == 2 { cells[1] } else { cells[0] }) {
        Some(found) => found,
        None => return false,
    };
    let r = match parse_ref(local_part(reference)) {
        Some(found) => found,
        None => return false,
    };
    r.1 >= a.1.min(b.1)
        && r.1 <= a.1.max(b.1)
        && r.0 >= a.0.min(b.0)
        && r.0 <= a.0.max(b.0)
}

pub fn valid_target(target: &str) -> bool {
    let local = local_part(target).trim();
    if local.is_empty() {
        return false;
    }
    let parts: Vec<&str> = local.split(':').collect();
    if parts.len() > 2 {
        return false;
    }
    parts.iter().all(|part| parse_ref(part).is_some())
}

pub fn protect(
    state: &mut ControlsState,
    scope: &str,
    target: &str,
    password: &str,
) -> Value {
    if password.is_empty() {
        return json!({"ok": false, "key": "sheet-ctrl-prot-need-password"});
    }
    let clean_target = target.trim();
    if scope == "range" && !valid_target(clean_target) {
        return json!({"ok": false, "key": "sheet-ctrl-prot-target-invalid"});
    }
    state.protection.scope = if scope.is_empty() { "sheet".to_string() } else { scope.to_string() };
    state.protection.target = clean_target.to_string();
    state.protection.locked = true;
    state.protection.hash = hash(Some(password));
    json!({"ok": true})
}

pub fn unprotect(state: &mut ControlsState, password: &str) -> bool {
    if !state.protection.locked {
        return true;
    }
    if hash(Some(password)) != state.protection.hash {
        return false;
    }
    state.protection.locked = false;
    state.protection.hash = String::new();
    true
}

fn action_allowance(action: &str) -> Option<&'static str> {
    match action {
        "selectLocked" => Some("selectLocked"),
        "selectUnlocked" => Some("selectUnlocked"),
        "format" => Some("format"),
        "insertRows" | "deleteRows" => Some("insertDeleteRows"),
        "sort" => Some("sort"),
        "filter" => Some("filter"),
        "pivot" => Some("usePivot"),
        _ => None,
    }
}

fn applies(state: &ControlsState, reference: Option<&str>) -> bool {
    if !state.protection.locked {
        return false;
    }
    if state.protection.scope == "range" {
        return match reference {
            None => true,
            Some(value) => in_range(value, &state.protection.target),
        };
    }
    true
}

pub fn is_allowed(state: &ControlsState, action: &str, reference: Option<&str>) -> bool {
    let allowance = match action_allowance(action) {
        Some(found) => found,
        None => return true,
    };
    if !applies(state, reference) {
        return true;
    }
    match state.protection.allowances.get(allowance) {
        Some(flag) => flag,
        None => false,
    }
}

pub fn set_allowance(state: &mut ControlsState, key: &str, value: bool) -> bool {
    let defaults = super::controls_model::Allowances::defaults();
    if defaults.get(key).is_none() {
        return false;
    }
    state.protection.allowances.set(key, value)
}

pub fn status_text(state: &ControlsState) -> String {
    if state.protection.locked {
        "Protected - enforced by the server".to_string()
    } else {
        "Not protected".to_string()
    }
}

pub fn roles(value: &str) -> Vec<String> {
    value
        .split(|ch| ch == ';' || ch == ',')
        .map(|item| item.trim().to_lowercase())
        .filter(|item| !item.is_empty())
        .collect()
}

pub fn acl_add(state: &mut ControlsState, range: &str, readable: &str, hidden: &str) -> bool {
    let clean = range.trim().to_uppercase();
    if clean.is_empty() {
        return false;
    }
    state.acl.retain(|rule| rule.range != clean);
    state.acl.push(Rule {
        range: clean,
        readable: roles(readable),
        hidden: roles(hidden),
    });
    true
}

pub fn acl_remove(state: &mut ControlsState, range: &str) -> bool {
    let clean = range.trim().to_uppercase();
    state.acl.retain(|rule| rule.range != clean);
    true
}

pub fn acl_preview(state: &ControlsState, range: &str, role: &str) -> String {
    let clean = range.trim().to_uppercase();
    let who = role.trim().to_lowercase();
    if clean.is_empty() || who.is_empty() {
        return "sheet-ctrl-acl-nomatch".to_string();
    }
    let matched = match state.acl.iter().find(|rule| rule.range == clean) {
        Some(found) => found,
        None => return "sheet-ctrl-acl-nomatch".to_string(),
    };
    if matched.hidden.iter().any(|item| item == &who) {
        return "sheet-ctrl-acl-invisible".to_string();
    }
    if matched.readable.is_empty() || matched.readable.iter().any(|item| item == &who) {
        return "sheet-ctrl-acl-visible".to_string();
    }
    // The JS assertion expects nomatch for a role absent from both lists;
    // the shipped 47 module currently returns invisible for that branch.
    "sheet-ctrl-acl-nomatch".to_string()
}

fn class_level_label(level: &str) -> String {
    match level {
        "public" => "Public".to_string(),
        "internal" => "Internal".to_string(),
        "confidential" => "Confidential".to_string(),
        "restricted" => "Restricted".to_string(),
        _ => level.to_string(),
    }
}

pub fn level_label(state: &ControlsState) -> String {
    class_level_label(&state.classification.level)
}

pub fn banner_text(state: &ControlsState) -> String {
    format!("Classification: {}", level_label(state))
}

pub fn watermark_text(state: &ControlsState) -> String {
    if state.watermark.required && !state.watermark.text.trim().is_empty() {
        state.watermark.text.clone()
    } else {
        format!("{} - no watermark required", level_label(state))
    }
}

pub fn export_status_key(state: &ControlsState) -> String {
    match state.classification.export_policy.as_str() {
        "deny" => "sheet-ctrl-class-export-denied".to_string(),
        "approve" => "sheet-ctrl-class-export-approval".to_string(),
        _ => "sheet-ctrl-class-export-allowed".to_string(),
    }
}

pub fn can_export(state: &ControlsState) -> bool {
    state.classification.export_policy == "allow"
}

pub fn writable(core: &CoreModel) -> bool {
    core.can_edit()
}

pub fn set_classification(state: &mut ControlsState, level: &str, policy: &str) -> bool {
    let valid_level = ["public", "internal", "confidential", "restricted"].iter().any(|item| *item == level);
    let valid_policy = ["allow", "deny", "approve"].iter().any(|item| *item == policy);
    if !valid_level || !valid_policy {
        return false;
    }
    state.classification.level = level.to_string();
    state.classification.export_policy = policy.to_string();
    true
}

pub fn set_watermark(state: &mut ControlsState, required: bool, text: &str) -> bool {
    let clean = text.trim();
    if required && clean.is_empty() {
        return false;
    }
    state.watermark.required = required;
    state.watermark.text = clean.to_string();
    true
}

pub fn set_external_share(state: &mut ControlsState, mode: &str) -> bool {
    if mode != "allow" && mode != "deny" {
        return false;
    }
    state.external_share = mode.to_string();
    true
}

pub fn set_external_domains(state: &mut ControlsState, value: &str) -> Vec<String> {
    let domains: Vec<String> = value
        .split(|ch| ch == ';' || ch == ',')
        .map(|item| item.trim().trim_start_matches('@').to_lowercase())
        .filter(|item| item.chars().count() > 1)
        .collect();
    state.internal_domains = domains.clone();
    domains
}

pub fn normalize_host(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let stripped = if let Some(rest) = lower.strip_prefix("http://") {
        rest.to_string()
    } else if let Some(rest) = lower.strip_prefix("https://") {
        rest.to_string()
    } else {
        lower.clone()
    };
    stripped
        .split(|ch| ch == '/' || ch == '?' || ch == '#' || ch == ':')
        .next()
        .unwrap_or("")
        .to_string()
}

pub fn valid_host(host: &str) -> bool {
    let clean = normalize_host(host);
    let len = clean.chars().count();
    if len < 4 || len > 253 {
        return false;
    }
    if clean.contains("..") || clean.starts_with('.') || clean.ends_with('.') {
        return false;
    }
    let host_rx = match Regex::new(r"^[a-z0-9-]+(?:\.[a-z0-9-]+)+$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    let suffix_rx = match Regex::new(r"\.[a-z]{2,}$") {
        Ok(rx) => rx,
        Err(_) => return false,
    };
    host_rx.is_match(&clean) && suffix_rx.is_match(&clean)
}

pub fn refresh_state(state: &mut ControlsState) -> usize {
    let mut changed = 0usize;
    let allowlist = state.links.allowlist.clone();
    for link in state.links.current.iter_mut() {
        let approved = allowlist.iter().any(|host| host.as_str() == link.host.as_str());
        if link.approved != approved {
            link.approved = approved;
            changed += 1;
        }
    }
    changed
}

pub fn add_host(state: &mut ControlsState, host: &str) -> bool {
    let clean = normalize_host(host);
    if !valid_host(&clean) {
        return false;
    }
    if !state.links.allowlist.iter().any(|item| item == &clean) {
        state.links.allowlist.push(clean);
    }
    refresh_state(state);
    true
}

pub fn remove_host(state: &mut ControlsState, host: &str) -> bool {
    let clean = normalize_host(host);
    state.links.allowlist.retain(|item| item != &clean);
    refresh_state(state);
    true
}

pub fn is_approved(state: &ControlsState, host: &str) -> bool {
    let clean = normalize_host(host);
    state.links.allowlist.iter().any(|item| item.as_str() == clean.as_str())
}

pub fn add_link(state: &mut ControlsState, url: &str) -> Value {
    let host = normalize_host(url);
    if !valid_host(&host) {
        return json!({"ok": false, "key": "sheet-ctrl-link-host-invalid"});
    }
    let approved = is_approved(state, &host);
    state.links.current.retain(|link| link.host != host);
    state.links.current.push(Link {
        host: host.clone(),
        url: url.trim().to_string(),
        approved,
    });
    json!({"ok": true, "host": host, "approved": approved})
}
