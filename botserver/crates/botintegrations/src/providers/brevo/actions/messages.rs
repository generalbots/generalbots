//! Brevo action request builders and response shaping (#4793).

use serde_json::{json, Map, Value};

use super::super::client::{self, BrevoRequest};
use super::BrevoAction;
use super::validate::{
    optional_email, optional_offset, optional_positive_int, required_alias, validate_body,
    validate_date, validate_domain, validate_email, validate_message_id, validate_sort,
    validate_subject,
};
use crate::providers::rest_client;
use crate::providers::{redact_credentials, ActionOutcome};

const MAX_LIST_ITEMS: usize = 25;
const DEFAULT_LIST_LIMIT: usize = 50;
const MAX_LIST_LIMIT: usize = 100;

pub(super) fn messages_list(api_key: &str, params: &Value) -> Result<BrevoRequest, String> {
    let limit = rest_client::bounded_limit(params, "limit", DEFAULT_LIST_LIMIT, MAX_LIST_LIMIT)?;
    let mut url = client::origin("/smtp/emails");
    rest_client::push_url_query_pair(&mut url, "limit", &limit.to_string());
    if let Some(offset) = optional_offset(params)? {
        rest_client::push_url_query_pair(&mut url, "offset", &offset.to_string());
    }
    if let Some(email) = optional_email(params, "email")? {
        rest_client::push_url_query_pair(&mut url, "email", &email);
    }
    if let Some(message_id) = rest_client::optional_text(params, "message_id", 200)? {
        rest_client::push_url_query_pair(&mut url, "messageId", &message_id);
    }
    if let Some(template_id) = optional_positive_int(params, "template_id")? {
        rest_client::push_url_query_pair(&mut url, "templateId", &template_id.to_string());
    }
    if let Some(date_from) = validate_date(params, "date_from")? {
        rest_client::push_url_query_pair(&mut url, "startDate", &date_from);
    }
    if let Some(date_to) = validate_date(params, "date_to")? {
        rest_client::push_url_query_pair(&mut url, "endDate", &date_to);
    }
    if let Some(sort) = validate_sort(params)? {
        rest_client::push_url_query_pair(&mut url, "sort", &sort);
    }
    Ok(client::json_request(
        reqwest::Method::GET,
        url,
        Some(api_key),
        None,
    ))
}

pub(super) fn messages_get(api_key: &str, params: &Value) -> Result<BrevoRequest, String> {
    let raw = required_alias(
        params,
        &["resource_id", "uuid", "id", "message_id"],
        128,
        "resource_id",
    )?;
    let id = validate_message_id(&raw)?;
    let url = client::origin(&format!("/smtp/emails/{}", urlencoding::encode(&id)));
    Ok(client::json_request(
        reqwest::Method::GET,
        url,
        Some(api_key),
        None,
    ))
}

pub(super) fn domains_list(api_key: &str) -> BrevoRequest {
    client::json_request(
        reqwest::Method::GET,
        client::origin("/senders/domains"),
        Some(api_key),
        None,
    )
}

fn address_object(value: &Value, field: &str) -> Result<(String, Option<String>), String> {
    match value {
        Value::String(text) => Ok((validate_email(text, field)?, None)),
        Value::Object(object) => {
            let email = object
                .get("email")
                .and_then(Value::as_str)
                .ok_or_else(|| rest_client::invalid(format!("{field}.email is required")))?;
            let email = validate_email(email, &format!("{field}.email"))?;
            let name = object
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| {
                    name.chars()
                        .filter(|ch| !ch.is_control())
                        .take(200)
                        .collect::<String>()
                })
                .filter(|name| !name.is_empty());
            Ok((email, name))
        }
        _ => Err(rest_client::invalid(format!(
            "{field} must be an email string or object"
        ))),
    }
}

fn sender_from_params(params: &Value) -> Result<(String, Option<String>), String> {
    if let Some(value) = params.get("sender") {
        if !value.is_null() {
            return address_object(value, "sender");
        }
    }
    if let Some(value) = params.get("from") {
        if !value.is_null() {
            return address_object(value, "from");
        }
    }
    if let Some(email) = rest_client::optional_text(params, "from_email", 320)? {
        let email = validate_email(&email, "from_email")?;
        let name = rest_client::optional_text(params, "sender_name", 200)?;
        return Ok((email, name));
    }
    Err(rest_client::invalid("sender is required".to_string()))
}

fn recipients_from_params(params: &Value) -> Result<Vec<Value>, String> {
    let Some(value) = params.get("to") else {
        return Err(rest_client::invalid("to is required".to_string()));
    };
    let entries: Vec<&Value> = match value {
        Value::String(_) | Value::Object(_) => vec![value],
        Value::Array(items) if !items.is_empty() => items.iter().collect(),
        _ => {
            return Err(rest_client::invalid(
                "to must be a recipient string or non-empty list".to_string(),
            ))
        }
    };
    let mut recipients = Vec::with_capacity(entries.len());
    for entry in entries {
        let (email, name) = address_object(entry, "to")?;
        let mut item = Map::new();
        item.insert("email".to_string(), json!(email));
        if let Some(name) = name {
            item.insert("name".to_string(), json!(name));
        }
        recipients.push(Value::Object(item));
    }
    Ok(recipients)
}

fn flat_payload(params: &Value) -> Result<Value, String> {
    let (sender_email, sender_name) = sender_from_params(params)?;
    let sender_name = match sender_name {
        Some(name) => Some(name),
        None => rest_client::optional_text(params, "sender_name", 200)?,
    };
    let to = recipients_from_params(params)?;
    let subject = params
        .get("subject")
        .and_then(Value::as_str)
        .ok_or_else(|| rest_client::invalid("subject is required".to_string()))?;
    let subject = validate_subject(subject)?;
    let body = params
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(|| rest_client::invalid("body is required".to_string()))?;
    let body = validate_body(body, "body")?;
    let html = match params.get("html") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(validate_body(text, "html")?),
        Some(_) => return Err(rest_client::invalid("html must be a string".to_string())),
    };
    let mut sender = Map::new();
    sender.insert("email".to_string(), json!(sender_email));
    if let Some(name) = sender_name {
        let name = validate_body(&name, "sender_name")?;
        if name.chars().count() > 200 {
            return Err(rest_client::invalid(
                "sender_name must be at most 200 characters".to_string(),
            ));
        }
        sender.insert("name".to_string(), json!(name));
    }
    let mut payload = Map::new();
    payload.insert("sender".to_string(), Value::Object(sender));
    payload.insert("to".to_string(), Value::Array(to));
    payload.insert("subject".to_string(), json!(subject));
    payload.insert("textContent".to_string(), json!(body));
    if let Some(html) = html {
        payload.insert("htmlContent".to_string(), json!(html));
    }
    if let Some(reply_to) = optional_email(params, "reply_to")? {
        payload.insert("replyTo".to_string(), json!({ "email": reply_to }));
    }
    Ok(Value::Object(payload))
}

fn envelope_payload(data: &Map<String, Value>, params: &Value) -> Result<Value, String> {
    let mut combined = data.clone();
    for key in [
        "to",
        "subject",
        "sender",
        "from",
        "from_email",
        "sender_name",
        "html",
        "reply_to",
    ] {
        if !combined.contains_key(key) {
            if let Some(value) = params.get(key) {
                combined.insert(key.to_string(), value.clone());
            }
        }
    }
    if !combined.contains_key("body") {
        if let Some(body) = data
            .get("textContent")
            .or_else(|| data.get("text"))
            .and_then(Value::as_str)
        {
            combined.insert("body".to_string(), json!(body));
        }
    }
    if !combined.contains_key("html") {
        if let Some(html) = data.get("htmlContent").and_then(Value::as_str) {
            combined.insert("html".to_string(), json!(html));
        }
    }
    let explicit_text = combined.contains_key("body");
    if !explicit_text {
        if let Some(html) = combined.get("html").and_then(Value::as_str) {
            combined.insert("body".to_string(), json!(html));
        }
    }
    let combined = Value::Object(combined);
    let mut payload = match flat_payload(&combined)? {
        Value::Object(map) => map,
        _ => {
            return Err(rest_client::invalid(
                "data must shape an email object".to_string(),
            ))
        }
    };
    if !explicit_text {
        payload.remove("textContent");
    }
    if let Some(reply_to) = data.get("replyTo").and_then(Value::as_str) {
        let email = validate_email(reply_to, "data.replyTo")?;
        payload.insert("replyTo".to_string(), json!({ "email": email }));
    }
    Ok(Value::Object(payload))
}

pub(super) fn messages_send(api_key: &str, params: &Value) -> Result<BrevoRequest, String> {
    let payload = match params.get("data") {
        Some(Value::Object(data)) => envelope_payload(data, params)?,
        Some(Value::Null) | None => flat_payload(params)?,
        Some(_) => return Err(rest_client::invalid("data must be a JSON object".to_string())),
    };
    Ok(client::json_request(
        reqwest::Method::POST,
        client::origin("/smtp/email"),
        Some(api_key),
        Some(payload),
    ))
}

pub(super) fn domains_delete(api_key: &str, params: &Value) -> Result<BrevoRequest, String> {
    let raw = required_alias(
        params,
        &["domain_name", "resource_id", "domain", "id"],
        253,
        "domain_name",
    )?;
    let domain = validate_domain(&raw)?;
    let url = client::origin(&format!(
        "/senders/domains/{}",
        urlencoding::encode(&domain)
    ));
    Ok(client::json_request(
        reqwest::Method::DELETE,
        url,
        Some(api_key),
        None,
    ))
}

fn cap_lists(value: Value) -> (Value, bool) {
    match value {
        Value::Array(items) => {
            let mut truncated = items.len() > MAX_LIST_ITEMS;
            let capped: Vec<Value> = items
                .into_iter()
                .take(MAX_LIST_ITEMS)
                .map(|item| {
                    let (capped, nested) = cap_lists(item);
                    truncated = truncated || nested;
                    capped
                })
                .collect();
            (Value::Array(capped), truncated)
        }
        Value::Object(map) => {
            let mut out = Map::new();
            let mut truncated = false;
            for (key, item) in map {
                let (capped, nested) = cap_lists(item);
                truncated = truncated || nested;
                out.insert(key, capped);
            }
            (Value::Object(out), truncated)
        }
        other => (other, false),
    }
}

pub(crate) fn shape_outcome(
    action: BrevoAction,
    status: u16,
    body: &[u8],
) -> ActionOutcome {
    let parsed: Option<Value> = if body.is_empty() {
        None
    } else {
        serde_json::from_slice(body).ok()
    };
    let (data, truncated) = match parsed {
        Some(value) => cap_lists(value),
        None if matches!(action, BrevoAction::DomainsDelete) => {
            (json!({ "deleted": true, "status": status }), false)
        }
        None => (Value::Null, false),
    };
    let count_suffix = match action {
        BrevoAction::MessagesList => data
            .get("transactionalEmails")
            .or_else(|| data.get("emails"))
            .and_then(Value::as_array)
            .map(|items| format!(" {} items", items.len()))
            .unwrap_or_default(),
        BrevoAction::DomainsList => data
            .get("domains")
            .and_then(Value::as_array)
            .map(|items| format!(" {} domains", items.len()))
            .unwrap_or_default(),
        _ => String::new(),
    };
    ActionOutcome {
        summary: format!("{}{} (status {status})", action.summary(), count_suffix),
        data: redact_credentials(&data),
        truncated,
    }
}
