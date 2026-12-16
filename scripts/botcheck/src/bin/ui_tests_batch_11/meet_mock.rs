pub const ROOM: &str = "00000000-0000-4000-8000-000000000001";
pub const API: &str = "/api/meet/conversations";
pub const ACCEPT_PATH: &str = "/api/meet/conversations/invites/accept";
pub const PAGE_HTML: &str = "<div id=\"meetTplSlot1\"></div>";

pub fn invites_base(room: &str) -> String {
    format!("{API}/{room}/invites")
}

#[derive(Clone, Debug)]
pub struct MockResponse {
    pub status: u16,
    pub body: Value,
}

impl MockResponse {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

#[derive(Clone, Debug)]
pub struct InviteItem {
    pub id: String,
    pub label: String,
    pub disabled: bool,
}

pub struct MeetMock {
    pub room: String,
    pub allow: bool,
    pub invite: Option<Value>,
    pub requests: Vec<(String, String)>,
    pub accepted: Option<Value>,
    pub created: Option<Value>,
    pub clipboard: String,
}

impl MeetMock {
    pub fn new() -> Self {
        Self {
            room: ROOM.to_string(),
            allow: false,
            invite: None,
            requests: Vec::new(),
            accepted: None,
            created: None,
            clipboard: String::new(),
        }
    }
    pub fn fixture_invite(&self) -> Value {
        json!({
            "id": "fixture",
            "conversation_id": self.room,
            "token": "sample",
            "uses": 0,
            "max_uses": 1,
            "role": "member",
        })
    }
    fn reply(body: Value, status: u16) -> MockResponse {
        MockResponse { status, body }
    }
    pub fn fetch(&mut self, url: &str, method: &str, body: Option<Value>) -> MockResponse {
        let path = pathname(url);
        self.requests.push((path.clone(), method.to_string()));
        if path == ACCEPT_PATH {
            self.accepted = body;
            return Self::reply(json!({"conversation_id": self.room}), 200);
        }
        let base = invites_base(&self.room);
        if method == "GET" {
            if !path.starts_with(&base) {
                return Self::reply(json!({"error_code": "not_found"}), 404);
            }
            return match &self.invite {
                Some(invite) => Self::reply(json!([invite]), 200),
                None => Self::reply(json!([]), 200),
            };
        }
        if method == "DELETE" {
            if !path.ends_with("/fixture") {
                return Self::reply(json!({"error_code": "not_found"}), 404);
            }
            self.invite = None;
            return Self::reply(json!({"ok": true}), 200);
        }
        if !path.ends_with("/invites") {
            return Self::reply(json!({"error_code": "not_found"}), 404);
        }
        self.created = body;
        if !self.allow {
            return Self::reply(json!({"error_code": "not_allowed"}), 403);
        }
        let invite = self.fixture_invite();
        self.invite = Some(invite.clone());
        Self::reply(invite, 200)
    }
}

impl Default for MeetMock {
    fn default() -> Self {
        Self::new()
    }
}

pub fn pathname(url: &str) -> String {
    let without_origin = if let Some(pos) = url.find("://") {
        let rest = &url[pos + 3..];
        match rest.find('/') {
            Some(slash) => &rest[slash..],
            None => "/",
        }
    } else {
        url
    };
    let without_query = without_origin
        .split(['?', '#'])
        .next()
        .unwrap_or(without_origin);
    without_query.to_string()
}

pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let ch = byte as char;
        if ch.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')')
        {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn invite_url(origin: &str, pathname: &str, key: &str, value: &str) -> String {
    format!(
        "{}{}?app=meet#{}={}",
        origin,
        pathname,
        key,
        encode_uri_component(value)
    )
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn parse_time(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "undefined" || trimmed == "null" {
        return None;
    }
    if let Ok(number) = trimmed.parse::<f64>() {
        return Some(number);
    }
    None
}

fn number_from_string(value: &str) -> Value {
    match value.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => {
            if number.fract() == 0.0 && number >= i64::MIN as f64 && number <= i64::MAX as f64 {
                json!(number as i64)
            } else {
                json!(number)
            }
        }
        _ => Value::Null,
    }
}

pub fn message_for_error(code: Option<&str>) -> String {
    let base = "Something went wrong";
    match code {
        Some(code) if !code.is_empty() => format!("{base} ({code})"),
        _ => "Could not create an invitation. Please retry.".to_string(),
    }
}
