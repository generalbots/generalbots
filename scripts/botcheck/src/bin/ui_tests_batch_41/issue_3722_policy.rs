use super::support::{read, regex};
use serde_json::Value;

pub const POLICY_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_active_content/office_active_content_policy.json";

pub fn load_policy() -> Value {
    let raw = read(POLICY_PATH);
    serde_json::from_str(&raw).unwrap_or_else(|error| { assert!(false, "policy JSON: {error}"); loop {} })
}

pub fn str_list(policy: &Value, key: &str) -> Vec<String> {
    policy
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn rule_matches(rule: &Value, value: &str) -> bool {
    let needle = rule
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    match rule.get("match").and_then(Value::as_str).unwrap_or("") {
        "equals" => value == needle,
        "suffix" => value.ends_with(&needle),
        "prefix" => value.starts_with(&needle),
        "contains" => value.contains(&needle),
        _ => false,
    }
}

pub fn classify_part(policy: &Value, name: &str) -> String {
    let stripped = name.strip_prefix("./").unwrap_or(name);
    let normalized = stripped.to_lowercase();
    if let Some(rules) = policy.get("part_rules").and_then(Value::as_array) {
        for rule in rules {
            if rule_matches(rule, &normalized) {
                return rule
                    .get("feature")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
            }
        }
    }
    let base = normalized.rsplit('/').next().unwrap_or("");
    let passive_names = str_list(policy, "passive_names");
    if passive_names.iter().any(|item| item.as_str() == base) {
        return "passive".to_string();
    }
    let suffixes = str_list(policy, "passive_suffixes");
    if suffixes
        .iter()
        .any(|suffix| normalized.ends_with(suffix.as_str()))
    {
        return "passive".to_string();
    }
    let contains = str_list(policy, "passive_contains");
    if contains
        .iter()
        .any(|part| normalized.contains(part.as_str()))
    {
        return "passive".to_string();
    }
    "unknown".to_string()
}

fn decode_entities(value: &str) -> String {
    let hex = regex(r"(?i)&#x([0-9a-f]+);");
    let text = hex
        .replace_all(value, |captures: &regex::Captures| {
            let digits = captures.get(1).map(|m| m.as_str()).unwrap_or("");
            u32::from_str_radix(digits, 16)
                .ok()
                .and_then(char::from_u32)
                .map(|ch| ch.to_string())
                .unwrap_or_default()
        })
        .into_owned();
    let decimal = regex(r"&#([0-9]+);");
    let text = decimal
        .replace_all(&text, |captures: &regex::Captures| {
            let digits = captures.get(1).map(|m| m.as_str()).unwrap_or("");
            digits
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|ch| ch.to_string())
                .unwrap_or_default()
        })
        .into_owned();
    text.replace("&amp;", "&")
        .replace("&colon;", ":")
        .replace("&sol;", "/")
        .replace("&Tab;", "\t")
        .replace("&NewLine;", "\n")
}

fn scheme_list(policy: &Value, kind: &str) -> Vec<String> {
    policy
        .get("target_schemes")
        .and_then(|schemes| schemes.get(kind))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn classify_target(policy: &Value, raw: &str) -> String {
    let trimmed = decode_entities(raw).trim().to_string();
    if trimmed.is_empty() {
        return "internal".to_string();
    }
    let normalized: String = trimmed
        .chars()
        .filter(|ch| {
            let code = *ch as u32;
            !(code <= 0x20 || code == 0x7f)
        })
        .collect::<String>()
        .to_lowercase();
    if normalized.starts_with('#') {
        return "internal".to_string();
    }
    if normalized.starts_with("//") {
        return "external".to_string();
    }
    if normalized.starts_with("data:") {
        if normalized.starts_with("data:image/svg") || normalized.starts_with("data:text/html") {
            return "script".to_string();
        }
        return "inline_data".to_string();
    }
    let scheme_re = regex(r"^([a-z][a-z0-9+.-]*):");
    let captures = match scheme_re.captures(&normalized) {
        Some(value) => value,
        None => return "internal".to_string(),
    };
    let name = captures.get(1).map(|m| m.as_str()).unwrap_or("");
    if scheme_list(policy, "script")
        .iter()
        .any(|item| item.as_str() == name)
    {
        return "script".to_string();
    }
    if scheme_list(policy, "local_file")
        .iter()
        .any(|item| item.as_str() == name)
    {
        return "local_file".to_string();
    }
    if scheme_list(policy, "external")
        .iter()
        .any(|item| item.as_str() == name)
    {
        return "external".to_string();
    }
    if scheme_list(policy, "inline_data")
        .iter()
        .any(|item| item.as_str() == name)
    {
        return "inline_data".to_string();
    }
    "unknown".to_string()
}

pub fn classify_relationship(policy: &Value, rel_type: &str, target: &str) -> String {
    let kind = classify_target(policy, target);
    let rel = rel_type.to_lowercase();
    let rule = policy
        .get("relationship_rules")
        .and_then(Value::as_array)
        .and_then(|rules| rules.iter().find(|candidate| rule_matches(candidate, &rel)));
    if kind == "script" {
        return "script".to_string();
    }
    if kind == "unknown" {
        return "unknown".to_string();
    }
    if kind == "external" || kind == "local_file" {
        return rule
            .and_then(|row| row.get("feature"))
            .and_then(Value::as_str)
            .unwrap_or("external_link")
            .to_string();
    }
    if kind == "internal" {
        let feature = rule
            .and_then(|row| row.get("feature"))
            .and_then(Value::as_str);
        return match feature {
            None | Some("external_link") | Some("remote_image") => "passive".to_string(),
            Some(other) => other.to_string(),
        };
    }
    "passive".to_string()
}

pub fn action(policy: &Value, feature: &str, surface: &str) -> String {
    let row = policy
        .get("policy")
        .and_then(Value::as_array)
        .and_then(|rows| {
            rows.iter().find(|row| {
                row.get("feature").and_then(Value::as_str) == Some(feature)
                    && row.get("surface").and_then(Value::as_str) == Some(surface)
            })
        });
    row.and_then(|row| row.get("action"))
        .and_then(Value::as_str)
        .unwrap_or("missing")
        .to_string()
}
