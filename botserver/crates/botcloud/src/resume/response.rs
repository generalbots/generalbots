//! JSON response envelopes for resumable signup (#4230).

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};

use super::store::AttemptRow;
use super::rules::build_public_status;

pub(crate) fn json_response(
    status: StatusCode,
    body: Value,
    cookies: Vec<HeaderValue>,
) -> Response {
    let mut response = (status, Json(body)).into_response();
    for cookie in cookies {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

pub(crate) fn public_response_body(attempt: &AttemptRow, now: DateTime<Utc>) -> Value {
    let public = build_public_status(&attempt.snapshot(), now);
    let mut body = match serde_json::to_value(&public) {
        Ok(Value::Object(map)) => Value::Object(map),
        _ => json!({}),
    };
    if let Some(map) = body.as_object_mut() {
        map.insert("status".to_string(), json!("ok"));
    }
    body
}

pub(crate) fn signup_response_body(attempt: &AttemptRow, now: DateTime<Utc>) -> Value {
    let mut body = public_response_body(attempt, now);
    if let Some(map) = body.as_object_mut() {
        map.insert(
            "account".to_string(),
            json!({"email": &attempt.email, "name": &attempt.display_name}),
        );
        if let Some(org_id) = attempt.org_id {
            map.insert("org_id".to_string(), json!(org_id));
        }
        if let Some(branch_id) = attempt.branch_id {
            map.insert("branch_id".to_string(), json!(branch_id));
        }
        if let Some(bot_id) = attempt.bot_id {
            map.insert("bot_id".to_string(), json!(bot_id));
        }
        if let Some(contact_id) = attempt.contact_id {
            map.insert("contact_id".to_string(), json!(contact_id));
        }
        if let Some(subscription_id) = attempt.subscription_id {
            map.insert("subscription_id".to_string(), json!(subscription_id));
        }
        if let Some(bucket) = &attempt.bucket {
            map.insert("bucket".to_string(), json!(bucket));
        }
        if let Some(provider_id) = attempt.provider_id {
            map.insert("provider_id".to_string(), json!(provider_id));
        }
        if let Some(provider_slug) = &attempt.provider_slug {
            map.insert("provider_slug".to_string(), json!(provider_slug));
        }
        if let Some(customer_account_id) = attempt.customer_account_id {
            map.insert("customer_account_id".to_string(), json!(customer_account_id));
        }
    }
    body
}

pub(crate) fn error_response_with_public(
    attempt: &AttemptRow,
    now: DateTime<Utc>,
    status: StatusCode,
    code: &str,
    message: &str,
    retryable: bool,
    cookies: Vec<HeaderValue>,
) -> Response {
    let mut body = public_response_body(attempt, now);
    if let Some(map) = body.as_object_mut() {
        map.insert("status".to_string(), json!("error"));
        map.insert("error".to_string(), json!(code));
        map.insert("message".to_string(), json!(message));
        map.insert("retryable".to_string(), json!(retryable));
    }
    json_response(status, body, cookies)
}
