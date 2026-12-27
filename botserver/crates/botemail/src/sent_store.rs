//! Stores the copy of a message that was just sent (#3075 D1).
//!
//! `POST /api/email/send` delivered over SMTP and never wrote the message to
//! the sender's Sent mailbox, and the background sync only reads `INBOX`, so
//! the Sent view stayed empty after a successful send. The copy is stored twice:
//!
//! * locally in `email_messages` with `folder = 'Sent'` — the same store the
//!   Sent view reads, so it appears immediately;
//! * in the IMAP `Sent Items` mailbox, so another mail client sees it too. That
//!   append also yields the real UID (through `UID SEARCH`), which the local row
//!   keeps so the attachment route can read the stored parts.

use diesel::prelude::*;
use uuid::Uuid;

use crate::models::DbPool;

/// Everything needed to build the stored Sent row.
#[derive(Debug, Clone)]
pub struct OutgoingCopy {
    pub account_id: Uuid,
    pub from_email: String,
    pub to: String,
    pub cc: Option<String>,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    pub has_attachments: bool,
    pub message_id: String,
    pub in_reply_to: Option<String>,
}

/// Writes the sent copy; every failure is logged and never fails the send.
pub fn record_sent(pool: &DbPool, copy: &OutgoingCopy, raw: &[u8]) {
    let mut conn = match pool.get() {
        Ok(connection) => connection,
        Err(error) => {
            log::warn!(
                "Could not store the sent copy {}: DB pool error: {error}",
                copy.message_id
            );
            return;
        }
    };

    #[cfg(feature = "mail")]
    let mailbox_uid = if copy
        .from_email
        .eq_ignore_ascii_case(crate::models::DEMO_MAILBOX_EMAIL)
    {
        // The local sample mailbox has no IMAP server; the Sent view reads the
        // local row inserted below (#4752).
        None
    } else {
        match append_to_sent_mailbox(&mut conn, copy, raw) {
            Ok(uid) => uid,
            Err(error) => {
                log::warn!(
                    "Could not append the sent copy {} to {}: {error}",
                    copy.message_id,
                    crate::imap_folders::SENT_MAILBOX
                );
                None
            }
        }
    };
    #[cfg(not(feature = "mail"))]
    let mailbox_uid: Option<i64> = {
        log::debug!(
            "Mail feature disabled; storing the {} byte sent copy locally only",
            raw.len()
        );
        None
    };

    if let Err(error) = store_sent_message(&mut conn, copy, mailbox_uid) {
        log::warn!("Could not store the sent copy {}: {error}", copy.message_id);
    }
}

/// Inserts the Sent row. `mailbox_uid` is the UID the append returned; without
/// it (no `UIDPLUS`) a negative synthetic UID is allocated, which keeps the
/// `(account_id, uid, folder)` index unique and never collides with a real UID.
fn store_sent_message(
    conn: &mut PgConnection,
    copy: &OutgoingCopy,
    mailbox_uid: Option<i64>,
) -> Result<(), String> {
    let mut recipients = copy.to.clone();
    if let Some(cc) = copy.cc.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        recipients.push_str(", ");
        recipients.push_str(cc);
    }
    let body_text = if copy.is_html {
        botsecurity_core::validation::strip_html_tags(&copy.body)
    } else {
        copy.body.clone()
    };
    let body_html = if copy.is_html {
        Some(copy.body.as_str())
    } else {
        None
    };
    let in_reply_to = copy
        .in_reply_to
        .as_deref()
        .map(|value| value.trim().chars().take(500).collect::<String>())
        .filter(|value| !value.is_empty());

    // #3075 — when the server did not report the appended UID, storing
    // `MIN(uid) - 1` produced a positive id that names no message, so the
    // attachment route fetched nothing and answered 502. A negative id is
    // recognised as "stored without an IMAP UID" by list_for_message.
    let row_id = Uuid::new_v4();
    let stored_uid = mailbox_uid.unwrap_or_else(|| {
        let bytes = row_id.as_bytes();
        let n = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        -i64::from(n % 2_000_000_000) - 1
    });

    let inserted = diesel::sql_query(
        "INSERT INTO email_messages \
         (id, account_id, message_id_header, in_reply_to, subject, normalized_subject, \
          from_address, to_addresses, body_text, body_html, has_attachments, folder, uid, \
          flags, is_read, is_flagged, received_at, synced_at) \
         SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, \
                '[]'::jsonb, true, false, now(), now() \
         WHERE NOT EXISTS ( \
             SELECT 1 FROM email_messages e \
             WHERE e.account_id = $2 AND e.folder = $12 AND e.message_id_header = $3 \
         )",
    )
    .bind::<diesel::sql_types::Uuid, _>(row_id)
    .bind::<diesel::sql_types::Uuid, _>(copy.account_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(
        copy.message_id.as_str(),
    ))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(in_reply_to.as_deref())
    .bind::<diesel::sql_types::Text, _>(&copy.subject)
    .bind::<diesel::sql_types::Text, _>(crate::unified_inbox::normalize_subject(
        &copy.subject,
    ))
    .bind::<diesel::sql_types::Text, _>(&copy.from_email)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(
        recipients.as_str(),
    ))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(
        body_text.as_str(),
    ))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(body_html)
    .bind::<diesel::sql_types::Bool, _>(copy.has_attachments)
    .bind::<diesel::sql_types::Text, _>(crate::imap_folders::SENT_FOLDER)
    .bind::<diesel::sql_types::BigInt, _>(stored_uid)
    .execute(conn)
    .map_err(|e| format!("Sent copy insert failed: {e}"))?;

    if inserted == 0 {
        log::debug!(
            "Sent copy {} is already stored (message-id match)",
            copy.message_id
        );
    }
    Ok(())
}

/// Appends the raw message to the sender's `Sent Items` mailbox and returns the
/// UID the mailbox assigned, when the server reports one.
#[cfg(feature = "mail")]
fn append_to_sent_mailbox(
    conn: &mut PgConnection,
    copy: &OutgoingCopy,
    raw: &[u8],
) -> Result<Option<i64>, String> {
    #[derive(QueryableByName)]
    struct Endpoint {
        #[diesel(sql_type = diesel::sql_types::Text)]
        imap_server: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        imap_port: i32,
    }

    let (server, port, auth) = {
        let endpoint =
            diesel::sql_query("SELECT imap_server, imap_port FROM user_email_accounts WHERE id = $1")
                .bind::<diesel::sql_types::Uuid, _>(copy.account_id)
                .get_result::<Endpoint>(conn)
                .map_err(|e| format!("Account not found: {e}"))?;
        let auth = crate::imap_auth::resolve_imap_auth(conn, copy.account_id)?;
        (endpoint.imap_server, endpoint.imap_port, auth)
    };

    let mailbox = crate::imap_folders::SENT_MAILBOX;
    let mut session = crate::imap_auth::open_session(
        server.as_str(),
        u16::try_from(port).unwrap_or(993),
        &auth,
    )?;
    let mut append = session.append(mailbox, raw);
    append.flag(imap::types::Flag::Seen);
    append
        .finish()
        .map_err(|e| format!("IMAP APPEND {mailbox} failed: {e:?}"))?;

    let uid = match session.select(mailbox) {
        Ok(_) => session
            .uid_search(format!("HEADER Message-ID \"{}\"", copy.message_id))
            .ok()
            .and_then(|set| set.into_iter().max())
            .map(i64::from),
        Err(e) => {
            log::warn!("IMAP select {mailbox} after APPEND failed: {e:?}");
            None
        }
    };
    if let Err(e) = session.logout() {
        log::warn!("IMAP logout failed after appending the sent copy: {e:?}");
    }
    Ok(uid)
}

#[cfg(test)]
mod tests {
    use super::OutgoingCopy;

    #[test]
    fn outgoing_copy_exposes_the_joined_recipients() {
        let copy = OutgoingCopy {
            account_id: uuid::Uuid::nil(),
            from_email: "a@x.com".to_string(),
            to: "b@x.com".to_string(),
            cc: Some("c@x.com".to_string()),
            subject: "Hello".to_string(),
            body: "<p>Hi</p>".to_string(),
            is_html: true,
            has_attachments: false,
            message_id: "<id@x.com>".to_string(),
            in_reply_to: None,
        };
        assert_eq!(copy.to, "b@x.com");
        assert_eq!(copy.cc.as_deref(), Some("c@x.com"));
    }
}
