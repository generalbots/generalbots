//! Demo email account + fixture mailbox for the Mail app MVP (#4752).
//!
//! Attached only to users of the dedicated sample organization (`SAMPLE_ORG_ID`).
//! Every row is deterministic (UUIDv5 from the user and fixture key) and
//! idempotent: rerunning updates the existing fixture row instead of creating a
//! duplicate. Branch-scoped rows use the sample branch and bot; no real tenant
//! or external SMTP/IMAP server is involved.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Bool, Integer, Jsonb, Text, Uuid as SqlUuid};
use std::collections::HashMap;
use uuid::Uuid;

use crate::sample::{SAMPLE_BOT_ID, SAMPLE_BRANCH_ID, SAMPLE_ORG_ID};

#[path = "email_fixture.rs"]
mod fixture;
#[path = "email_objects.rs"]
mod objects;

use fixture::{fixture_id, message_flags, FixtureMessage, LABELS, MESSAGES};

const DEMO_EMAIL: &str = "demo@generalbots.local";

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct UserIdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Seeds the fixture mailbox for every user bound to the sample organization only.
pub fn seed(conn: &mut diesel::PgConnection) -> Result<(), String> {
    let users: Vec<UserIdRow> = sql_query(
        "SELECT u.id FROM users u \
         JOIN user_organizations uo ON uo.user_id = u.id AND uo.org_id = $1 \
         WHERE u.is_active = true ORDER BY u.created_at, u.id",
    )
    .bind::<SqlUuid, _>(SAMPLE_ORG_ID)
    .load(conn)
    .map_err(|e| e.to_string())?;

    if users.is_empty() {
        log::warn!("botsampledata/email: no sample-org users found to attach demo inbox");
        return Ok(());
    }

    let mut targets: Vec<Uuid> = users.iter().map(|user| user.id).collect();
    targets.sort();
    targets.dedup();

    for user_id in &targets {
        let account_id = ensure_account(conn, *user_id)?;
        seed_folders(conn, *user_id, account_id)?;
        let message_ids = seed_messages(conn, *user_id, account_id)?;
        seed_labels(conn, *user_id, &message_ids)?;
        objects::seed_draft(conn, *user_id, account_id)?;
        objects::seed_rule(conn, *user_id)?;
        objects::seed_signature(conn, *user_id)?;
    }

    Ok(())
}

fn seed_folders(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    account_id: Uuid,
) -> Result<(), String> {
    for name in ["Work", "Finance"] {
        let n: i64 = sql_query(
            "SELECT count(*) AS n FROM email_folders \
             WHERE account_id = $1 AND LOWER(folder_name) = LOWER($2)",
        )
        .bind::<SqlUuid, _>(account_id)
        .bind::<Text, _>(name)
        .get_result::<CountRow>(conn)
        .map_err(|e| e.to_string())?
        .n;
        if n == 0 {
            sql_query(
                "INSERT INTO email_folders \
                 (id, account_id, folder_name, folder_path, unread_count, total_count, created_at, updated_at) \
                 VALUES ($1, $2, $3, $3, 0, 0, NOW(), NOW())",
            )
            .bind::<SqlUuid, _>(fixture_id(user_id, &format!("folder:{name}")))
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(name)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn seed_messages(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    account_id: Uuid,
) -> Result<HashMap<&'static str, Uuid>, String> {
    let mut ids = HashMap::new();
    for message in MESSAGES {
        let id = upsert_message(conn, user_id, account_id, message)?;
        ids.insert(message.key, id);
    }
    Ok(ids)
}

fn upsert_message(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    account_id: Uuid,
    message: &FixtureMessage,
) -> Result<Uuid, String> {
    let header = format!("<fixture-{}@generalbots.local>", message.key);
    let body_html = format!("<p>{}</p>", message.body);
    let flags = message_flags(message);
    let has_attachments = message.attachment.is_some();
    let existing = sql_query(
        "SELECT id FROM email_messages \
         WHERE account_id = $1 AND subject = $2 ORDER BY received_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(account_id)
    .bind::<Text, _>(message.subject)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| e.to_string())?;

    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_messages SET \
                 message_id_header = $2, subject = $3, normalized_subject = LOWER($3), \
                 from_address = $4, to_addresses = $5, body_text = $6, body_html = $7, \
                 has_attachments = $8, folder = $9, uid = $10, flags = $11, \
                 is_read = $12, is_flagged = $13, \
                 received_at = '2026-12-20 09:00:00+00'::timestamptz - ($14 * INTERVAL '1 day'), \
                 synced_at = NOW() \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<Text, _>(&header)
            .bind::<Text, _>(message.subject)
            .bind::<Text, _>(message.from_address)
            .bind::<Text, _>(message.to_addresses)
            .bind::<Text, _>(message.body)
            .bind::<Text, _>(&body_html)
            .bind::<Bool, _>(has_attachments)
            .bind::<Text, _>(message.folder)
            .bind::<BigInt, _>(message.uid)
            .bind::<Jsonb, _>(&flags)
            .bind::<Bool, _>(message.is_read)
            .bind::<Bool, _>(message.is_flagged)
            .bind::<Integer, _>(message.days_ago)
            .execute(conn)
            .map_err(|e| e.to_string())?;
            Ok(row.id)
        }
        None => {
            let id = fixture_id(user_id, &format!("message:{}", message.key));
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
            .bind::<Text, _>(message.subject)
            .bind::<Text, _>(message.from_address)
            .bind::<Text, _>(message.to_addresses)
            .bind::<Text, _>(message.body)
            .bind::<Text, _>(&body_html)
            .bind::<Bool, _>(has_attachments)
            .bind::<Text, _>(message.folder)
            .bind::<BigInt, _>(message.uid)
            .bind::<Jsonb, _>(&flags)
            .bind::<Bool, _>(message.is_read)
            .bind::<Bool, _>(message.is_flagged)
            .bind::<Integer, _>(message.days_ago)
            .execute(conn)
            .map_err(|e| e.to_string())?;
            Ok(id)
        }
    }
}

fn seed_labels(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    message_ids: &HashMap<&'static str, Uuid>,
) -> Result<(), String> {
    for label in LABELS {
        let existing = sql_query(
            "SELECT id FROM email_labels \
             WHERE user_id = $1 AND LOWER(name) = LOWER($2) LIMIT 1",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<Text, _>(label.name)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|e| e.to_string())?;

        let label_id = match existing {
            Some(row) => {
                sql_query(
                    "UPDATE email_labels SET color = $2, bot_id = $3, branch_id = $4 WHERE id = $1",
                )
                .bind::<SqlUuid, _>(row.id)
                .bind::<Text, _>(label.color)
                .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
                .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
                .execute(conn)
                .map_err(|e| e.to_string())?;
                row.id
            }
            None => {
                let id = fixture_id(user_id, &format!("label:{}", label.name));
                sql_query(
                    "INSERT INTO email_labels \
                     (id, user_id, bot_id, branch_id, name, color, is_system, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, false, NOW())",
                )
                .bind::<SqlUuid, _>(id)
                .bind::<SqlUuid, _>(user_id)
                .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
                .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
                .bind::<Text, _>(label.name)
                .bind::<Text, _>(label.color)
                .execute(conn)
                .map_err(|e| e.to_string())?;
                id
            }
        };

        for key in label.messages {
            let Some(message_id) = message_ids.get(key) else {
                continue;
            };
            let message_id_text = message_id.to_string();
            sql_query(
                "INSERT INTO email_label_assignments \
                 (id, email_message_id, label_id, assigned_at) \
                 SELECT $1, $2, $3, NOW() \
                 WHERE NOT EXISTS ( \
                     SELECT 1 FROM email_label_assignments \
                     WHERE email_message_id = $2 AND label_id = $3 \
                 )",
            )
            .bind::<SqlUuid, _>(fixture_id(
                user_id,
                &format!("assignment:{}:{key}", label.name),
            ))
            .bind::<Text, _>(&message_id_text)
            .bind::<SqlUuid, _>(label_id)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn ensure_account(conn: &mut diesel::PgConnection, user_id: Uuid) -> Result<Uuid, String> {
    let existing = sql_query(
        "SELECT id FROM user_email_accounts WHERE user_id = $1 AND email = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(DEMO_EMAIL)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| e.to_string())?;
    if let Some(row) = existing {
        return Ok(row.id);
    }

    // Generated on the fly — never a hardcoded credential literal in source
    // (the demo inbox only talks to localhost, so the value is functionally
    // inert). Seal it with the Mail app's AES-256-GCM helper anyway: a demo row
    // must not store a reversible credential either (GHSA-c5rc-7x8x-v9hr).
    let sealed_password = botemail::secret_box::seal(&Uuid::new_v4().to_string())
        .map_err(|error| format!("Failed to seal the demo mailbox credential: {error}"))?;
    let id = fixture_id(user_id, "account");
    sql_query(
        "INSERT INTO user_email_accounts \
         (id, user_id, email, display_name, imap_server, imap_port, smtp_server, smtp_port, \
          username, password_encrypted, is_primary, is_active, created_at) \
         VALUES ($1, $2, $3, 'Demo Inbox', 'localhost', 993, 'localhost', 587, 'demo', $4, \
                 true, true, NOW()) \
         RETURNING id",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(DEMO_EMAIL)
    .bind::<Text, _>(&sealed_password)
    .get_result::<IdRow>(conn)
    .map(|row| row.id)
    .map_err(|e| e.to_string())
}
