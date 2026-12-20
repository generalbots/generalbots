use serde_json::Value;
use std::collections::BTreeMap;

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - (if month <= 2 { 1 } else { 0 });
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let adjusted = month + (if month > 2 { -3 } else { 9 });
    let doy = (153 * adjusted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn parse_time(value: &str) -> Option<i64> {
    if value.len() < 10 {
        return None;
    }
    let year = value.get(0..4)?.parse::<i64>().ok()?;
    let month = value.get(5..7)?.parse::<i64>().ok()?;
    let day = value.get(8..10)?.parse::<i64>().ok()?;
    let mut millis = days_from_civil(year, month, day) * 86_400_000;
    if value.len() >= 19 && value.as_bytes().get(10) == Some(&b'T') {
        let hour = value.get(11..13)?.parse::<i64>().ok()?;
        let minute = value.get(14..16)?.parse::<i64>().ok()?;
        let second = value.get(17..19)?.parse::<i64>().ok()?;
        millis += (hour * 3600 + minute * 60 + second) * 1000;
    }
    Some(millis)
}

pub fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn safe_url(value: &str) -> String {
    let lower = value.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://")
        || (value.starts_with('/') && !value.starts_with("//"))
        || value.starts_with('#')
    {
        value.to_string()
    } else {
        String::new()
    }
}

pub fn default_source_url(origin: &str, origin_id: &str, ids: &[String]) -> String {
    let person = ids.first().map(|id| encode(id)).unwrap_or_default();
    if origin == "tickets" {
        return format!("/#tickets?ticket={}", encode(origin_id));
    }
    if origin == "calendar" {
        return format!("/#calendar?event={}", encode(origin_id));
    }
    if !person.is_empty() {
        return format!(
            "/#xrm/contacts/{person}?activity={}",
            encode(origin_id)
        );
    }
    String::new()
}

#[derive(Clone)]
pub struct Membership {
    pub id: String,
    pub person_id: String,
    pub organization_name: String,
    pub role: String,
    pub valid_from: Option<i64>,
    pub valid_to: Option<i64>,
}

pub fn covers(membership: &Membership, at: Option<i64>) -> bool {
    let at = match at {
        Some(value) => value,
        None => return true,
    };
    if let Some(from) = membership.valid_from {
        if from > at {
            return false;
        }
    }
    if let Some(to) = membership.valid_to {
        if to < at {
            return false;
        }
    }
    true
}

pub fn safe_source_url(value: &str) -> String {
    safe_url(value.trim())
}

pub fn encode_id(value: &str) -> String {
    encode(value)
}

pub fn source_urls(contact: &Value) -> BTreeMap<&'static str, String> {
    let id = match contact.get("id").and_then(Value::as_str) {
        Some(value) => encode(value.trim()),
        None => String::new(),
    };
    let mut urls = BTreeMap::new();
    urls.insert("xrm", "/api/xrm/activities?limit=200".to_string());
    urls.insert("tickets", "/api/tickets?limit=200".to_string());
    urls.insert("calendar", format!("/contacts/{id}/events?limit=100"));
    urls.insert(
        "marketing",
        format!("/api/xrm/revenue/contacts/{id}/timeline"),
    );
    urls
}
