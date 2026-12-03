//! `POST` / `PUT` / `PATCH` / `DELETE HTTP` / `GRAPHQL` request execution.
//!
//! Split out of the registration module so every path that talks to a
//! caller-supplied URL goes through [`super::send_user_request`] (#3176).

use super::*;

/// Executes one HTTP request and renders the (bounded) result for BASIC.
///
/// The URL comes from the bot script or the model, so it is never trusted:
/// [`send_user_request`] runs the SSRF policy before any socket is opened and
/// refuses redirects. Only a capped body reaches the chat.
pub(crate) async fn execute_http_request(
    method: Method,
    url: &str,
    body: Option<Value>,
    custom_headers: Option<HashMap<String, String>>,
) -> Result<Value, Box<dyn Error + Send + Sync>> {
    let mut headers = HeaderMap::new();

    HTTP_HEADERS.with(|h| {
        for (name, value) in h.borrow().iter() {
            if let (Ok(header_name), Ok(header_value)) = (
                HeaderName::try_from(name.as_str()),
                HeaderValue::try_from(value.as_str()),
            ) {
                headers.insert(header_name, header_value);
            }
        }
    });

    if let Some(custom) = custom_headers {
        for (name, value) in custom {
            if let (Ok(header_name), Ok(header_value)) = (
                HeaderName::try_from(name.as_str()),
                HeaderValue::try_from(value.as_str()),
            ) {
                headers.insert(header_name, header_value);
            }
        }
    }

    if body.is_some() && !headers.contains_key("content-type") {
        headers.insert(
            reqwest::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }

    let payload = match body {
        Some(data) => Some(
            serde_json::to_vec(&data).map_err(|e| Box::new(e) as Box<dyn Error + Send + Sync>)?,
        ),
        None => None,
    };

    let response = send_user_request(method.clone(), url, headers, payload)
        .await
        .map_err(|e| {
            log::warn!(
                "HTTP {method} refused for {url} ({}): {}",
                e.kind().as_str(),
                e.detail()
            );
            Box::new(e) as Box<dyn Error + Send + Sync>
        })?;

    let (body_text, truncated) = bounded_text(&response.body, response.truncated);
    let body_value: Value = serde_json::from_str(&body_text).unwrap_or(Value::String(body_text));

    let status_text = reqwest::StatusCode::from_u16(response.status)
        .ok()
        .and_then(|status| status.canonical_reason())
        .unwrap_or_default();

    trace!(
        "HTTP {method} request to {url} completed with status: {}",
        response.status
    );

    Ok(json!({
        "status": response.status,
        "statusText": status_text,
        "headers": response.headers,
        "data": body_value,
        "truncated": truncated
    }))
}
