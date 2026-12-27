//! Official Mailjet API adapter (#4794).
//!
//! HTTP Basic uses the API Key as username and the API Secret as password;
//! both stay in the Vault envelope and never enter URLs, summaries or LLM-safe
//! metadata. Provider responses pass through the shared credential redactor in
//! `invoke_registered` before reaching callers. Covered verbs:
//! `messages.list`, `messages.get`, `domains.list`, `messages.send` and
//! `domains.delete` under the Mailjet v3 REST and v3.1 Send APIs.

use std::future::Future;
use std::pin::Pin;

use base64::Engine as _;
use serde_json::{json, Map, Value};

use crate::providers::generic::MAX_LIST_ITEMS;
use crate::providers::rest_client::{self, RestRequest, MAX_RESPONSE_BYTES};
use crate::providers::{
    ActionOutcome, LlmSafeAction, LlmSafeParam, ProviderAdapter, ERR_ACTION_NOT_AVAILABLE,
};

/// Official Mailjet API origin (HTTPS only).
pub const MAILJET_API_ORIGIN: &str = "https://api.mailjet.com";

/// Every action implemented by [`MailjetAdapter`], in catalog order.
pub const MAILJET_IMPLEMENTED_ACTIONS: &[&str] = &[
    "mailjet.messages.list",
    "mailjet.messages.get",
    "mailjet.domains.list",
    "mailjet.messages.send",
    "mailjet.domains.delete",
];

const MAX_ID_LEN: usize = 512;
const MAX_EMAIL_LEN: usize = 320;
const MAX_SUBJECT_LEN: usize = 998;
const MAX_BODY_LEN: usize = 1_000_000;
const MAX_NAME_LEN: usize = 200;
const MAX_LIST_LIMIT: usize = 1_000;
const DEFAULT_LIST_LIMIT: usize = 10;

struct MailjetAction {
    key: &'static str,
    summary: &'static str,
    read: bool,
    risk: &'static str,
    requires_approval: bool,
}

const MAILJET_ACTIONS: &[MailjetAction] = &[
    MailjetAction {
        key: "mailjet.messages.list",
        summary: "Listed Mailjet messages.",
        read: true,
        risk: "low",
        requires_approval: false,
    },
    MailjetAction {
        key: "mailjet.messages.get",
        summary: "Read a Mailjet message.",
        read: true,
        risk: "low",
        requires_approval: false,
    },
    MailjetAction {
        key: "mailjet.domains.list",
        summary: "Listed Mailjet sending domains.",
        read: true,
        risk: "low",
        requires_approval: false,
    },
    MailjetAction {
        key: "mailjet.messages.send",
        summary: "Sent a transactional email via Mailjet.",
        read: false,
        risk: "medium",
        requires_approval: true,
    },
    MailjetAction {
        key: "mailjet.domains.delete",
        summary: "Deleted a Mailjet sending domain.",
        read: false,
        risk: "high",
        requires_approval: true,
    },
];

struct BuiltMailjetRequest {
    request: RestRequest,
    summary: &'static str,
    read: bool,
}

/// Mailjet adapter registered in `botintegrations::providers::registry`.
pub struct MailjetAdapter;

impl MailjetAdapter {
    fn find_action(action: &str) -> Option<&'static MailjetAction> {
        MAILJET_ACTIONS.iter().find(|entry| entry.key == action)
    }
}

fn string_param(name: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: "string".to_string(),
        required,
    }
}

fn integer_param(name: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: "integer".to_string(),
        required,
    }
}

fn safe_action(action: &MailjetAction) -> LlmSafeAction {
    let params = match action.key {
        "mailjet.messages.list" | "mailjet.domains.list" => {
            vec![integer_param("limit", false)]
        }
        "mailjet.messages.get" | "mailjet.domains.delete" => {
            vec![string_param("resource_id", true)]
        }
        "mailjet.messages.send" => vec![
            string_param("to", true),
            string_param("subject", true),
            string_param("body", true),
        ],
        _ => Vec::new(),
    };
    LlmSafeAction {
        name: action.key.to_string(),
        summary: action.summary.to_string(),
        params,
        risk: action.risk.to_string(),
        requires_approval: action.requires_approval,
    }
}

fn credential_text<'a>(credentials: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        credentials
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    })
}

fn authorization_header(credentials: &Value) -> Result<String, String> {
    let api_key = credential_text(credentials, &["api_key", "username"]).ok_or_else(|| {
        rest_client::invalid("credential key api_key is missing or empty".to_string())
    })?;
    let api_secret = credential_text(credentials, &["api_secret", "password"]).ok_or_else(
        || rest_client::invalid("credential key api_secret is missing or empty".to_string()),
    )?;
    if api_key.contains(':') {
        return Err(rest_client::invalid(
            "credential key api_key must not contain ':'".to_string(),
        ));
    }
    let raw = format!("{api_key}:{api_secret}");
    Ok(format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(raw)
    ))
}

fn append_limit_query(query: &mut String, params: &Value) -> Result<(), String> {
    match params.get("limit") {
        None | Some(Value::Null) => Ok(()),
        Some(_) => {
            let limit = rest_client::bounded_limit(
                params,
                "limit",
                DEFAULT_LIST_LIMIT,
                MAX_LIST_LIMIT,
            )?;
            rest_client::push_query_pair(query, "Limit", &limit.to_string());
            Ok(())
        }
    }
}

fn with_query(path: &str, query: &str) -> String {
    if query.is_empty() {
        format!("{MAILJET_API_ORIGIN}{path}")
    } else {
        format!("{MAILJET_API_ORIGIN}{path}?{query}")
    }
}

fn validate_email(value: &str, field: &str) -> Result<(), String> {
    let invalid_email = || {
        rest_client::invalid(format!("{field} must be a plain email address"))
    };
    if value.len() > MAX_EMAIL_LEN
        || value.starts_with('@')
        || value.ends_with('@')
        || !value.contains('@')
    {
        return Err(invalid_email());
    }
    if value
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(invalid_email());
    }
    Ok(())
}

fn validate_single_line(value: &str, field: &str) -> Result<(), String> {
    if value
        .chars()
        .any(|character| character == '\r' || character == '\n' || character.is_control())
    {
        return Err(rest_client::invalid(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_message_objects(items: &[Value]) -> Result<(), String> {
    if items.is_empty() {
        return Err(rest_client::invalid(
            "data must contain at least one message".to_string(),
        ));
    }
    if items.iter().any(|item| !item.is_object()) {
        return Err(rest_client::invalid(
            "each message in data must be a JSON object".to_string(),
        ));
    }
    Ok(())
}

fn send_messages_from_data(data: &Value) -> Result<Vec<Value>, String> {
    match data {
        Value::Array(items) => {
            validate_message_objects(items)?;
            Ok(items.clone())
        }
        Value::Object(map) => {
            if let Some(wrapped) = map.get("Messages").or_else(|| map.get("messages")) {
                let Value::Array(items) = wrapped else {
                    return Err(rest_client::invalid(
                        "data.Messages must be a JSON array".to_string(),
                    ));
                };
                validate_message_objects(items)?;
                return Ok(items.clone());
            }
            let single = Value::Object(map.clone());
            Ok(vec![single])
        }
        _ => Err(rest_client::invalid(
            "data must be a JSON object or array".to_string(),
        )),
    }
}

fn build_send_messages(params: &Value, credentials: &Value) -> Result<Vec<Value>, String> {
    if let Some(data) = params.get("data").filter(|value| !value.is_null()) {
        return send_messages_from_data(data);
    }

    let to = rest_client::required_text(params, "to", MAX_EMAIL_LEN)?;
    validate_email(&to, "to")?;
    let subject = rest_client::required_text(params, "subject", MAX_SUBJECT_LEN)?;
    validate_single_line(&subject, "subject")?;
    let body = rest_client::required_text(params, "body", MAX_BODY_LEN)?;

    let mut message = Map::new();
    message.insert("To".to_string(), json!([{ "Email": to }]));

    let from = rest_client::optional_text(params, "from", MAX_EMAIL_LEN)?.or_else(|| {
        credential_text(credentials, &["from_email", "sender_email"]).map(str::to_string)
    });
    if let Some(from) = from {
        validate_email(&from, "from")?;
        let mut sender = Map::new();
        sender.insert("Email".to_string(), Value::String(from));
        if let Some(name) = rest_client::optional_text(params, "from_name", MAX_NAME_LEN)? {
            validate_single_line(&name, "from_name")?;
            sender.insert("Name".to_string(), Value::String(name));
        }
        message.insert("From".to_string(), Value::Object(sender));
    }

    message.insert("Subject".to_string(), Value::String(subject));
    message.insert("TextPart".to_string(), Value::String(body));
    Ok(vec![Value::Object(message)])
}

fn build_request(
    action: &str,
    credentials: &Value,
    params: &Value,
) -> Result<BuiltMailjetRequest, String> {
    let spec = MailjetAdapter::find_action(action)
        .ok_or_else(|| ERR_ACTION_NOT_AVAILABLE.to_string())?;
    if !params.is_object() {
        return Err(rest_client::invalid(
            "params must be a JSON object".to_string(),
        ));
    }

    let authorization = authorization_header(credentials)?;
    let mut headers = vec![
        ("authorization", authorization),
        ("user-agent", "generalbots-botintegrations".to_string()),
    ];
    let mut body = None;
    let method;
    let url;

    match action {
        "mailjet.messages.list" => {
            method = "GET";
            let mut query = String::new();
            append_limit_query(&mut query, params)?;
            url = with_query("/v3/REST/message", &query);
        }
        "mailjet.messages.get" => {
            method = "GET";
            let id = rest_client::required_text(params, "resource_id", MAX_ID_LEN)?;
            url = format!(
                "{MAILJET_API_ORIGIN}/v3/REST/message/{}",
                urlencoding::encode(&id)
            );
        }
        "mailjet.domains.list" => {
            method = "GET";
            let mut query = String::new();
            append_limit_query(&mut query, params)?;
            url = with_query("/v3/REST/domain", &query);
        }
        "mailjet.messages.send" => {
            method = "POST";
            url = format!("{MAILJET_API_ORIGIN}/v3.1/send");
            headers.push(("content-type", "application/json".to_string()));
            let messages = build_send_messages(params, credentials)?;
            let payload = json!({ "Messages": messages });
            body = Some(payload.to_string().into_bytes());
        }
        "mailjet.domains.delete" => {
            method = "DELETE";
            let id = rest_client::required_text(params, "resource_id", MAX_ID_LEN)?;
            url = format!(
                "{MAILJET_API_ORIGIN}/v3/REST/domain/{}",
                urlencoding::encode(&id)
            );
        }
        _ => return Err(ERR_ACTION_NOT_AVAILABLE.to_string()),
    }

    let http_method = reqwest::Method::from_bytes(method.as_bytes())
        .map_err(|_| rest_client::invalid("unsupported method".to_string()))?;
    Ok(BuiltMailjetRequest {
        request: RestRequest {
            method: http_method,
            url,
            headers,
            body,
            response_cap: MAX_RESPONSE_BYTES,
        },
        summary: spec.summary,
        read: spec.read,
    })
}

fn shape_outcome(
    summary: &str,
    read: bool,
    status: u16,
    body: &[u8],
) -> ActionOutcome {
    let parsed: Option<Value> = serde_json::from_slice(body).ok();
    let (data, truncated) = match parsed {
        Some(Value::Array(items)) if items.len() > MAX_LIST_ITEMS => (
            Value::Array(items[..MAX_LIST_ITEMS].to_vec()),
            true,
        ),
        Some(Value::Object(mut map)) => {
            let mut truncated = false;
            for value in map.values_mut() {
                if let Value::Array(items) = value {
                    if items.len() > MAX_LIST_ITEMS {
                        *value = Value::Array(items[..MAX_LIST_ITEMS].to_vec());
                        truncated = true;
                    }
                }
            }
            (Value::Object(map), truncated)
        }
        Some(other) => (other, false),
        None => (Value::Null, false),
    };
    let count_suffix = match (&data, read) {
        (Value::Array(items), true) => format!(" {} items", items.len()),
        _ => String::new(),
    };
    ActionOutcome {
        summary: format!("{summary}{count_suffix} (status {status})"),
        data,
        truncated,
    }
}

impl ProviderAdapter for MailjetAdapter {
    fn provider(&self) -> &'static str {
        "mailjet"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        MAILJET_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        MAILJET_ACTIONS.iter().map(safe_action).collect()
    }

    fn invoke<'a>(
        &'a self,
        action: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move {
            let BuiltMailjetRequest {
                request,
                summary,
                read,
            } = build_request(action, credentials, params)?;
            let response = rest_client::send(request).await?;
            response.require_success(summary)?;
            Ok(shape_outcome(summary, read, response.status, &response.body))
        })
    }
}

#[cfg(test)]
mod tests;
