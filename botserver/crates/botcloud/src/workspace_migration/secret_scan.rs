//! Recursive secret-key scanning for migration metadata and review options.

use serde_json::Value;

/// Normalizes a metadata key to snake_case so `apiKey`, `api-key` and
/// `api_key` cannot bypass the secret scan.
fn normalized_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    let mut previous: Option<char> = None;
    let chars: Vec<char> = key.chars().collect();
    for (index, ch) in chars.iter().copied().enumerate() {
        if ch == '-' || ch == ' ' || ch == '.' {
            out.push('_');
        } else if ch.is_ascii_uppercase() {
            let next_is_lower = chars.get(index + 1).is_some_and(|c| c.is_ascii_lowercase());
            let previous_is_lower =
                previous.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit());
            if (previous_is_lower
                || (previous.is_some_and(|p| p.is_ascii_uppercase()) && next_is_lower))
                && !out.ends_with('_')
            {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch.to_ascii_lowercase());
        }
        previous = Some(ch);
    }
    out
}

fn is_secret_key(normalized: &str) -> bool {
    let is_reference = normalized.ends_with("_ref")
        || normalized.ends_with("_refs")
        || normalized.ends_with("_path")
        || normalized.ends_with("_id")
        || normalized.ends_with("_name");
    if is_reference {
        return false;
    }
    if matches!(
        normalized,
        "password"
            | "passwd"
            | "secret"
            | "token"
            | "api_key"
            | "apikey"
            | "private_key"
            | "access_key"
            | "authorization"
            | "bearer"
            | "credential"
            | "credentials"
    ) {
        return true;
    }
    let segments: Vec<&str> = normalized
        .split('_')
        .filter(|part| !part.is_empty())
        .collect();
    for (index, segment) in segments.iter().enumerate() {
        if matches!(
            *segment,
            "secret"
                | "secrets"
                | "password"
                | "passwd"
                | "token"
                | "tokens"
                | "apikey"
                | "authorization"
                | "credential"
                | "credentials"
                | "bearer"
        ) {
            return true;
        }
        let next = segments.get(index + 1).copied();
        if matches!(
            (*segment, next),
            ("api", Some("key"))
                | ("private", Some("key"))
                | ("access", Some("key"))
                | ("secret", Some("key"))
                | ("client", Some("secret"))
                | ("auth", Some("token"))
                | ("access", Some("token"))
                | ("refresh", Some("token"))
                | ("session", Some("token"))
                | ("id", Some("token"))
                | ("secret", Some("value"))
        ) {
            return true;
        }
    }
    false
}

/// Recursively finds a secret-looking metadata key. Secret *references* are
/// allowed (keys ending in `_ref`/`_refs`/`_path`/`_id`/`_name`).
#[must_use]
pub fn scan_for_secret(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let normalized = normalized_key(key);
                if is_secret_key(&normalized) && !is_empty_scalar(child) {
                    return Some(key.clone());
                }
                if let Some(found) = scan_for_secret(child) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(items) => items.iter().find_map(scan_for_secret),
        _ => None,
    }
}

fn is_empty_scalar(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}
