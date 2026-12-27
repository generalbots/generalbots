//! Local fixture attachments stored with a message (#4752).
//!
//! The sample tenant has no external IMAP server. Seeded messages therefore
//! carry attachment metadata and bytes under the `local_attachments` key of
//! `email_messages.flags` (an object; a synced message stores an array of IMAP
//! flags). The same download route and reader buttons serve both sources.

use diesel::prelude::*;
use diesel::sql_types::Jsonb;
use serde_json::Value;
use std::fmt::Write;
use uuid::Uuid;

use crate::attachments::{format_size, MailAttachment};
use crate::models::DbPool;

#[derive(diesel::QueryableByName)]
struct FlagsRow {
    #[diesel(sql_type = Jsonb)]
    flags: Value,
}

struct LocalAttachment {
    attachment: MailAttachment,
    bytes: Vec<u8>,
}

fn parse_local(flags: &Value) -> Vec<LocalAttachment> {
    let Some(items) = flags.get("local_attachments").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for item in items {
        let filename = match item.get("filename").and_then(Value::as_str) {
            Some(value) if !value.trim().is_empty() => value.trim().to_string(),
            _ => continue,
        };
        let mime = item
            .get("mime")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("application/octet-stream")
            .to_string();
        let Some(content) = item.get("content").and_then(Value::as_str) else {
            continue;
        };
        let bytes = content.as_bytes().to_vec();
        let index = found.len();
        found.push(LocalAttachment {
            attachment: MailAttachment {
                index,
                filename,
                mime,
                size: bytes.len(),
            },
            bytes,
        });
    }
    found
}

fn load_flags(
    pool: &DbPool,
    account_id: Uuid,
    folder: &str,
    uid: i64,
) -> Result<Option<Value>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
    diesel::sql_query(
        "SELECT flags FROM email_messages \
         WHERE account_id = $1 AND LOWER(folder) = LOWER($2) AND uid = $3 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .bind::<diesel::sql_types::Text, _>(folder)
    .bind::<diesel::sql_types::BigInt, _>(uid)
    .get_result::<FlagsRow>(&mut conn)
    .optional()
    .map(|row| row.map(|found| found.flags))
    .map_err(|error| format!("Local attachment query failed: {error}"))
}

/// Attachment names and sizes for a locally seeded message.
pub fn list_local(
    pool: &DbPool,
    account_id: Uuid,
    folder: &str,
    uid: i64,
) -> Result<Vec<MailAttachment>, String> {
    let Some(flags) = load_flags(pool, account_id, folder, uid)? else {
        return Ok(Vec::new());
    };
    Ok(parse_local(&flags)
        .into_iter()
        .map(|item| item.attachment)
        .collect())
}

/// One locally seeded attachment with its bytes.
pub fn fetch_local(
    pool: &DbPool,
    account_id: Uuid,
    folder: &str,
    uid: i64,
    index: usize,
) -> Result<Option<(MailAttachment, Vec<u8>)>, String> {
    let Some(flags) = load_flags(pool, account_id, folder, uid)? else {
        return Ok(None);
    };
    let found = parse_local(&flags)
        .into_iter()
        .find(|item| item.attachment.index == index);
    Ok(found.map(|item| (item.attachment, item.bytes)))
}

/// Forward metadata for the message's `data-forward-*` attributes.
pub fn forward_attributes(has_attachments: bool, attachments: &[MailAttachment]) -> String {
    if attachments.is_empty() {
        if has_attachments {
            return String::from(r#" data-forward-has-attachments="1""#);
        }
        return String::new();
    }
    let names = attachments
        .iter()
        .map(|attachment| attachment.filename.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#" data-forward-has-attachments="1" data-forward-attachments="{}""#,
        botsecurity_core::validation::sanitize_html(&names)
    )
}

/// Download buttons for one message in the conversation pane.
pub fn render_buttons_html(message_id: Uuid, attachments: &[MailAttachment]) -> String {
    if attachments.is_empty() {
        return String::new();
    }
    let mut html = String::from(r#"<div class="mail-attachments">"#);
    for attachment in attachments {
        let name = botsecurity_core::validation::sanitize_html(&attachment.filename);
        let size = botsecurity_core::validation::sanitize_html(&format_size(attachment.size));
        if let Err(error) = write!(
            html,
            r##"<button type="button" class="mail-attachment" data-email-id="{message_id}" data-attachment-index="{index}" data-attachment-name="{name}" data-i18n-aria-label="mail-download-attachment" aria-label="Download {name}"><span class="mail-attachment-name">{name}</span><span class="mail-attachment-size">{size}</span></button>"##,
            index = attachment.index,
        ) {
            log::warn!("Failed to render attachment button: {error}");
        }
    }
    html.push_str("</div>");
    html
}

#[cfg(test)]
mod tests {
    use super::{parse_local, render_buttons_html};
    use crate::attachments::MailAttachment;
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn local_fixture_parses_named_attachments() {
        let flags = json!({
            "local_attachments": [{
                "filename": "Q3-summary.txt",
                "mime": "text/plain",
                "content": "Quarterly summary"
            }]
        });
        let parsed = parse_local(&flags);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].attachment.filename, "Q3-summary.txt");
        assert_eq!(parsed[0].attachment.size, "Quarterly summary".len());
        assert_eq!(parsed[0].bytes, b"Quarterly summary");
    }

    #[test]
    fn local_fixture_ignores_synced_flag_arrays() {
        assert!(parse_local(&json!(["Seen", "Answered"])).is_empty());
    }

    #[test]
    fn attachment_buttons_are_downloadable_and_named() {
        let id = Uuid::nil();
        let html = render_buttons_html(
            id,
            &[MailAttachment {
                index: 0,
                filename: "note.txt".to_string(),
                mime: "text/plain".to_string(),
                size: 12,
            }],
        );
        assert!(html.contains("data-email-id=\"00000000-0000-0000-0000-000000000000\""));
        assert!(html.contains("data-attachment-index=\"0\""));
        assert!(html.contains("data-attachment-name=\"note.txt\""));
        assert!(html.contains("mail-download-attachment"));
    }
}
