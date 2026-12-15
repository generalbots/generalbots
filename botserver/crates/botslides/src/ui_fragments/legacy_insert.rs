//! Server-side insert path for the legacy (server-rendered) modals.
//!
//! The insert-element modal and its per-type forms are plain HTMX markup: they
//! have to work before `slides/modules/11_insert_dialog.js` adopts them. The
//! old forms posted form fields to `/api/slides/element/add`, which only
//! accepts a JSON body, so a browser without the `json-enc` extension got a
//! 415 and the insert never landed. This module accepts both encodings (the
//! shell's `json-enc` extension sends JSON, a plain HTMX form sends
//! `application/x-www-form-urlencoded`), delegates the edit to the same
//! handler the JSON API uses, and answers with the re-rendered slide plus an
//! out-of-band clear of the modal container. The insert therefore completes
//! without the JavaScript hub.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::HeaderValue;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use crate::auth::SlidesUser;
use crate::storage::DriveOps;
use crate::SlidesState;

/// The refreshed slide is the primary swap target; the modal is cleared with
/// an HTMX out-of-band swap so the legacy flow needs no `afterSlideInsert` JS.
const CLEAR_MODAL: &str = r#"<div id="slides-modal-container" hx-swap-oob="innerHTML"></div>"#;

const NUMERIC_FIELDS: [&str; 14] = [
    "slide_index",
    "position",
    "font_size",
    "rows",
    "cols",
    "x",
    "y",
    "width",
    "height",
    "rotation",
    "stroke_width",
    "strokeWidth",
    "opacity",
    "z_index",
];

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| match byte {
                    b'0'..=b'9' => Some(byte - b'0'),
                    b'a'..=b'f' => Some(byte - b'a' + 10),
                    b'A'..=b'F' => Some(byte - b'A' + 10),
                    _ => None,
                };
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        out.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Accepts the number fields a browser form sends as strings. `wire_element`
/// reads them with `as_f64`/`as_u64`, so leaving `"18"` as a string silently
/// dropped the font size and table dimensions.
fn coerce_number(key: &str, value: &Value) -> Option<Value> {
    if !NUMERIC_FIELDS.contains(&key) {
        return None;
    }
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        _ => return None,
    };
    if let Ok(number) = text.parse::<i64>() {
        return Some(json!(number));
    }
    text.parse::<f64>().ok().map(|number| json!(number))
}

fn normalize(mut map: Map<String, Value>) -> Value {
    if !map.contains_key("presentation_id") {
        if let Some(id) = map.get("id").cloned() {
            map.insert("presentation_id".to_string(), id);
        }
    }
    if !map.contains_key("slide_index") {
        if let Some(slide) = map.get("slide").cloned() {
            map.insert("slide_index".to_string(), slide);
        }
    }
    // The image form names its field `url`; the element API reads `src`.
    if let Some(url) = map.get("url").cloned() {
        map.entry("src".to_string()).or_insert(url);
    }
    let numeric: Vec<(String, Value)> = map
        .iter()
        .filter_map(|(key, value)| coerce_number(key, value).map(|number| (key.clone(), number)))
        .collect();
    for (key, value) in numeric {
        map.insert(key, value);
    }
    Value::Object(map)
}

/// Parses a JSON or `application/x-www-form-urlencoded` body. Both are needed:
/// `#slides-app` carries `hx-ext="json-enc"`, so the same form submits JSON in
/// the shell and urlencoded when the extension is absent.
pub(crate) fn legacy_payload(body: &[u8]) -> Option<Value> {
    if body.is_empty() {
        return None;
    }
    if let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(body) {
        return Some(normalize(map));
    }
    let text = String::from_utf8_lossy(body);
    let mut map = Map::new();
    for pair in text.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(raw_key);
        if key.is_empty() {
            continue;
        }
        let value = percent_decode(raw_value);
        let value = coerce_number(key.as_str(), &Value::String(value.clone()))
            .unwrap_or(Value::String(value));
        map.insert(key, value);
    }
    if map.is_empty() {
        return None;
    }
    Some(normalize(map))
}

fn slide_index_of(value: &Value) -> Option<usize> {
    value
        .get("slide_index")
        .and_then(Value::as_u64)
        .map(|index| index as usize)
}

fn deck_of(value: &Value) -> String {
    value
        .get("presentation_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Retargets the error into the still-open modal instead of replacing the
/// slide the user is editing.
fn modal_error(message: &str) -> Response {
    let mut response = Html(super::err_fragment(message)).into_response();
    response
        .headers_mut()
        .insert("HX-Retarget", HeaderValue::from_static("#slides-modal-container"));
    response
        .headers_mut()
        .insert("HX-Reswap", HeaderValue::from_static("innerHTML"));
    response
}

fn error_message(error: &(StatusCode, Json<Value>)) -> String {
    error
        .1
        .0
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("Insert failed")
        .to_string()
}

/// `POST /suite/slides/forms/insert-apply` — the legacy insert submit.
pub async fn handle_legacy_insert<D: DriveOps + Send + Sync + 'static>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    body: Bytes,
) -> Response {
    let payload = match legacy_payload(&body) {
        Some(payload) => payload,
        None => return modal_error("Insert payload required"),
    };
    let deck = deck_of(&payload);
    if deck.is_empty() {
        return modal_error("A deck id is required for this insert");
    }
    let slide_index = slide_index_of(&payload).unwrap_or(0);

    match crate::handlers::handle_add_element(
        State(state.clone()),
        user.clone(),
        Json(payload),
    )
    .await
    {
        Ok(_) => {}
        Err(error) => return modal_error(&error_message(&error)),
    }

    match super::get_bridge::load_or_blank(&state, &user, &deck, false).await {
        Ok(presentation) => {
            let view = super::sidebars::render_presentation_view(&presentation, slide_index);
            Html(format!("{}{}", view, CLEAR_MODAL)).into_response()
        }
        Err(message) => modal_error(&message),
    }
}

#[cfg(test)]
mod tests {
    use super::legacy_payload;

    #[test]
    fn urlencoded_form_fields_are_normalized() {
        let payload = legacy_payload(
            b"presentation_id=deck-a&slide_index=2&element_type=text&text=Hello+World&font_size=18",
        )
        .expect("payload");
        assert_eq!(payload["presentation_id"], "deck-a");
        assert_eq!(payload["slide_index"], 2);
        assert_eq!(payload["text"], "Hello World");
        assert_eq!(payload["font_size"], 18);
    }

    #[test]
    fn json_body_keeps_the_shell_encoding() {
        let payload = legacy_payload(
            br#"{"presentation_id":"deck-b","slide_index":"1","element_type":"shape","width":"240"}"#,
        )
        .expect("payload");
        assert_eq!(payload["slide_index"], 1);
        assert_eq!(payload["width"], 240);
    }

    #[test]
    fn url_field_feeds_the_image_src() {
        let payload = legacy_payload(
            b"presentation_id=deck&slide_index=0&element_type=image&url=https%3A%2F%2Fexample.test%2Fa.png",
        )
        .expect("payload");
        assert_eq!(payload["src"], "https://example.test/a.png");
    }

    #[test]
    fn empty_body_is_refused() {
        assert!(legacy_payload(b"").is_none());
    }
}
