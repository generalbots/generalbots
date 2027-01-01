//! Typed SendPulse action parameters and provider API request shaping.
//!
//! The five cataloged verbs map to the official SendPulse REST endpoints:
//! `/smtp/emails` (list/send), `/smtp/emails/{id}` (get) and
//! `/smtp/domains` (list/delete). Validation happens before any network call.

use serde_json::{json, Map, Value};

use super::client::{self, SendPulseRequest};
use crate::providers::rest_client;
use crate::providers::{ActionOutcome, LlmSafeAction, LlmSafeParam};

const MAX_LIST_ITEMS: usize = 25;
const MAX_BODY_CHARS: usize = 500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendPulseAction {
    MessagesList,
    MessagesGet,
    DomainsList,
    MessagesSend,
    DomainsDelete,
}

impl SendPulseAction {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "sendpulse.messages.list" | "messages.list" => Some(Self::MessagesList),
            "sendpulse.messages.get" | "messages.get" => Some(Self::MessagesGet),
            "sendpulse.domains.list" | "domains.list" => Some(Self::DomainsList),
            "sendpulse.messages.send" | "messages.send" => Some(Self::MessagesSend),
            "sendpulse.domains.delete" | "domains.delete" => Some(Self::DomainsDelete),
            _ => None,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::MessagesList => "sendpulse.messages.list",
            Self::MessagesGet => "sendpulse.messages.get",
            Self::DomainsList => "sendpulse.domains.list",
            Self::MessagesSend => "sendpulse.messages.send",
            Self::DomainsDelete => "sendpulse.domains.delete",
        }
    }

    fn summary(self) -> &'static str {
        match self {
            Self::MessagesList => "Listed SendPulse email messages.",
            Self::MessagesGet => "Read a SendPulse email message.",
            Self::DomainsList => "Listed SendPulse sender domains.",
            Self::MessagesSend => "Sent an email via SendPulse.",
            Self::DomainsDelete => "Deleted a SendPulse sender domain.",
        }
    }

    pub(crate) fn what(self) -> &'static str {
        match self {
            Self::MessagesList => "SendPulse message list",
            Self::MessagesGet => "SendPulse message read",
            Self::DomainsList => "SendPulse domain list",
            Self::MessagesSend => "SendPulse message send",
            Self::DomainsDelete => "SendPulse domain delete",
        }
    }

    fn is_read(self) -> bool {
        matches!(self, Self::MessagesList | Self::MessagesGet | Self::DomainsList)
    }

    fn safe_action(self) -> LlmSafeAction {
        let (summary, params, risk, requires_approval) = match self {
            Self::MessagesList => (
                "Listed transactional email messages.",
                vec![param("limit", "integer", false)],
                "low",
                false,
            ),
            Self::MessagesGet => (
                "Read a transactional email message.",
                vec![param("resource_id", "string", true)],
                "low",
                false,
            ),
            Self::DomainsList => (
                "Listed sender domains.",
                vec![param("limit", "integer", false)],
                "low",
                false,
            ),
            Self::MessagesSend => (
                "Sent a transactional email through SendPulse.",
                vec![
                    param("to", "string", true),
                    param("subject", "string", true),
                    param("body", "string", true),
                ],
                "medium",
                true,
            ),
            Self::DomainsDelete => (
                "Deleted a SendPulse sender domain.",
                vec![param("resource_id", "string", true)],
                "high",
                true,
            ),
        };
        LlmSafeAction {
            name: self.key().to_string(),
            summary: summary.to_string(),
            params,
            risk: risk.to_string(),
            requires_approval,
        }
    }
}

fn param(name: &str, kind: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: kind.to_string(),
        required,
    }
}

pub(crate) fn safe_actions() -> Vec<LlmSafeAction> {
    [
        SendPulseAction::MessagesList,
        SendPulseAction::MessagesGet,
        SendPulseAction::DomainsList,
        SendPulseAction::MessagesSend,
        SendPulseAction::DomainsDelete,
    ]
    .into_iter()
    .map(SendPulseAction::safe_action)
    .collect()
}

fn required_alias(
    params: &Value,
    keys: &[&str],
    max_len: usize,
    label: &str,
) -> Result<String, String> {
    for key in keys {
        match params.get(*key) {
            None | Some(Value::Null) => continue,
            Some(Value::String(text)) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed.len() > max_len {
                    return Err(rest_client::invalid(format!(
                        "{key} must be at most {max_len} characters"
                    )));
                }
                return Ok(trimmed.to_string());
            }
            Some(Value::Number(number)) => return Ok(number.to_string()),
            Some(_) => {
                return Err(rest_client::invalid(format!("{key} must be a string")));
            }
        }
    }
    Err(rest_client::invalid(format!("{label} is required")))
}

fn optional_offset(params: &Value) -> Result<Option<u64>, String> {
    match params.get("offset") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or_else(|| rest_client::invalid("offset must be a non-negative integer".to_string())),
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            trimmed
                .parse::<u64>()
                .map(Some)
                .map_err(|_| rest_client::invalid("offset must be a non-negative integer".to_string()))
        }
        Some(_) => Err(rest_client::invalid(
            "offset must be a non-negative integer".to_string(),
        )),
    }
}

fn messages_list(token: &str, params: &Value) -> Result<SendPulseRequest, String> {
    let limit = rest_client::bounded_limit(params, "limit", 50, 100)?;
    let mut url = client::origin("/smtp/emails");
    rest_client::push_url_query_pair(&mut url, "limit", &limit.to_string());
    if let Some(offset) = optional_offset(params)? {
        rest_client::push_url_query_pair(&mut url, "offset", &offset.to_string());
    }
    Ok(client::json_request(
        reqwest::Method::GET,
        url,
        Some(token),
        None,
    ))
}

fn messages_get(token: &str, params: &Value) -> Result<SendPulseRequest, String> {
    let id = required_alias(params, &["resource_id", "message_id", "id"], 200, "resource_id")?;
    let url = client::origin(&format!(
        "/smtp/emails/{}",
        urlencoding::encode(&id)
    ));
    Ok(client::json_request(
        reqwest::Method::GET,
        url,
        Some(token),
        None,
    ))
}

fn domains_list(token: &str, params: &Value) -> Result<SendPulseRequest, String> {
    let mut url = client::origin("/smtp/domains");
    if params.get("limit").is_some_and(|value| !value.is_null()) {
        let limit = rest_client::bounded_limit(params, "limit", 50, 100)?;
        rest_client::push_url_query_pair(&mut url, "limit", &limit.to_string());
    }
    if let Some(offset) = optional_offset(params)? {
        rest_client::push_url_query_pair(&mut url, "offset", &offset.to_string());
    }
    Ok(client::json_request(
        reqwest::Method::GET,
        url,
        Some(token),
        None,
    ))
}

fn from_address(params: &Value) -> Result<Option<Value>, String> {
    if let Some(value) = params.get("from") {
        match value {
            Value::Null => {}
            Value::String(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Ok(Some(json!({ "email": trimmed })));
                }
            }
            Value::Object(object) => return Ok(Some(Value::Object(object.clone()))),
            _ => {
                return Err(rest_client::invalid(
                    "from must be a string or JSON object".to_string(),
                ));
            }
        }
    }
    if let Some(email) = rest_client::optional_text(params, "from_email", 320)? {
        let mut address = Map::new();
        address.insert("email".to_string(), json!(email));
        if let Some(name) = rest_client::optional_text(params, "from_name", 200)? {
            address.insert("name".to_string(), json!(name));
        }
        return Ok(Some(Value::Object(address)));
    }
    Ok(None)
}

fn flat_email(params: &Value) -> Result<Value, String> {
    let to = rest_client::required_text(params, "to", 320)?;
    let subject = rest_client::required_text(params, "subject", 998)?;
    let body = rest_client::required_text(params, "body", MAX_BODY_CHARS)?;
    let mut email = Map::new();
    email.insert("subject".to_string(), json!(subject));
    let html = rest_client::optional_text(params, "html", MAX_BODY_CHARS)?;
    let text = rest_client::optional_text(params, "text", MAX_BODY_CHARS)?;
    if let Some(html) = html {
        email.insert("html".to_string(), json!(html));
    }
    if let Some(text) = text {
        email.insert("text".to_string(), json!(text));
    }
    if !email.contains_key("html") && !email.contains_key("text") {
        if body.contains('<') && body.contains('>') {
            email.insert("html".to_string(), json!(body));
        } else {
            email.insert("text".to_string(), json!(body));
        }
    }
    email.insert("to".to_string(), json!([{ "email": to }]));
    if let Some(from) = from_address(params)? {
        email.insert("from".to_string(), from);
    }
    Ok(Value::Object(email))
}

fn validate_email_object(email: &Value) -> Result<(), String> {
    let object = email.as_object().ok_or_else(|| {
        rest_client::invalid("email payload must be a JSON object".to_string())
    })?;
    let to = object
        .get("to")
        .ok_or_else(|| rest_client::invalid("email.to is required".to_string()))?;
    match to {
        Value::Array(items) if !items.is_empty() => Ok(()),
        Value::String(text) if !text.trim().is_empty() => Ok(()),
        Value::Object(_) => Ok(()),
        _ => Err(rest_client::invalid(
            "email.to must contain at least one recipient".to_string(),
        )),
    }
}

fn messages_send(token: &str, params: &Value) -> Result<SendPulseRequest, String> {
    let email = match params.get("data") {
        Some(Value::Object(data)) => match data.get("email") {
            Some(Value::Object(nested)) => Value::Object(nested.clone()),
            _ => Value::Object(data.clone()),
        },
        Some(Value::Null) | None => flat_email(params)?,
        Some(_) => {
            return Err(rest_client::invalid(
                "data must be a JSON object".to_string(),
            ));
        }
    };
    validate_email_object(&email)?;
    let body = json!({ "email": email });
    Ok(client::json_request(
        reqwest::Method::POST,
        client::origin("/smtp/emails"),
        Some(token),
        Some(body),
    ))
}

fn domains_delete(token: &str, params: &Value) -> Result<SendPulseRequest, String> {
    let domain = required_alias(
        params,
        &["resource_id", "domain", "id"],
        253,
        "resource_id",
    )?;
    let url = client::origin(&format!(
        "/smtp/domains/{}",
        urlencoding::encode(&domain)
    ));
    Ok(client::json_request(
        reqwest::Method::DELETE,
        url,
        Some(token),
        None,
    ))
}

pub(crate) fn build_request(
    action: SendPulseAction,
    token: &str,
    params: &Value,
) -> Result<SendPulseRequest, String> {
    match action {
        SendPulseAction::MessagesList => messages_list(token, params),
        SendPulseAction::MessagesGet => messages_get(token, params),
        SendPulseAction::DomainsList => domains_list(token, params),
        SendPulseAction::MessagesSend => messages_send(token, params),
        SendPulseAction::DomainsDelete => domains_delete(token, params),
    }
}

fn cap_value(value: Value) -> (Value, bool) {
    match value {
        Value::Array(items) if items.len() > MAX_LIST_ITEMS => (
            Value::Array(items.into_iter().take(MAX_LIST_ITEMS).collect()),
            true,
        ),
        Value::Object(mut map) => {
            let mut truncated = false;
            for (_key, item) in map.iter_mut() {
                if let Value::Array(items) = item {
                    if items.len() > MAX_LIST_ITEMS {
                        *item = Value::Array(items.iter().take(MAX_LIST_ITEMS).cloned().collect());
                        truncated = true;
                    }
                }
            }
            (Value::Object(map), truncated)
        }
        other => (other, false),
    }
}

pub(crate) fn outcome(action: SendPulseAction, status: u16, body: &[u8]) -> ActionOutcome {
    let parsed = serde_json::from_slice(body).unwrap_or(Value::Null);
    let (data, truncated) = cap_value(parsed);
    let count_suffix = match (&data, action.is_read()) {
        (Value::Array(items), true) => format!(" {} items", items.len()),
        _ => String::new(),
    };
    ActionOutcome {
        summary: format!("{}{} (status {status})", action.summary(), count_suffix),
        data,
        truncated,
    }
}
