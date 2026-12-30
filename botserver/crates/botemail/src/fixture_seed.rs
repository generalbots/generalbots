//! Account, folder and message writes for the deterministic Mail fixture (#4752).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Bool, Integer, Jsonb, Text, Uuid as SqlUuid, Varchar};
use serde_json::{json, Value};
use std::collections::HashMap;
use uuid::Uuid;

use super::copy::{copy_for, FixtureCopy};
use super::{fixture_id, FixtureScope, FixtureSummary, FIXTURE_FOLDERS, FIXTURE_LABELS, MESSAGE_META};
use crate::models::DEMO_MAILBOX_EMAIL;

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    password_encrypted: String,
}

pub(crate) fn seed_scope(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
) -> Result<FixtureSummary, String> {
    let copy = copy_for(scope.locale);
    let mut created = 0usize;
    let account_id = ensure_account(conn, scope, &mut created)?;
    seed_folders(conn, scope, account_id, &mut created)?;
    let message_ids = seed_messages(conn, scope, account_id, &copy, &mut created)?;
    super::objects::seed_labels(conn, scope, &message_ids, &mut created)?;
    super::objects::seed_draft(conn, scope, account_id, &copy, &mut created)?;
    super::objects::seed_rule(conn, scope, &copy, &mut created)?;
    super::objects::seed_signature(conn, scope, &copy, &mut created)?;
    Ok(FixtureSummary {
        account_id,
        messages: MESSAGE_META.len(),
        inbox: MESSAGE_META
            .iter()
            .filter(|item| item.folder.eq_ignore_ascii_case("INBOX"))
            .count(),
        folders: FIXTURE_FOLDERS.len(),
        labels: FIXTURE_LABELS.len(),
        drafts: 1,
        rules: 1,
        signatures: 1,
        created,
    })
}

fn ensure_account(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    created: &mut usize,
) -> Result<Uuid, String> {
    let existing = sql_query(
        "SELECT id, password_encrypted FROM user_email_accounts \
         WHERE user_id = $1 AND email = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(DEMO_MAILBOX_EMAIL)
    .get_result::<AccountRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture account lookup failed: {error}"))?;
    let account_id = existing
        .as_ref()
        .map(|row| row.id)
        .unwrap_or_else(|| fixture_id(scope.user_id, scope.branch_id, "account"));

    // Never demote the owner's real primary mailbox (#4752). The fixture is
    // only primary when no real account exists; if an older fixture run
    // already demoted a real account, restore the oldest real one below.
    let other_primary = sql_query(
        "SELECT id FROM user_email_accounts \
         WHERE user_id = $1 AND is_active = true AND is_primary = true \
           AND id <> $2 AND LOWER(email) <> LOWER($3) LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(account_id)
    .bind::<Text, _>(DEMO_MAILBOX_EMAIL)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture primary lookup failed: {error}"))?;
    let oldest_real = sql_query(
        "SELECT id FROM user_email_accounts \
         WHERE user_id = $1 AND is_active = true AND id <> $2 \
           AND LOWER(email) <> LOWER($3) \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(account_id)
    .bind::<Text, _>(DEMO_MAILBOX_EMAIL)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture real account lookup failed: {error}"))?;
    let fixture_is_primary = other_primary.is_none() && oldest_real.is_none();

    match existing {
        Some(row) => {
            let password = if row.password_encrypted.starts_with("v1:") {
                row.password_encrypted
            } else {
                seal_demo_password()?
            };
            sql_query(
                "UPDATE user_email_accounts SET display_name = 'Demo Inbox', \
                 imap_server = 'localhost', imap_port = 993, smtp_server = 'localhost', \
                 smtp_port = 587, username = 'demo', password_encrypted = $3, \
                 is_primary = $4, is_active = true, auth_mode = 'password', \
                 last_error = NULL, last_error_at = NULL, updated_at = NOW() \
                 WHERE id = $1 AND user_id = $2",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<SqlUuid, _>(scope.user_id)
            .bind::<Text, _>(&password)
            .bind::<Bool, _>(fixture_is_primary)
            .execute(conn)
            .map_err(|error| format!("Fixture account update failed: {error}"))?;
        }
        None => {
            let password = seal_demo_password()?;
            sql_query(
                "INSERT INTO user_email_accounts \
                 (id, user_id, email, display_name, imap_server, imap_port, smtp_server, \
                  smtp_port, username, password_encrypted, is_primary, is_active, \
                  auth_mode, created_at, updated_at) \
                 VALUES ($1, $2, $3, 'Demo Inbox', 'localhost', 993, 'localhost', 587, \
                         'demo', $4, $5, true, 'password', NOW(), NOW())",
            )
            .bind::<SqlUuid, _>(account_id)
            .bind::<SqlUuid, _>(scope.user_id)
            .bind::<Text, _>(DEMO_MAILBOX_EMAIL)
            .bind::<Text, _>(&password)
            .bind::<Bool, _>(fixture_is_primary)
            .execute(conn)
            .map_err(|error| format!("Fixture account insert failed: {error}"))?;
            *created += 1;
        }
    }

    if other_primary.is_none() {
        if let Some(real) = oldest_real {
            sql_query(
                "UPDATE user_email_accounts SET is_primary = true, updated_at = NOW() \
                 WHERE id = $1 AND user_id = $2",
            )
            .bind::<SqlUuid, _>(real.id)
            .bind::<SqlUuid, _>(scope.user_id)
            .execute(conn)
            .map_err(|error| format!("Fixture real primary restore failed: {error}"))?;
        }
    }
    Ok(account_id)
}

fn seal_demo_password() -> Result<String, String> {
    // Generated per fixture account: never a hardcoded credential literal.
    crate::secret_box::seal(&Uuid::new_v4().to_string())
        .map_err(|error| format!("Failed to seal the demo mailbox credential: {error}"))
}

fn seed_folders(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    account_id: Uuid,
    created: &mut usize,
) -> Result<(), String> {
    for name in FIXTURE_FOLDERS {
        let existing = sql_query(
            "SELECT id FROM email_folders \
             WHERE account_id = $1 AND LOWER(folder_name) = LOWER($2) LIMIT 1",
        )
        .bind::<SqlUuid, _>(account_id)
        .bind::<Text, _>(name)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|error| format!("Fixture folder lookup failed: {error}"))?;
        if existing.is_some() {
            continue;
        }
        let id = fixture_id(scope.user_id, scope.branch_id, &format!("folder:{name}"));
        sql_query(
            "INSERT INTO email_folders \
             (id, account_id, folder_name, folder_path, unread_count, total_count, created_at, updated_at) \
             VALUES ($1, $2, $3, $3, 0, 0, NOW(), NOW())",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(account_id)
        .bind::<Text, _>(name)
        .execute(conn)
        .map_err(|error| format!("Fixture folder insert failed: {error}"))?;
        *created += 1;
    }
    Ok(())
}

fn message_flags(attachment: Option<(&str, &str, &str)>) -> Value {
    match attachment {
        Some((filename, mime, content)) => json!({
            "imap_flags": [],
            "local_attachments": [{
                "filename": filename,
                "mime": mime,
                "content": content
            }]
        }),
        None => json!([]),
    }
}

fn seed_messages(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    account_id: Uuid,
    copy: &FixtureCopy,
    created: &mut usize,
) -> Result<HashMap<&'static str, Uuid>, String> {
    let mut ids = HashMap::new();
    for (index, meta) in MESSAGE_META.iter().enumerate() {
        let (subject, body) = copy.messages[index];
        let id = upsert_message(conn, scope, account_id, meta, subject, body, created)?;
        ids.insert(meta.key, id);
    }
    Ok(ids)
}

fn upsert_message(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    account_id: Uuid,
    meta: &super::FixtureMessageMeta,
    subject: &str,
    body: &str,
    created: &mut usize,
) -> Result<Uuid, String> {
    let header = format!("<fixture-{}@generalbots.local>", meta.key);
    let body_html = format!("<p>{body}</p>");
    let flags = message_flags(meta.attachment);
    let has_attachments = meta.attachment.is_some();
    let to_addresses = if meta.to_demo {
        DEMO_MAILBOX_EMAIL
    } else {
        "alice@sample.com"
    };
    let existing = sql_query(
        "SELECT id FROM email_messages \
         WHERE account_id = $1 AND message_id_header = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(account_id)
    .bind::<Text, _>(&header)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture message lookup failed: {error}"))?;

    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_messages SET message_id_header = $2, subject = $3, \
                 normalized_subject = LOWER($3), from_address = $4, to_addresses = $5, \
                 body_text = $6, body_html = $7, has_attachments = $8, folder = $9, \
                 uid = $10, flags = $11, is_read = $12, is_flagged = $13, \
                 received_at = '2026-12-20 09:00:00+00'::timestamptz - ($14 * INTERVAL '1 day'), \
                 synced_at = NOW() WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<Text, _>(&header)
            .bind::<Text, _>(subject)
            .bind::<Varchar, _>(meta.from_address)
            .bind::<Text, _>(to_addresses)
            .bind::<Text, _>(body)
            .bind::<Text, _>(&body_html)
            .bind::<Bool, _>(has_attachments)
            .bind::<Varchar, _>(meta.folder)
            .bind::<BigInt, _>(meta.uid)
            .bind::<Jsonb, _>(&flags)
            .bind::<Bool, _>(meta.is_read)
            .bind::<Bool, _>(meta.is_flagged)
            .bind::<Integer, _>(meta.days_ago)
            .execute(conn)
            .map_err(|error| format!("Fixture message update failed: {error}"))?;
            Ok(row.id)
        }
        None => {
            let id = fixture_id(
                scope.user_id,
                scope.branch_id,
                &format!("message:{}", meta.key),
            );
            sql_query(
                "INSERT INTO email_messages \
                 (id, account_id, message_id_header, in_reply_to, subject, normalized_subject, \
                  from_address, to_addresses, body_text, body_html, has_attachments, folder, \
                  uid, flags, is_read, is_flagged, received_at, synced_at) \
                 VALUES ($1, $2, $3, NULL, $4, LOWER($4), $5, $6, $7, $8, $9, $10, $11, $12, \
                         $13, $14, \
                         '2026-12-20 09:00:00+00'::timestamptz - ($15 * INTERVAL '1 day'), NOW())",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(&header)
            .bind::<Text, _>(subject)
            .bind::<Varchar, _>(meta.from_address)
            .bind::<Text, _>(to_addresses)
            .bind::<Text, _>(body)
            .bind::<Text, _>(&body_html)
            .bind::<Bool, _>(has_attachments)
            .bind::<Varchar, _>(meta.folder)
            .bind::<BigInt, _>(meta.uid)
            .bind::<Jsonb, _>(&flags)
            .bind::<Bool, _>(meta.is_read)
            .bind::<Bool, _>(meta.is_flagged)
            .bind::<Integer, _>(meta.days_ago)
            .execute(conn)
            .map_err(|error| format!("Fixture message insert failed: {error}"))?;
            *created += 1;
            Ok(id)
        }
    }
}
