//! Delivers the stored signature with an outbound message (#3484).
//!
//! The signature output (HTML plus the inline JPEG) is stored once by the
//! editor. This module resolves the signature that applies to a mailbox and
//! the kind of message being sent, appends it exactly once, and hands the
//! caller the bytes for a `multipart/related` inline part. The source vector is
//! never sent: only the bounded JPEG travels, with a `Content-ID` that matches
//! the `cid:` reference in the HTML.

use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid};
use serde_json::Value;
use uuid::Uuid;

use crate::models::AppState;

/// Marker the append step uses to keep reply/draft reopen from stacking a
/// second copy of the same signature.
pub const SIGNATURE_MARKER: &str = "data-gb-signature";

/// What the send path needs to build the inline part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliverySignature {
    pub html: String,
    pub plain: String,
    pub jpeg: Vec<u8>,
    pub content_id: String,
    pub alt: String,
}

#[derive(QueryableByName)]
struct SignatureRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    content_html: String,
    #[diesel(sql_type = Text)]
    content_plain: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    account_scope: Value,
    #[diesel(sql_type = Nullable<Text>)]
    image_cid: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    image_alt: Option<String>,
    #[diesel(sql_type = Nullable<diesel::sql_types::Binary>)]
    image_jpeg: Option<Vec<u8>>,
    #[diesel(sql_type = Nullable<diesel::sql_types::Bool>)]
    is_default: Option<bool>,
}

fn delivery_from(row: SignatureRow) -> DeliverySignature {
    let has_image = row
        .image_jpeg
        .as_ref()
        .map(|bytes| !bytes.is_empty())
        .unwrap_or(false);
    let content_id = row
        .image_cid
        .clone()
        .filter(|cid| !cid.trim().is_empty())
        .unwrap_or_else(|| format!("signature-{}@generalbots", row.id));
    DeliverySignature {
        html: row.content_html,
        plain: row.content_plain,
        jpeg: if has_image {
            row.image_jpeg.unwrap_or_default()
        } else {
            Vec::new()
        },
        content_id,
        alt: row
            .image_alt
            .filter(|alt| !alt.trim().is_empty())
            .unwrap_or_else(|| "Signature".to_string()),
    }
}

fn scope_allows(scope: &Value, account_id: &str, is_reply: bool) -> bool {
    let use_new = scope
        .get("use_new")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let use_reply = scope
        .get("use_reply")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if is_reply && !use_reply {
        return false;
    }
    if !is_reply && !use_new {
        return false;
    }
    match scope.get("accounts") {
        Some(Value::Array(items)) if !items.is_empty() => items
            .iter()
            .filter_map(Value::as_str)
            .any(|candidate| candidate == account_id),
        _ => true,
    }
}

/// Resolves the signature for a reply or a new message. A signature the
/// composer already inserted (its `cid:` appears in `body`) wins; otherwise the
/// user's default signature applies. `None` means no applicable signature.
pub fn for_send(
    state: &AppState,
    user_id: Uuid,
    account_id: Uuid,
    is_reply: bool,
    body: &str,
) -> Option<DeliverySignature> {
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("Mail signature: database pool unavailable: {error}");
            return None;
        }
    };
    let rows: Result<Vec<SignatureRow>, _> = diesel::sql_query(
        "SELECT id, content_html, content_plain, account_scope, \
         image_cid, image_alt, image_jpeg, is_default \
         FROM email_signatures \
         WHERE user_id = $1 AND is_active = true \
         ORDER BY COALESCE(is_default, false) DESC, updated_at DESC",
    )
    .bind::<DieselUuid, _>(user_id)
    .load(&mut conn);
    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("Mail signature lookup failed for user {user_id}: {error}");
            return None;
        }
    };
    let account = account_id.to_string();
    let mut default = None;
    for row in rows {
        if row.content_html.trim().is_empty()
            || !scope_allows(&row.account_scope, &account, is_reply)
        {
            continue;
        }
        let is_default = row.is_default.unwrap_or(false);
        let delivery = delivery_from(row);
        // The composer wraps an inserted signature in SIGNATURE_MARKER; only
        // then is the cid in the body the signature for this message.
        if body.contains(SIGNATURE_MARKER)
            && body.contains(&format!("cid:{}", delivery.content_id))
        {
            return Some(delivery);
        }
        if is_default && default.is_none() {
            default = Some(delivery);
        }
    }
    default
}

/// Appends the plain-text signature once. Used when a message is sent as
/// text; the JPEG would have no `cid:` reference to point at.
pub fn append_plain_once(body: &str, signature: &DeliverySignature) -> String {
    let plain = signature.plain.trim();
    if plain.is_empty() || body.contains(plain) {
        return body.to_string();
    }
    let mut output = body.trim_end().to_string();
    output.push_str("\n\n");
    output.push_str(plain);
    output
}

/// A signature JPEG travels as a `multipart/related` inline part whose
/// `Content-ID` matches the `cid:` reference already present in the HTML.
pub fn inline_attachment(signature: &DeliverySignature) -> Option<lettre::message::SinglePart> {
    if signature.jpeg.is_empty() {
        return None;
    }
    let content_type = lettre::message::header::ContentType::parse("image/jpeg").ok()?;
    Some(
        lettre::message::Attachment::new_inline(signature.content_id.clone())
            .body(signature.jpeg.clone(), content_type),
    )
}

/// Appends the signature once. A body that already carries the marker (the
/// composer inserted it, or a draft was reopened) is left untouched, so a reply
/// never shows two signatures.
pub fn append_once(body: &str, signature: &DeliverySignature) -> String {
    if body.contains(SIGNATURE_MARKER) || signature.html.trim().is_empty() {
        return body.to_string();
    }
    let mut output = body.trim_end().to_string();
    output.push_str("\n<div ");
    output.push_str(SIGNATURE_MARKER);
    output.push_str("=\"1\">");
    output.push_str(&signature.html);
    output.push_str("</div>");
    output
}

/// Marks the default signature of a user so exactly one row can be default.
/// Returns false when the update failed; the caller reports the failure.
pub fn clear_other_defaults(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    keep: Option<Uuid>,
) -> bool {
    let result = match keep {
        Some(id) => diesel::sql_query(
            "UPDATE email_signatures SET is_default = false \
             WHERE user_id = $1 AND is_default = true AND id != $2",
        )
        .bind::<DieselUuid, _>(user_id)
        .bind::<DieselUuid, _>(id)
        .execute(conn),
        None => diesel::sql_query(
            "UPDATE email_signatures SET is_default = false \
             WHERE user_id = $1 AND is_default = true",
        )
        .bind::<DieselUuid, _>(user_id)
        .execute(conn),
    };
    match result {
        Ok(_) => true,
        Err(error) => {
            log::warn!("Mail signature: failed to clear the previous default: {error}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scope_respects_kind_and_accounts() {
        assert!(scope_allows(&json!({}), "acc", false));
        assert!(!scope_allows(&json!({ "use_reply": false }), "acc", true));
        assert!(scope_allows(&json!({ "accounts": ["acc"] }), "acc", false));
        assert!(!scope_allows(
            &json!({ "accounts": ["other"] }),
            "acc",
            false
        ));
    }

    #[test]
    fn append_is_idempotent() {
        let signature = DeliverySignature {
            html: "<p>Ana</p>".to_string(),
            plain: "Ana".to_string(),
            jpeg: Vec::new(),
            content_id: "signature-1@generalbots".to_string(),
            alt: "Signature".to_string(),
        };
        let once = append_once("<p>Hi</p>", &signature);
        let twice = append_once(&once, &signature);
        assert_eq!(once, twice);
        assert_eq!(once.matches(SIGNATURE_MARKER).count(), 1);
    }
}
