//! Draft, rule and signature fixture rows for the sample Mail mailbox (#4752).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

use crate::sample::{SAMPLE_BOT_ID, SAMPLE_BRANCH_ID};

use super::fixture::fixture_id;
use super::IdRow;

pub(super) fn seed_draft(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    account_id: Uuid,
) -> Result<(), String> {
    let subject = "Draft: follow-up on Q3 report";
    let to_address = "alice@sample.com";
    let body = "<p>Hi Alice,</p><p>I reviewed the Q3 report and would like to confirm the next steps.</p><p>Best regards</p>";
    let existing = sql_query(
        "SELECT id FROM email_drafts WHERE user_id = $1 AND subject = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(subject)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| e.to_string())?;

    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_drafts SET account_id = $2, to_address = $3, subject = $4, \
                 body = $5, attachments = '[]'::jsonb, branch_id = $6, \
                 updated_at = '2026-12-20 10:00:00+00'::timestamptz WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(to_address)
            .bind::<Text, _>(subject)
            .bind::<Text, _>(body)
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
        None => {
            sql_query(
                "INSERT INTO email_drafts \
                 (id, user_id, account_id, to_address, cc_address, bcc_address, subject, body, \
                  attachments, created_at, updated_at, branch_id) \
                 VALUES ($1, $2, $3, $4, NULL, NULL, $5, $6, '[]'::jsonb, \
                         '2026-12-20 10:00:00+00'::timestamptz, \
                         '2026-12-20 10:00:00+00'::timestamptz, $7)",
            )
            .bind::<SqlUuid, _>(fixture_id(user_id, "draft:followup"))
            .bind::<SqlUuid, _>(user_id)
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(to_address)
            .bind::<Text, _>(subject)
            .bind::<Text, _>(body)
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(super) fn seed_rule(conn: &mut diesel::PgConnection, user_id: Uuid) -> Result<(), String> {
    let name = "Archive newsletters";
    let existing = sql_query(
        "SELECT id FROM email_rules WHERE user_id = $1 AND name = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(name)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| e.to_string())?;

    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_rules SET bot_id = $2, branch_id = $3, conditions_json = $4, \
                 actions_json = $5, is_active = true, priority = 0, stop_processing = true \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .bind::<Text, _>("newsletter")
            .bind::<Text, _>("archive")
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
        None => {
            sql_query(
                "INSERT INTO email_rules \
                 (id, user_id, bot_id, branch_id, name, priority, conditions_json, actions_json, \
                  stop_processing, is_active, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, 0, $6, $7, true, true, \
                         '2026-12-20 10:30:00+00'::timestamptz, \
                         '2026-12-20 10:30:00+00'::timestamptz)",
            )
            .bind::<SqlUuid, _>(fixture_id(user_id, "rule:newsletters"))
            .bind::<SqlUuid, _>(user_id)
            .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .bind::<Text, _>(name)
            .bind::<Text, _>("newsletter")
            .bind::<Text, _>("archive")
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(super) fn seed_signature(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
) -> Result<(), String> {
    let name = "Sample signature";
    let content_html = "<p><strong>Demo User</strong><br>General Bots Sample Team<br><a href=\"mailto:demo@generalbots.local\">demo@generalbots.local</a></p>";
    let content_plain = "Demo User\nGeneral Bots Sample Team\ndemo@generalbots.local";
    let design = json!({
        "layout": "stacked",
        "accent": "#1f2937",
        "background": "#ffffff",
        "logo_alt": "",
        "name": "Demo User",
        "role": "General Bots Sample Team",
        "email": "demo@generalbots.local",
        "phone": "",
        "links": [],
        "accounts": [],
        "use_new": true,
        "use_reply": true
    });
    let scope = json!({"accounts": [], "use_new": true, "use_reply": true});
    let existing = sql_query(
        "SELECT id FROM email_signatures WHERE user_id = $1 AND name = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(name)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| e.to_string())?;

    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_signatures SET content_html = $2, content_plain = $3, \
                 is_default = true, is_active = true, bot_id = $4, branch_id = $5, \
                 source_svg = '', design_json = $6, account_scope = $7 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<Text, _>(content_html)
            .bind::<Text, _>(content_plain)
            .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .bind::<Jsonb, _>(&design)
            .bind::<Jsonb, _>(&scope)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
        None => {
            sql_query(
                "INSERT INTO email_signatures \
                 (id, user_id, bot_id, branch_id, name, content_html, content_plain, \
                  is_default, is_active, created_at, updated_at, source_svg, design_json, account_scope) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, true, true, \
                         '2026-12-20 11:00:00+00'::timestamptz, \
                         '2026-12-20 11:00:00+00'::timestamptz, '', $8, $9)",
            )
            .bind::<SqlUuid, _>(fixture_id(user_id, "signature:default"))
            .bind::<SqlUuid, _>(user_id)
            .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .bind::<Text, _>(name)
            .bind::<Text, _>(content_html)
            .bind::<Text, _>(content_plain)
            .bind::<Jsonb, _>(&design)
            .bind::<Jsonb, _>(&scope)
            .execute(conn)
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
