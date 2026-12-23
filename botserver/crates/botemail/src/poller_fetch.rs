//! IMAP message fetch and storage for one mailbox pass.
//!
//! Kept apart from the polling/backoff loop so each file stays small and the
//! retry policy can be read on its own.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use mailparse::{dateparse, parse_mail, MailHeaderMap};
use std::collections::HashSet;
use uuid::Uuid;

use crate::poller::SyncAccount;

#[derive(Debug, QueryableByName)]
struct UidRow {
    #[diesel(sql_type = BigInt)]
    uid: i64,
}

struct StoredMessage {
    account_id: Uuid,
    uid: i64,
    folder: String,
    message_id: Option<String>,
    in_reply_to: Option<String>,
    subject: String,
    normalized_subject: String,
    from_address: String,
    to_addresses: Option<String>,
    body_text: Option<String>,
    body_html: Option<String>,
    has_attachments: bool,
    is_read: bool,
    is_flagged: bool,
    flags: serde_json::Value,
    received_at: chrono::DateTime<chrono::Utc>,
}

pub(crate) fn fetch_and_store(
    conn: &mut diesel::PgConnection,
    account: &SyncAccount,
    mailbox: &str,
    folder: &str,
    apply_replies: bool,
) -> Result<usize, String> {
    // Password and OAuth2 accounts are resolved in one place so the sync worker
    // and the send path always authenticate the same way.
    let auth = crate::imap_auth::resolve_imap_auth(conn, account.id)?;

    let mut session = crate::imap_auth::open_session(
        account.imap_server.as_str(),
        account.imap_port as u16,
        &auth,
    )?;
    session
        .select(mailbox)
        .map_err(|e| format!("IMAP select {mailbox} failed: {e:?}"))?;

    let existing = existing_uids(conn, account.id, folder)?;
    // Sent copies stored locally use a negative synthetic UID (no UIDPLUS), so
    // only real, positive UIDs may drive the fetch range.
    let next_uid = existing
        .iter()
        .copied()
        .filter(|uid| *uid > 0)
        .max()
        .unwrap_or(0)
        + 1;
    let range = if next_uid == 1 {
        "1:*".to_string()
    } else {
        format!("{next_uid}:*")
    };
    let fetches = session
        .uid_fetch(&range, "(RFC822 FLAGS)")
        .map_err(|e| format!("IMAP UID FETCH failed: {e:?}"))?;

    let now = chrono::Utc::now();
    let mut inserted = 0;
    // Resolved at most once per pass and only when a calendar part shows up;
    // the scope comes from the mailbox owner, never from the `.ics`.
    let mut owner_scope = None;
    let mut owner_scope_resolved = false;
    for fetch in fetches.iter() {
        let uid = match fetch.uid {
            Some(uid) => uid as i64,
            None => continue,
        };
        if existing.contains(&uid) {
            continue;
        }
        let raw = match fetch.body() {
            Some(body) => body,
            None => continue,
        };
        let parsed = match parse_mail(raw) {
            Ok(mail) => mail,
            Err(_) => continue,
        };
        let headers = parsed.get_headers();
        let subject = sanitize_text(
            &headers
                .get_first_value("Subject")
                .unwrap_or_else(String::new),
        );
        let from_address = sanitize_text(
            &headers.get_first_value("From").unwrap_or_else(String::new),
        );
        let to_addresses = non_empty(&headers.get_first_value("To").unwrap_or_else(String::new))
            .map(|value| sanitize_text(&value));
        let date_str = headers.get_first_value("Date").unwrap_or_else(String::new);
        let received_at = dateparse(&date_str)
            .ok()
            .and_then(|secs| chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0))
            .unwrap_or(now);
        let is_read = fetch
            .flags()
            .iter()
            .any(|f| matches!(f, imap::types::Flag::Seen));
        let is_flagged = fetch
            .flags()
            .iter()
            .any(|f| matches!(f, imap::types::Flag::Flagged));
        let flags: serde_json::Value = fetch
            .flags()
            .iter()
            .map(|f| serde_json::Value::String(format!("{f:?}")))
            .collect();
        let has_attachments = parsed.subparts.iter().any(|p| {
            p.get_content_disposition().disposition == mailparse::DispositionType::Attachment
        });

        // Extract the HTML alternative when present (multipart/alternative or
        // a standalone text/html body) so the mail app can render rich content.
        let body_html = parsed
            .subparts
            .iter()
            .find(|p| p.ctype.mimetype.eq_ignore_ascii_case("text/html"))
            .and_then(|p| p.get_body().ok())
            .filter(|b| !b.is_empty())
            .or_else(|| {
                if parsed.ctype.mimetype.eq_ignore_ascii_case("text/html") {
                    parsed.get_body().ok()
                } else {
                    None
                }
            })
            .map(|value| sanitize_text(&value));

        let message = StoredMessage {
            account_id: account.id,
            uid,
            folder: sanitize_text(folder),
            message_id: non_empty(
                &headers
                    .get_first_value("Message-ID")
                    .unwrap_or_else(String::new),
            )
            .map(|value| sanitize_text(&value)),
            // #3232 — a client that omits In-Reply-To still names the parent as
            // the last id of References; without it the reply starts a new
            // conversation. The stored value keeps the angle brackets the
            // Message-ID header carries, so both compare equal after parsing.
            in_reply_to: crate::conversation::reply_parent(
                headers.get_first_value("In-Reply-To").as_deref(),
                headers.get_first_value("References").as_deref(),
            )
            .map(|id| format!("<{id}>"))
            .map(|value| sanitize_text(&value)),
            subject: subject.clone(),
            normalized_subject: crate::unified_inbox::normalize_subject(&subject),
            from_address,
            to_addresses,
            body_text: parsed.get_body().ok().map(|value| sanitize_text(&value)),
            body_html,
            has_attachments,
            is_read,
            is_flagged,
            flags,
            received_at,
        };
        if message_id_already_stored(conn, &message)? {
            // The send path stores its own copy first; the appended copy the
            // server hands back is the same message and must not duplicate.
            continue;
        }
        insert_message(conn, &message)?;
        if apply_replies && crate::poller_replies::has_calendar_part(&parsed) {
            if !owner_scope_resolved {
                owner_scope = crate::poller_replies::resolve_reply_scope(conn, account.user_id);
                owner_scope_resolved = true;
            }
            // A guest's answer must move the attendee row; a malformed part is
            // only logged and the sync continues (#3117).
            crate::poller_replies::apply_message(
                conn,
                owner_scope,
                message.message_id.as_deref(),
                raw,
            );
        }
        inserted += 1;
    }

    if let Err(e) = session.logout() {
        log::warn!("IMAP logout failed after sync pass: {e:?}");
    }
    Ok(inserted)
}

/// Whether this account already holds a message with the same RFC 5322
/// `Message-ID` in the same folder.
fn message_id_already_stored(
    conn: &mut diesel::PgConnection,
    message: &StoredMessage,
) -> Result<bool, String> {
    let Some(message_id) = message.message_id.as_deref() else {
        return Ok(false);
    };
    #[derive(diesel::QueryableByName)]
    struct FoundRow {
        #[diesel(sql_type = BigInt)]
        uid: i64,
    }
    let found: Option<FoundRow> = diesel::sql_query(
        "SELECT uid FROM email_messages \
         WHERE account_id = $1 AND folder = $2 AND message_id_header = $3 LIMIT 1",
    )
    .bind::<SqlUuid, _>(message.account_id)
    .bind::<Text, _>(&message.folder)
    .bind::<Text, _>(message_id)
    .get_result(conn)
    .optional()
    .map_err(|e| format!("Failed to read the stored Message-ID: {e}"))?;
    if let Some(row) = found.as_ref() {
        log::debug!(
            "Message-ID {message_id} is already stored at UID {}",
            row.uid
        );
    }
    Ok(found.is_some())
}

fn existing_uids(
    conn: &mut diesel::PgConnection,
    account_id: Uuid,
    folder: &str,
) -> Result<HashSet<i64>, String> {
    let rows: Vec<UidRow> =
        diesel::sql_query("SELECT uid FROM email_messages WHERE account_id = $1 AND folder = $2")
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(folder)
            .load(conn)
            .map_err(|e| format!("Failed to read existing message uids: {e}"))?;
    Ok(rows.into_iter().map(|r| r.uid).collect())
}

fn insert_message(conn: &mut diesel::PgConnection, message: &StoredMessage) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO email_messages \
         (id, account_id, message_id_header, in_reply_to, subject, normalized_subject, \
          from_address, to_addresses, body_text, body_html, has_attachments, folder, uid, \
          flags, is_read, is_flagged, received_at, synced_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<SqlUuid, _>(message.account_id)
    .bind::<Nullable<Text>, _>(message.message_id.as_deref())
    .bind::<Nullable<Text>, _>(message.in_reply_to.as_deref())
    .bind::<Text, _>(&message.subject)
    .bind::<Text, _>(&message.normalized_subject)
    .bind::<Text, _>(&message.from_address)
    .bind::<Nullable<Text>, _>(message.to_addresses.as_deref())
    .bind::<Nullable<Text>, _>(message.body_text.as_deref())
    .bind::<Nullable<Text>, _>(message.body_html.as_deref())
    .bind::<Bool, _>(message.has_attachments)
    .bind::<Text, _>(&message.folder)
    .bind::<BigInt, _>(message.uid)
    .bind::<Jsonb, _>(&message.flags)
    .bind::<Bool, _>(message.is_read)
    .bind::<Bool, _>(message.is_flagged)
    .bind::<Timestamptz, _>(message.received_at)
    .bind::<Timestamptz, _>(chrono::Utc::now())
    .execute(conn)
    .map_err(|e| format!("Failed to insert email message: {e}"))?;
    Ok(())
}

/// Postgres `text` cannot contain NUL bytes; IMAP messages occasionally carry
/// them in subjects or MIME bodies, which used to abort a whole mailbox sync.
fn sanitize_text(value: &str) -> String {
    value.replace('\0', "")
}

#[cfg(test)]
mod tests {
    use super::sanitize_text;

    #[test]
    fn nul_bytes_are_removed_from_imap_text_fields() {
        assert_eq!(sanitize_text("a\0b\0c"), "abc");
        assert_eq!(sanitize_text("plain"), "plain");
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
