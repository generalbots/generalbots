//! Labels, draft, rule and signature writes for the Mail fixture (#4752).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid, Varchar};
use serde_json::json;
use std::collections::HashMap;
use uuid::Uuid;

use super::copy::FixtureCopy;
use super::{fixture_id, legacy_fixture_id, FixtureScope, FIXTURE_LABELS};
use crate::models::DEMO_MAILBOX_EMAIL;

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub(super) fn seed_labels(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    message_ids: &HashMap<&'static str, Uuid>,
    created: &mut usize,
) -> Result<(), String> {
    for (name, color, keys) in FIXTURE_LABELS {
        let new_id = fixture_id(scope.user_id, scope.branch_id, &format!("label:{name}"));
        let old_id = legacy_fixture_id(scope.user_id, &format!("label:{name}"));
        let existing = sql_query(
            "SELECT id FROM email_labels \
             WHERE (id = $1 OR id = $2 OR LOWER(name) = LOWER($3)) AND user_id = $4 \
             ORDER BY CASE WHEN id = $1 THEN 0 ELSE 1 END LIMIT 1",
        )
        .bind::<SqlUuid, _>(new_id)
        .bind::<SqlUuid, _>(old_id)
        .bind::<Text, _>(name)
        .bind::<SqlUuid, _>(scope.user_id)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|error| format!("Fixture label lookup failed: {error}"))?;
        let label_id = match existing {
            Some(row) => {
                sql_query(
                    "UPDATE email_labels SET color = $2, bot_id = $3, branch_id = $4, \
                     is_system = false WHERE id = $1",
                )
                .bind::<SqlUuid, _>(row.id)
                .bind::<Text, _>(color)
                .bind::<SqlUuid, _>(scope.bot_id)
                .bind::<SqlUuid, _>(scope.branch_id)
                .execute(conn)
                .map_err(|error| format!("Fixture label update failed: {error}"))?;
                row.id
            }
            None => {
                sql_query(
                    "INSERT INTO email_labels \
                     (id, user_id, bot_id, branch_id, name, color, is_system, created_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, false, NOW())",
                )
                .bind::<SqlUuid, _>(new_id)
                .bind::<SqlUuid, _>(scope.user_id)
                .bind::<SqlUuid, _>(scope.bot_id)
                .bind::<SqlUuid, _>(scope.branch_id)
                .bind::<Text, _>(name)
                .bind::<Text, _>(color)
                .execute(conn)
                .map_err(|error| format!("Fixture label insert failed: {error}"))?;
                *created += 1;
                new_id
            }
        };
        for key in keys {
            let Some(message_id) = message_ids.get(*key) else {
                continue;
            };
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
                scope.user_id,
                scope.branch_id,
                &format!("assignment:{name}:{key}"),
            ))
            .bind::<Text, _>(message_id.to_string())
            .bind::<SqlUuid, _>(label_id)
            .execute(conn)
            .map_err(|error| format!("Fixture label assignment failed: {error}"))?;
        }
    }
    Ok(())
}

pub(super) fn seed_draft(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    account_id: Uuid,
    copy: &FixtureCopy,
    created: &mut usize,
) -> Result<(), String> {
    let new_id = fixture_id(scope.user_id, scope.branch_id, "draft:followup");
    let old_id = legacy_fixture_id(scope.user_id, "draft:followup");
    let existing = sql_query(
        "SELECT id FROM email_drafts \
         WHERE user_id = $1 AND (id = $2 OR id = $3 OR subject = $4 OR subject = $5) \
         ORDER BY CASE WHEN id = $2 THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(new_id)
    .bind::<SqlUuid, _>(old_id)
    .bind::<Text, _>(copy.draft_subject)
    .bind::<Text, _>("Draft: follow-up on Q3 report")
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture draft lookup failed: {error}"))?;
    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_drafts SET account_id = $2, to_address = 'alice@sample.com', \
                 subject = $3, body = $4, attachments = '[]'::jsonb, branch_id = $5, \
                 updated_at = '2026-12-20 10:00:00+00'::timestamptz WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(copy.draft_subject)
            .bind::<Text, _>(copy.draft_body)
            .bind::<SqlUuid, _>(scope.branch_id)
            .execute(conn)
            .map_err(|error| format!("Fixture draft update failed: {error}"))?;
        }
        None => {
            sql_query(
                "INSERT INTO email_drafts \
                 (id, user_id, account_id, to_address, cc_address, bcc_address, subject, body, \
                  attachments, created_at, updated_at, branch_id) \
                 VALUES ($1, $2, $3, 'alice@sample.com', NULL, NULL, $4, $5, '[]'::jsonb, \
                         '2026-12-20 10:00:00+00'::timestamptz, \
                         '2026-12-20 10:00:00+00'::timestamptz, $6)",
            )
            .bind::<SqlUuid, _>(new_id)
            .bind::<SqlUuid, _>(scope.user_id)
            .bind::<SqlUuid, _>(account_id)
            .bind::<Text, _>(copy.draft_subject)
            .bind::<Text, _>(copy.draft_body)
            .bind::<SqlUuid, _>(scope.branch_id)
            .execute(conn)
            .map_err(|error| format!("Fixture draft insert failed: {error}"))?;
            *created += 1;
        }
    }
    Ok(())
}

pub(super) fn seed_rule(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    copy: &FixtureCopy,
    created: &mut usize,
) -> Result<(), String> {
    let new_id = fixture_id(scope.user_id, scope.branch_id, "rule:newsletters");
    let old_id = legacy_fixture_id(scope.user_id, "rule:newsletters");
    let existing = sql_query(
        "SELECT id FROM email_rules \
         WHERE user_id = $1 AND (id = $2 OR id = $3 OR name = $4 OR name = $5) \
         ORDER BY CASE WHEN id = $2 THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(new_id)
    .bind::<SqlUuid, _>(old_id)
    .bind::<Text, _>(copy.rule_name)
    .bind::<Text, _>("Archive newsletters")
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture rule lookup failed: {error}"))?;
    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_rules SET bot_id = $2, branch_id = $3, name = $4, \
                 conditions_json = 'newsletter', actions_json = 'archive', \
                 is_active = true, priority = 0, stop_processing = true \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<SqlUuid, _>(scope.bot_id)
            .bind::<SqlUuid, _>(scope.branch_id)
            .bind::<Text, _>(copy.rule_name)
            .execute(conn)
            .map_err(|error| format!("Fixture rule update failed: {error}"))?;
        }
        None => {
            sql_query(
                "INSERT INTO email_rules \
                 (id, user_id, bot_id, branch_id, name, priority, conditions_json, actions_json, \
                  stop_processing, is_active, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, 0, 'newsletter', 'archive', true, true, \
                         '2026-12-20 10:30:00+00'::timestamptz, \
                         '2026-12-20 10:30:00+00'::timestamptz)",
            )
            .bind::<SqlUuid, _>(new_id)
            .bind::<SqlUuid, _>(scope.user_id)
            .bind::<SqlUuid, _>(scope.bot_id)
            .bind::<SqlUuid, _>(scope.branch_id)
            .bind::<Text, _>(copy.rule_name)
            .execute(conn)
            .map_err(|error| format!("Fixture rule insert failed: {error}"))?;
            *created += 1;
        }
    }
    Ok(())
}

pub(super) fn seed_signature(
    conn: &mut diesel::PgConnection,
    scope: &FixtureScope<'_>,
    copy: &FixtureCopy,
    created: &mut usize,
) -> Result<(), String> {
    let new_id = fixture_id(scope.user_id, scope.branch_id, "signature:default");
    let old_id = legacy_fixture_id(scope.user_id, "signature:default");
    let existing = sql_query(
        "SELECT id FROM email_signatures \
         WHERE user_id = $1 AND (id = $2 OR id = $3 OR name = $4 OR name = $5) \
         ORDER BY CASE WHEN id = $2 THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(new_id)
    .bind::<SqlUuid, _>(old_id)
    .bind::<Text, _>(copy.signature_name)
    .bind::<Text, _>("Sample signature")
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Fixture signature lookup failed: {error}"))?;
    let row_id = existing.as_ref().map(|row| row.id).unwrap_or(new_id);
    // The sample signature is the caller's default; a second default would make
    // the composer's choice ambiguous after the fixture is loaded.
    sql_query(
        "UPDATE email_signatures SET is_default = false \
         WHERE user_id = $1 AND id <> $2",
    )
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<SqlUuid, _>(row_id)
    .execute(conn)
    .map_err(|error| format!("Fixture signature default update failed: {error}"))?;
    let design = json!({
        "layout": "stacked",
        "accent": "#1f2937",
        "background": "#ffffff",
        "logo_alt": "",
        "name": "Demo User",
        "role": "General Bots Sample Team",
        "email": DEMO_MAILBOX_EMAIL,
        "phone": "",
        "links": [],
        "accounts": [],
        "use_new": true,
        "use_reply": true
    });
    let account_scope = json!({"accounts": [], "use_new": true, "use_reply": true});
    match existing {
        Some(row) => {
            sql_query(
                "UPDATE email_signatures SET content_html = $2, content_plain = $3, \
                 is_default = true, is_active = true, bot_id = $4, branch_id = $5, \
                 name = $6, source_svg = '', design_json = $7, account_scope = $8, \
                 image_cid = NULL, image_alt = NULL, image_jpeg = NULL WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<Text, _>(copy.signature_html)
            .bind::<Text, _>(copy.signature_plain)
            .bind::<SqlUuid, _>(scope.bot_id)
            .bind::<SqlUuid, _>(scope.branch_id)
            .bind::<Varchar, _>(copy.signature_name)
            .bind::<Jsonb, _>(&design)
            .bind::<Jsonb, _>(&account_scope)
            .execute(conn)
            .map_err(|error| format!("Fixture signature update failed: {error}"))?;
        }
        None => {
            sql_query(
                "INSERT INTO email_signatures \
                 (id, user_id, bot_id, branch_id, name, content_html, content_plain, \
                  is_default, is_active, created_at, updated_at, source_svg, design_json, \
                  account_scope, image_cid, image_alt, image_jpeg) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, true, true, \
                         '2026-12-20 11:00:00+00'::timestamptz, \
                         '2026-12-20 11:00:00+00'::timestamptz, '', $8, $9, NULL, NULL, NULL)",
            )
            .bind::<SqlUuid, _>(new_id)
            .bind::<SqlUuid, _>(scope.user_id)
            .bind::<SqlUuid, _>(scope.bot_id)
            .bind::<SqlUuid, _>(scope.branch_id)
            .bind::<Varchar, _>(copy.signature_name)
            .bind::<Text, _>(copy.signature_html)
            .bind::<Text, _>(copy.signature_plain)
            .bind::<Jsonb, _>(&design)
            .bind::<Jsonb, _>(&account_scope)
            .execute(conn)
            .map_err(|error| format!("Fixture signature insert failed: {error}"))?;
            *created += 1;
        }
    }
    Ok(())
}
