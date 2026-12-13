//! Turns editor payloads into the three representations a signature keeps
//! (#3484): editable source, guided design and delivered output.

use axum::{http::StatusCode, Json};
use serde_json::{json, Map, Value};

use crate::signature_design::{
    design_html, design_text, prepare_jpeg, sanitize_design, sanitize_svg, DesignError,
    PreparedImage,
};
use crate::signature_vector::sanitize_output_html;

/// One error shape for every signature handler: a stable code the editor
/// translates plus a readable fallback.
pub fn design_error(error: &DesignError) -> (StatusCode, Json<Value>) {
    let code = error.0.clone();
    let fallback = if code.starts_with("signature-image-") {
        "The signature image could not be accepted."
    } else if code.starts_with("signature-source-") {
        "The signature source contains unsupported or external content."
    } else {
        "The signature design is not valid."
    };
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "success": false,
            "error_code": code,
            "error": fallback,
        })),
    )
}

/// Validated signature content ready for INSERT/UPDATE.
#[derive(Debug, Clone)]
pub struct PreparedSignature {
    pub source_svg: String,
    pub design_json: Value,
    pub account_scope: Value,
    pub content_html: String,
    pub content_plain: String,
    pub image_cid: Option<String>,
    pub image_alt: Option<String>,
    pub image_jpeg: Option<Vec<u8>>,
}

/// Account scope: an empty `accounts` list means every mailbox.
pub fn sanitize_scope(input: Option<&Value>) -> Value {
    let mut out = Map::new();
    let accounts = input
        .and_then(|value| value.get("accounts"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|id| {
                    !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
                })
                .take(32)
                .map(|id| json!(id))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    out.insert("accounts".to_string(), Value::Array(accounts));
    out.insert(
        "use_new".to_string(),
        json!(input
            .and_then(|value| value.get("use_new"))
            .and_then(Value::as_bool)
            .unwrap_or(true)),
    );
    out.insert(
        "use_reply".to_string(),
        json!(input
            .and_then(|value| value.get("use_reply"))
            .and_then(Value::as_bool)
            .unwrap_or(true)),
    );
    Value::Object(out)
}

fn prepared_image(
    jpeg: Option<&str>,
    background: Option<&str>,
    alt: Option<&str>,
) -> Result<Option<PreparedImage>, DesignError> {
    match jpeg {
        Some(encoded) if !encoded.trim().is_empty() => prepare_jpeg(
            encoded,
            background.unwrap_or("#ffffff"),
            alt.unwrap_or(""),
            None,
        )
        .map(Some),
        _ => Ok(None),
    }
}

/// Builds a signature from an editor payload. `content_html` is kept for older
/// clients: when no guided design is present it is sanitised and delivered
/// as-is, without an inline image.
pub fn prepare(payload: &SignaturePayload<'_>) -> Result<PreparedSignature, DesignError> {
    let design = sanitize_design(payload.design.unwrap_or(&Value::Null))?;
    let source_svg = match payload.source_svg {
        Some(source) if !source.trim().is_empty() => sanitize_svg(source)?.markup,
        _ => String::new(),
    };
    prepare_with_design(payload, design, source_svg)
}

fn prepare_with_design(
    payload: &SignaturePayload<'_>,
    mut design: Value,
    source_svg: String,
) -> Result<PreparedSignature, DesignError> {
    let image = prepared_image(
        payload.image_jpeg_base64,
        payload.image_background,
        payload.image_alt,
    )?;
    // The HTML and the inline part must describe the image with the same text.
    if let (Some(prepared), Some(object)) = (image.as_ref(), design.as_object_mut()) {
        object.insert("logo_alt".to_string(), Value::String(prepared.alt.clone()));
    }
    let content_id = image.as_ref().map(|prepared| prepared.content_id.clone());
    let html = match payload.content_html {
        Some(html) if !html.trim().is_empty() => sanitize_output_html(html)?,
        _ if design != Value::Null
            && design
                .as_object()
                .map(|map| !map.is_empty())
                .unwrap_or(false) =>
        {
            design_html(&design, content_id.as_deref())
        }
        _ => return Err(DesignError("signature-design-required".to_string())),
    };
    let plain = match payload.content_plain {
        Some(plain) if !plain.trim().is_empty() => plain.trim().to_string(),
        _ => design_text(&design, ""),
    };
    let image_alt = image.as_ref().map(|prepared| prepared.alt.clone());
    Ok(PreparedSignature {
        source_svg,
        design_json: design,
        account_scope: sanitize_scope(payload.account_scope),
        content_html: html,
        content_plain: plain,
        image_cid: content_id,
        image_alt,
        image_jpeg: image.map(|prepared| prepared.jpeg),
    })
}

/// Fields shared by create and update.
#[derive(Debug, Clone, Default)]
pub struct SignaturePayload<'a> {
    pub source_svg: Option<&'a str>,
    pub design: Option<&'a Value>,
    pub account_scope: Option<&'a Value>,
    pub content_html: Option<&'a str>,
    pub content_plain: Option<&'a str>,
    pub image_jpeg_base64: Option<&'a str>,
    pub image_background: Option<&'a str>,
    pub image_alt: Option<&'a str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_defaults_to_everything() {
        let scope = sanitize_scope(None);
        assert_eq!(scope.get("use_new").and_then(Value::as_bool), Some(true));
        assert_eq!(scope.get("use_reply").and_then(Value::as_bool), Some(true));
        assert_eq!(
            scope
                .get("accounts")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(0)
        );
    }

    #[test]
    fn scope_keeps_only_account_ids() {
        let scope = sanitize_scope(Some(&json!({
            "accounts": ["4f0c1f24-0000-0000-0000-000000000000", "not an id"],
            "use_reply": false
        })));
        let accounts = scope
            .get("accounts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert_eq!(accounts.len(), 1);
        assert_eq!(scope.get("use_reply").and_then(Value::as_bool), Some(false));
    }

    #[test]
    fn design_builds_output_and_plain_text() {
        let design = json!({
            "name": "Ana",
            "role": "Operations",
            "email": "ana@example.com",
            "links": [{ "label": "Site", "href": "https://example.com" }]
        });
        let payload = SignaturePayload {
            design: Some(&design),
            ..SignaturePayload::default()
        };
        let prepared = prepare(&payload).expect("valid design");
        assert!(prepared.content_html.contains("Ana"));
        assert!(prepared.content_plain.contains("ana@example.com"));
        assert!(prepared.image_jpeg.is_none());
    }

    #[test]
    fn rejects_active_output_html() {
        let payload = SignaturePayload {
            content_html: Some("<script>alert(1)</script>"),
            ..SignaturePayload::default()
        };
        assert!(prepare(&payload).is_err());
    }
}
