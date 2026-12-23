//! Port of `botui/tests/data_export_import.test.js`: allowlist/size validation
//! of backup bundles from `botui/ui/suite/js/data-export.js`.

use crate::batch_03::util::{read_or_record, Checks};
use serde_json::{json, Map, Value};
use std::path::Path;

const TOP_LEVEL_KEYS: [&str; 7] = [
    "export_version",
    "exported_at",
    "app_version",
    "settings",
    "chat_history",
    "chat_memory",
    "local_storage",
];
const DENIED_KEYS: [&str; 4] = [
    "gb-access-token",
    "gb-desktop-local",
    "gb-auth-token",
    "management_token",
];
const MAX_VALUE_BYTES: usize = 256 * 1024;
const MAX_TOTAL_BYTES: usize = 4 * 1024 * 1024;
const MAX_KEY_LENGTH: usize = 128;

#[derive(Clone, Debug)]
pub struct CleanBackup {
    pub exported_at: String,
    pub values: Map<String, Value>,
    pub rejected: usize,
}

fn js_utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn js_number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed.parse::<f64>().ok()
            }
        }
        Value::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        Value::Array(items) if items.is_empty() => Some(0.0),
        _ => None,
    }
}

fn is_denied_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    if lower == "__proto__" || lower == "constructor" || lower == "prototype" {
        return true;
    }
    let normalized = lower.replace(['.', ':', '-'], "_");
    if matches!(normalized.as_str(), "gb_user" | "gb_user_data" | "gb_local_identity"
        | "gb_desktop_local" | "gb_remember_me" | "gb_persistent") {
        return true;
    }
    DENIED_KEYS.iter().any(|denied| lower.as_str() == *denied)
        || regex::Regex::new(r"^gb_(?:(?:chat|user)_memory|minutes_draft|offline_draft|tabs|multichat)(?:_|$)|(?:^|_)(?:token|session|oauth|auth|authorization|credentials?|csrf|password|secret|api_?key)(?:_|$)")
            .map_or(true, |pattern| pattern.is_match(&normalized))
}

fn is_storage_key(key: &str) -> bool {
    regex::Regex::new(r"(?i)^gb[_.-][a-z0-9_.:-]+$")
        .map(|re| re.is_match(key))
        .unwrap_or(false)
}

fn valid_export_date(value: Option<&Value>) -> bool {
    let Some(Value::String(text)) = value else {
        return false;
    };
    let pattern = match regex::Regex::new(
        r"^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.\d{1,9})?)?(?:Z|[+-]\d{2}:?\d{2})?)?$",
    ) {
        Ok(re) => re,
        Err(_) => return false,
    };
    let Some(captures) = pattern.captures(text) else {
        return false;
    };
    let year: i32 = captures.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let month: u32 = captures.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let day: u32 = captures.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1 {
        return false;
    }
    if let Some(hour) = captures.get(4).and_then(|m| m.as_str().parse::<u32>().ok()) {
        if hour > 23 {
            return false;
        }
    }
    if let Some(minute) = captures.get(5).and_then(|m| m.as_str().parse::<u32>().ok()) {
        if minute > 59 {
            return false;
        }
    }
    if let Some(second) = captures.get(6).and_then(|m| m.as_str().parse::<u32>().ok()) {
        if second > 59 {
            return false;
        }
    }
    true
}

fn accept_section(
    source: Option<&Value>,
    accepted: &mut Map<String, Value>,
    rejected: &mut usize,
    total_bytes: &mut usize,
) {
    let Some(Value::Object(map)) = source else {
        return;
    };
    for (key, value) in map {
        let key_len = js_utf16_len(key);
        if key_len > MAX_KEY_LENGTH {
            *rejected += 1;
            continue;
        }
        if is_denied_key(key) || !is_storage_key(key) {
            *rejected += 1;
            continue;
        }
        let Value::String(text) = value else {
            *rejected += 1;
            continue;
        };
        let bytes = key_len + js_utf16_len(text);
        if bytes > MAX_VALUE_BYTES {
            *rejected += 1;
            continue;
        }
        if *total_bytes + bytes > MAX_TOTAL_BYTES {
            *rejected += 1;
            continue;
        }
        *total_bytes += bytes;
        accepted.insert(key.clone(), Value::String(text.clone()));
    }
}

pub fn validate_backup(bundle: &Value) -> Result<CleanBackup, String> {
    let Some(object) = bundle.as_object() else {
        return Err("the file is not a backup object".to_string());
    };
    let version = js_number(object.get("export_version"))
        .ok_or_else(|| "unsupported backup version".to_string())?;
    if !version.is_finite() || version.fract() != 0.0 || !(1.0..=1.0).contains(&version) {
        return Err("unsupported backup version".to_string());
    }
    let exported_at_value = object.get("exported_at");
    if !valid_export_date(exported_at_value) {
        return Err("the backup has no valid export date".to_string());
    }
    for key in object.keys() {
        if !TOP_LEVEL_KEYS.contains(&key.as_str()) {
            return Err(format!("unexpected section: {key}"));
        }
    }
    let exported_at = match exported_at_value {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    };
    let mut values = Map::new();
    let mut rejected = 0usize;
    let mut total_bytes = 0usize;
    accept_section(object.get("settings"), &mut values, &mut rejected, &mut total_bytes);
    accept_section(
        object.get("local_storage"),
        &mut values,
        &mut rejected,
        &mut total_bytes,
    );
    Ok(CleanBackup {
        exported_at,
        values,
        rejected,
    })
}

fn bundle(overrides: Value) -> Value {
    let mut base = json!({
        "export_version": 1,
        "exported_at": "2026-10-01T10:00:00.000Z",
        "app_version": "6.0",
        "settings": { "gb_theme": "dark" },
        "chat_history": [],
        "chat_memory": {},
        "local_storage": { "gb_setup_complete": "1" }
    });
    if let (Some(base_map), Some(override_map)) =
        (base.as_object_mut(), overrides.as_object())
    {
        for (key, value) in override_map {
            base_map.insert(key.clone(), value.clone());
        }
    }
    base
}

fn value_str<'a>(clean: &'a CleanBackup, key: &str) -> Option<&'a str> {
    clean.values.get(key).and_then(Value::as_str)
}

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    let source = read_or_record(root, "botui/ui/suite/js/data-export.js", &mut checks);
    checks.check(
        source.contains("validateBackup: sanitizeBackup"),
        "data-export exposes validateBackup",
    );

    let clean = validate_backup(&bundle(json!({})))?;
    checks.check(
        value_str(&clean, "gb_theme") == Some("dark"),
        "settings are restored",
    );
    checks.check(
        value_str(&clean, "gb_setup_complete") == Some("1"),
        "local storage entries are restored",
    );
    checks.check(clean.rejected == 0, "a clean bundle has nothing rejected");

    checks.check(
        validate_backup(&bundle(json!({ "arbitrary": {} }))).is_err(),
        "an undeclared top-level section is rejected",
    );
    checks.check(
        validate_backup(&bundle(json!({ "export_version": 2 }))).is_err(),
        "a future bundle version is rejected",
    );
    checks.check(
        validate_backup(&bundle(json!({ "export_version": "one" }))).is_err(),
        "a non-numeric bundle version is rejected",
    );
    checks.check(
        validate_backup(&bundle(json!({ "exported_at": "not a date" }))).is_err(),
        "a missing valid export date is rejected",
    );

    let clean = validate_backup(&bundle(json!({
        "local_storage": {
            "gb-access-token": "stolen",
            "management_token": "stolen",
            "gb_theme": "light"
        }
    })))?;
    checks.check(
        !clean.values.contains_key("gb-access-token"),
        "session token is denied",
    );
    checks.check(
        !clean.values.contains_key("management_token"),
        "management token is denied",
    );
    checks.check(
        value_str(&clean, "gb_theme") == Some("light"),
        "safe keys in the same section still restore",
    );
    checks.check(clean.rejected == 2, "denied keys are counted as rejected");
    checks.check(source.contains("=== 0 && !isDeniedKey(key)"), "export uses the restore filter");
    for key in ["gb_token", "gb_access_token", "gb-refresh-token", "GB.WS.Token",
                "gb-local-identity", "gb.user.data", "gb_chat_memory_default",
                "gb-minutes-draft:legacy", "gb-offline-draft:test", "gb.tabs.v1", "gb.multichat.v1",
                "gb_user_memory_cache", "gb_oauth_resume", "gb-session-id", "gb_api_key"] {
        let clean = validate_backup(&bundle(json!({ "local_storage": { (key): "private" } })))?;
        checks.check(!clean.values.contains_key(key) && clean.rejected == 1, key);
    }

    let settings: Value = serde_json::from_str(
        r#"{"__proto__":"x","constructor":"y","not-gb-prefixed":"z","gb.valid-key":"ok"}"#,
    )
    .map_err(|error| format!("settings fixture: {error}"))?;
    let clean = validate_backup(&bundle(json!({ "settings": settings })))?;
    checks.check(
        !clean.values.contains_key("__proto__"),
        "__proto__ key is denied",
    );
    checks.check(
        !clean.values.contains_key("constructor"),
        "constructor key is denied",
    );
    checks.check(
        !clean.values.contains_key("not-gb-prefixed"),
        "keys without a gb prefix are denied",
    );
    checks.check(
        value_str(&clean, "gb.valid-key") == Some("ok"),
        "the gb. prefix family is allowed",
    );
    checks.check(clean.rejected == 3, "every refused key is reported");

    let clean = validate_backup(&bundle(json!({
        "settings": { "gb_number": 42, "gb_object": {} }
    })))?;
    checks.check(
        !clean.values.contains_key("gb_number"),
        "numeric values are not restored",
    );
    checks.check(
        !clean.values.contains_key("gb_object"),
        "object values are not restored",
    );
    checks.check(clean.rejected == 2, "non-string values count as rejected");

    let oversized = "x".repeat(300 * 1024);
    let clean = validate_backup(&bundle(json!({
        "local_storage": { "gb_huge": oversized }
    })))?;
    checks.check(
        !clean.values.contains_key("gb_huge"),
        "a single value over the cap is refused",
    );
    checks.check(clean.rejected == 1, "oversized value is reported");

    let exported = json!({
        "gb_theme": "sentient",
        "gb_setup_complete": "1",
        "gb_chat_history_demo": "[{\"role\":\"user\",\"content\":\"hi\"}]"
    });
    let clean = validate_backup(&bundle(json!({
        "settings": {},
        "local_storage": exported
    })))?;
    checks.check(
        value_str(&clean, "gb_theme") == Some("sentient"),
        "round trip keeps the theme",
    );
    checks.check(
        value_str(&clean, "gb_setup_complete") == Some("1"),
        "round trip keeps setup state",
    );
    checks.check(
        value_str(&clean, "gb_chat_history_demo").is_some(),
        "round trip keeps chat history",
    );
    checks.check(
        !clean.values.contains_key("gb-access-token"),
        "round trip never restores the live token",
    );

    checks.finish("data_export_import")
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_export_import_ports_all_assertions() -> Result<(), String> {
        let root = crate::batch_03::util::find_root();
        super::run(&root)
    }
}
