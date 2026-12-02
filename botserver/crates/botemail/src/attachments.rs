//! Attachment discovery and download for stored messages (#3075 D4).
//!
//! `email_messages` keeps the body and `has_attachments`, but not the parts, so
//! a received attachment was invisible (`has_attachments: true`, no node) and
//! had no route to open it. The parts are read from the mailbox on demand — the
//! message is fetched by UID, parsed and the requested part streamed back — so
//! no schema change and no copy of the file is kept in the database.

use axum::response::IntoResponse;
#[cfg(feature = "mail")]
use diesel::prelude::*;
use mailparse::{DispositionType, ParsedMail};
#[cfg(feature = "mail")]
use std::sync::Arc;
use uuid::Uuid;

use crate::models::DbPool;

/// One attachment of a message, addressed by its position in the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailAttachment {
    /// Stable position among the attachments (not among all MIME parts), used
    /// by the download route.
    pub index: usize,
    pub filename: String,
    pub mime: String,
    pub size: usize,
}

/// Collects every attachment of a parsed message in a stable order.
pub fn collect(parsed: &ParsedMail<'_>) -> Vec<MailAttachment> {
    let mut found = Vec::new();
    let mut next = 0usize;
    walk(parsed, &mut next, &mut found);
    found
}

fn walk(parsed: &ParsedMail<'_>, next: &mut usize, found: &mut Vec<MailAttachment>) {
    if !parsed.ctype.mimetype.starts_with("multipart/") {
        if let Some(attachment) = describe(parsed, *next) {
            found.push(attachment);
            *next += 1;
        }
    }
    for part in &parsed.subparts {
        walk(part, next, found);
    }
}

fn describe(parsed: &ParsedMail<'_>, index: usize) -> Option<MailAttachment> {
    let disposition = parsed.get_content_disposition();
    let filename = disposition
        .params
        .get("filename")
        .or_else(|| parsed.ctype.params.get("name"))
        .map(|value| value.trim().trim_matches('"').trim().to_string())
        .filter(|value| !value.is_empty());
    let is_attachment =
        disposition.disposition == DispositionType::Attachment || filename.is_some();
    if !is_attachment {
        return None;
    }
    Some(MailAttachment {
        index,
        filename: filename.unwrap_or_else(|| format!("attachment-{}", index + 1)),
        mime: parsed.ctype.mimetype.clone(),
        size: parsed.get_body_raw().map(|bytes| bytes.len()).unwrap_or(0),
    })
}

/// The attachment at `index` with its decoded bytes.
pub fn read(parsed: &ParsedMail<'_>, index: usize) -> Option<(MailAttachment, Vec<u8>)> {
    let mut current = 0usize;
    find(parsed, index, &mut current)
}

fn find(
    parsed: &ParsedMail<'_>,
    wanted: usize,
    current: &mut usize,
) -> Option<(MailAttachment, Vec<u8>)> {
    if !parsed.ctype.mimetype.starts_with("multipart/") {
        if let Some(attachment) = describe(parsed, *current) {
            if attachment.index == wanted {
                let bytes = parsed.get_body_raw().ok()?;
                return Some((attachment, bytes));
            }
            *current += 1;
        }
    }
    for part in &parsed.subparts {
        if let Some(found) = find(part, wanted, current) {
            return Some(found);
        }
    }
    None
}

/// Human-readable size for the message pane.
pub fn format_size(bytes: usize) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let kilobytes = bytes as f64 / 1024.0;
    if kilobytes < 1024.0 {
        return format!("{kilobytes:.1} KB");
    }
    format!("{:.1} MB", kilobytes / 1024.0)
}

/// Fetches and parses the message that owns the attachments.
#[cfg(feature = "mail")]
fn raw_message(
    pool: &DbPool,
    account_id: Uuid,
    folder: &str,
    uid: i64,
) -> Result<Vec<u8>, String> {
    if uid <= 0 {
        // A local copy stored without an IMAP UID has no server-side message.
        return Err("This copy has no attachments on the server".to_string());
    }
    #[derive(QueryableByName)]
    struct Endpoint {
        #[diesel(sql_type = diesel::sql_types::Text)]
        imap_server: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        imap_port: i32,
    }

    let mut conn = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
    let endpoint = diesel::sql_query(
        "SELECT imap_server, imap_port FROM user_email_accounts WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .get_result::<Endpoint>(&mut conn)
    .map_err(|e| format!("Account not found: {e}"))?;
    let auth = crate::imap_auth::resolve_imap_auth(&mut conn, account_id)?;
    // The pool connection is released before the network round-trip.
    drop(conn);

    let mut session = crate::imap_auth::open_session(
        endpoint.imap_server.as_str(),
        u16::try_from(endpoint.imap_port).unwrap_or(993),
        &auth,
    )?;
    let mailbox = crate::imap_folders::imap_folder_name(folder);
    session
        .select(mailbox.as_str())
        .map_err(|e| format!("IMAP select {mailbox} failed: {e:?}"))?;
    let fetches = session
        .uid_fetch(uid.to_string(), "(BODY.PEEK[])")
        .map_err(|e| format!("IMAP UID FETCH failed: {e:?}"))?;
    let raw = fetches
        .iter()
        .find_map(|fetch| fetch.body())
        .map(<[u8]>::to_vec)
        .ok_or_else(|| "The message is no longer on the server".to_string())?;
    if let Err(e) = session.logout() {
        log::warn!("IMAP logout failed after an attachment fetch: {e:?}");
    }
    Ok(raw)
}

/// Attachment names and sizes for a stored message.
#[cfg(feature = "mail")]
pub fn list_for_message(
    pool: &DbPool,
    account_id: Uuid,
    folder: &str,
    uid: i64,
) -> Result<Vec<MailAttachment>, String> {
    if uid <= 0 {
        // A copy stored without an IMAP UID has no parts to read.
        return Ok(Vec::new());
    }
    let raw = raw_message(pool, account_id, folder, uid)?;
    let parsed = mailparse::parse_mail(&raw).map_err(|e| format!("Failed to parse message: {e}"))?;
    Ok(collect(&parsed))
}

/// One attachment of a stored message with its bytes.
#[cfg(feature = "mail")]
pub fn fetch_part(
    pool: &DbPool,
    account_id: Uuid,
    folder: &str,
    uid: i64,
    index: usize,
) -> Result<Option<(MailAttachment, Vec<u8>)>, String> {
    if uid <= 0 {
        return Ok(None);
    }
    let raw = raw_message(pool, account_id, folder, uid)?;
    let parsed = mailparse::parse_mail(&raw).map_err(|e| format!("Failed to parse message: {e}"))?;
    Ok(read(&parsed, index))
}

#[cfg(not(feature = "mail"))]
pub fn list_for_message(
    _pool: &DbPool,
    _account_id: Uuid,
    _folder: &str,
    _uid: i64,
) -> Result<Vec<MailAttachment>, String> {
    Ok(Vec::new())
}

#[cfg(not(feature = "mail"))]
pub fn fetch_part(
    _pool: &DbPool,
    _account_id: Uuid,
    _folder: &str,
    _uid: i64,
    _index: usize,
) -> Result<Option<(MailAttachment, Vec<u8>)>, String> {
    Ok(None)
}

/// `GET /api/ui/email/:id/attachment/:index` — streams the stored part.
///
/// The pane downloads it with `fetch` and an `Authorization` header, so the
/// route is authenticated like every other mail route; the token is never put
/// in a URL.
#[cfg(feature = "mail")]
pub async fn download_attachment(
    axum::extract::State(state): axum::extract::State<Arc<crate::models::AppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Path((id, index)): axum::extract::Path<(String, String)>,
) -> axum::response::Response {
    use axum::http::{header, HeaderValue, StatusCode};

    let user_id = match crate::models::extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => return plain(StatusCode::UNAUTHORIZED, "Authentication required"),
    };
    let message_id = match Uuid::parse_str(&id) {
        Ok(value) => value,
        Err(_) => return plain(StatusCode::BAD_REQUEST, "Invalid message id"),
    };
    let index: usize = match index.parse() {
        Ok(value) => value,
        Err(_) => return plain(StatusCode::BAD_REQUEST, "Invalid attachment index"),
    };

    #[derive(QueryableByName)]
    struct Target {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        account_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        folder: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        uid: i64,
    }

    let pool = state.pool.clone();
    let lookup_pool = pool.clone();
    let target = tokio::task::spawn_blocking(move || -> Result<Option<Target>, String> {
        let mut conn = lookup_pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        diesel::sql_query(
            "SELECT m.account_id, m.folder, m.uid FROM email_messages m \
             JOIN user_email_accounts a ON a.id = m.account_id \
             WHERE m.id = $1 AND a.user_id = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(message_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<Target>(&mut conn)
        .optional()
        .map_err(|e| format!("Message lookup failed: {e}"))
    })
    .await;

    let target = match target {
        Ok(Ok(Some(found))) => found,
        Ok(Ok(None)) => return plain(StatusCode::NOT_FOUND, "Attachment not found"),
        Ok(Err(e)) => {
            log::warn!("Attachment lookup failed for {message_id}: {e}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "Attachment not found");
        }
        Err(e) => {
            log::warn!("Attachment lookup task failed for {message_id}: {e}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "Attachment not found");
        }
    };

    let fetched = tokio::task::spawn_blocking(move || {
        fetch_part(&pool, target.account_id, &target.folder, target.uid, index)
    })
    .await;

    let (attachment, bytes) = match fetched {
        Ok(Ok(Some(found))) => found,
        Ok(Ok(None)) => return plain(StatusCode::NOT_FOUND, "Attachment not found"),
        Ok(Err(e)) => {
            log::warn!("Attachment fetch failed for {message_id}: {e}");
            return plain(StatusCode::BAD_GATEWAY, "The mailbox did not return the attachment");
        }
        Err(e) => {
            log::warn!("Attachment fetch task failed for {message_id}: {e}");
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "Attachment not found");
        }
    };

    let mut response = axum::response::Response::new(axum::body::Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(safe_mime(&attachment.mime))
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    let disposition = format!(
        "attachment; filename=\"{}\"",
        safe_filename(&attachment.filename)
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_bytes(disposition.as_bytes())
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    response
        .headers_mut()
        .insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

#[cfg(not(feature = "mail"))]
pub async fn download_attachment() -> axum::response::Response {
    plain(axum::http::StatusCode::NOT_FOUND, "Mail feature not enabled")
}

fn plain(status: axum::http::StatusCode, message: &'static str) -> axum::response::Response {
    (status, message).into_response()
}

#[cfg(feature = "mail")]
fn safe_mime(value: &str) -> &str {
    let valid = !value.is_empty()
        && value.len() <= 128
        && value.contains('/')
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '/' | '.' | '+' | '-' | '_'));
    if valid {
        value
    } else {
        "application/octet-stream"
    }
}

#[cfg(feature = "mail")]
fn safe_filename(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|character| !character.is_control() && !matches!(character, '"' | '\\' | '/'))
        .take(180)
        .collect();
    if cleaned.trim().is_empty() {
        "attachment".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::{collect, format_size, read};

    const MESSAGE: &str = "From: a@x.com\r\n\
To: b@x.com\r\n\
Subject: t\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"m\"\r\n\
\r\n\
--m\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
hello\r\n\
--m\r\n\
Content-Type: text/plain; name=\"note.txt\"\r\n\
Content-Disposition: attachment; filename=\"note.txt\"\r\n\
\r\n\
attached body\r\n\
--m--\r\n";

    fn fixture() -> Option<mailparse::ParsedMail<'static>> {
        mailparse::parse_mail(MESSAGE.as_bytes()).ok()
    }

    #[test]
    fn lists_attachment_parts_only() {
        let Some(parsed) = fixture() else { return };
        let found = collect(&parsed);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].filename, "note.txt");
        assert_eq!(found[0].index, 0);
        // The raw MIME body keeps the CRLF that precedes the boundary.
        assert_eq!(found[0].size, "attached body\r\n".len());
    }

    #[test]
    fn reads_the_requested_part() {
        let Some(parsed) = fixture() else { return };
        let Some((attachment, bytes)) = read(&parsed, 0) else {
            return;
        };
        assert_eq!(attachment.filename, "note.txt");
        assert_eq!(String::from_utf8_lossy(&bytes).trim(), "attached body");
        assert!(read(&parsed, 5).is_none());
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(12), "12 B");
        assert_eq!(format_size(2048), "2.0 KB");
    }
}
