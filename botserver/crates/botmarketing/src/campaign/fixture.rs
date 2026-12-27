//! #4732 — deterministic, idempotent Campaigns MVP sample fixture.
//!
//! `POST /api/xrm/campaigns/fixture` (administrator only) seeds fictional
//! lists, contacts, templates, sent email/WhatsApp campaigns with recipients,
//! tracking/events/opens, a suppression row and a reviewed A/B holdout plan
//! into the caller's branch. Every id is a UUIDv5 of `(branch, key)` and every
//! insert uses `ON CONFLICT DO NOTHING`, so rerunning never duplicates rows,
//! overwrites edits or triggers an outbound send.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use diesel::sql_types::{Bool, Text, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use super::fixture_campaigns::{seed_draft_campaign, seed_experiment_campaign, SeedContext};
use super::fixture_channels::{seed_email_campaign, seed_whatsapp_campaign};
use super::fixture_rows::{
    refresh_list_counts, seed_list, seed_membership, seed_suppression, seed_template,
    upsert_contact, TemplateSeed,
};
use crate::state::AppState;

pub const FIXTURE_VERSION: &str = "campaigns-mvp-v1";
/// Dedicated sample branch, matching `botsampledata::sample::SAMPLE_BRANCH_ID`.
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
const FIXTURE_NAMESPACE: Uuid = Uuid::from_u128(0x4732_6d76_7000_0000_0000_0000_0000_0001);
pub(super) const FIXED_TS: &str = "2026-12-01T09:00:00Z";

pub(super) type FixtureContact = (usize, Uuid, String, String);

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixtureCounts {
    pub contacts: i64,
    pub lists: i64,
    pub list_members: i64,
    pub templates: i64,
    pub campaigns: i64,
    pub recipients: i64,
    pub email_tracking: i64,
    pub campaign_events: i64,
    pub email_opens: i64,
    pub suppressions: i64,
}

impl FixtureCounts {
    pub fn total_inserted(&self) -> i64 {
        self.contacts
            + self.lists
            + self.list_members
            + self.templates
            + self.campaigns
            + self.recipients
            + self.email_tracking
            + self.campaign_events
            + self.email_opens
            + self.suppressions
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixtureReport {
    pub fixture: String,
    pub branch_id: Uuid,
    pub inserted: FixtureCounts,
    pub total_inserted: i64,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct BotRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct AdminRow {
    #[diesel(sql_type = Bool)]
    is_admin: bool,
}

pub fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &FIXTURE_NAMESPACE,
        format!("gb-campaigns:{branch}:{key}").as_bytes(),
    )
}

fn internal_error(error: &dyn std::fmt::Display, context: &str) -> (StatusCode, String) {
    let sanitized =
        botsecurity_core::error_sanitizer::log_and_sanitize_str(&error.to_string(), context, None);
    (StatusCode::INTERNAL_SERVER_ERROR, sanitized.error)
}

fn roles_from_headers(headers: &HeaderMap) -> Vec<String> {
    let Some(token) = botsecurity_core::scope::credential_token(headers) else {
        return Vec::new();
    };
    if let Ok(claims) = botsecurity_core::verified_jwt::verify_saas_jwt(&token) {
        if !claims.roles.is_empty() {
            return claims.roles;
        }
    }
    botsecurity_core::lookup_session_cache(&token)
        .map(|entry| entry.roles)
        .unwrap_or_default()
}

fn roles_are_admin(roles: &[String]) -> bool {
    const ADMIN_ROLE_NAMES: &[&str] = &[
        "admin",
        "administrator",
        "superadmin",
        "super_admin",
        "super-admin",
        "super",
        "owner",
    ];
    roles.iter().any(|role| {
        let candidate = role.trim();
        ADMIN_ROLE_NAMES
            .iter()
            .any(|admin| candidate.eq_ignore_ascii_case(admin))
    })
}

fn workspace_admin(
    conn: &mut diesel::PgConnection,
    email: Option<&str>,
) -> Result<bool, diesel::result::Error> {
    let Some(email) = email.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(false);
    };
    let row = diesel::sql_query(
        "SELECT ( \
            EXISTS (SELECT 1 FROM users WHERE is_admin = TRUE AND lower(email) = lower($1)) \
            OR EXISTS (SELECT 1 FROM user_organizations uo \
                       JOIN users u ON u.id = uo.user_id \
                       WHERE lower(uo.role) IN ('admin', 'administrator', 'owner', 'super_admin', 'superadmin', 'super') \
                         AND lower(u.email) = lower($1)) \
         ) AS is_admin",
    )
    .bind::<Text, _>(email)
    .get_result::<AdminRow>(conn)?;
    Ok(row.is_admin)
}

fn bot_context(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<BotRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT org_id, id FROM bots WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC NULLS LAST, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<BotRow>(conn)
    .optional()
}

/// Seeds the whole Campaigns MVP fixture for one branch. All rows use fixed
/// UUIDv5 ids and `ON CONFLICT DO NOTHING`; the return counts only new rows.
pub fn seed_campaigns_fixture(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch: Uuid,
) -> Result<FixtureCounts, diesel::result::Error> {
    let mut counts = FixtureCounts::default();
    let mut contacts = Vec::new();
    for index in 1..=12usize {
        let email = format!("sample.contact{index:02}@example.com");
        let name = format!("Sample Contact {index:02}");
        let (id, affected) = upsert_contact(
            conn, branch, &format!("contact:{index:02}"), &email, Some(&name), true,
        )?;
        counts.contacts += affected;
        contacts.push((index, id, email, name));
    }
    let suppressed_email = "suppressed.contact@example.com";
    let (suppressed_id, affected) = upsert_contact(
        conn, branch, "contact:suppressed", suppressed_email,
        Some("Sample Suppressed Contact"), false,
    )?;
    counts.contacts += affected;
    let suppressed = (
        suppressed_id,
        suppressed_email.to_string(),
        "Sample Suppressed Contact".to_string(),
    );

    let (newsletter_id, inserted) = seed_list(
        conn, org_id, bot_id, branch, "list:newsletter",
        "Sample newsletter audience", "Fictional subscribers for the Campaigns sample.",
    )?;
    counts.lists += inserted;
    let (vip_id, inserted) = seed_list(
        conn, org_id, bot_id, branch, "list:vip",
        "Sample VIP audience", "Fictional high-intent subscribers for the Campaigns sample.",
    )?;
    counts.lists += inserted;
    for (index, contact_id, _, _) in &contacts {
        counts.list_members += seed_membership(conn, newsletter_id, *contact_id)?;
        if *index <= 5 {
            counts.list_members += seed_membership(conn, vip_id, *contact_id)?;
        }
    }
    counts.list_members += seed_membership(conn, newsletter_id, suppressed_id)?;
    refresh_list_counts(conn, newsletter_id)?;
    refresh_list_counts(conn, vip_id)?;
    counts.suppressions += seed_suppression(
        conn, branch, "suppression:email", suppressed_email, "unsubscribed",
    )?;

    let (template_email_id, inserted) = seed_template(
        conn, org_id, bot_id, branch,
        &TemplateSeed {
            key: "template:welcome",
            name: "Sample welcome message",
            channel: "email",
            subject: Some("Welcome, {{first_name}}"),
            body: "Hi {{first_name}},\n\nThanks for subscribing to this fictional sample. Your account is ready.\n\nSample team",
        },
    )?;
    counts.templates += inserted;
    let (template_whatsapp_id, inserted) = seed_template(
        conn, org_id, bot_id, branch,
        &TemplateSeed {
            key: "template:whatsapp",
            name: "Sample WhatsApp reminder",
            channel: "whatsapp",
            subject: None,
            body: "Hi {{first_name}}, this is a fictional appointment reminder.",
        },
    )?;
    counts.templates += inserted;

    let context = SeedContext {
        org_id,
        bot_id,
        branch,
        list_id: newsletter_id,
        template_email_id,
        template_whatsapp_id,
    };
    seed_email_campaign(conn, &context, &contacts, &suppressed, &mut counts)?;
    seed_whatsapp_campaign(conn, &context, &contacts, &suppressed, &mut counts)?;
    seed_draft_campaign(conn, &context, &mut counts)?;
    seed_experiment_campaign(conn, &context, &contacts, &suppressed, &mut counts)?;
    Ok(counts)
}

/// Lazily seeds the dedicated sample branch on first Campaigns API access.
pub fn ensure_sample_fixture_for_branch(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<(), diesel::result::Error> {
    if branch_id != SAMPLE_BRANCH_ID {
        return Ok(());
    }
    ensure_sample_fixture(conn)
}

/// Seeds the dedicated sample branch when it exists; safe to call repeatedly.
pub fn ensure_sample_fixture(conn: &mut diesel::PgConnection) -> Result<(), diesel::result::Error> {
    let sample = diesel::sql_query("SELECT id FROM branches WHERE id = $1")
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .get_result::<IdRow>(conn)
        .optional()?;
    if sample.is_none() {
        return Ok(());
    }
    let Some(context) = bot_context(conn, SAMPLE_BRANCH_ID)? else {
        return Ok(());
    };
    let inserted = seed_campaigns_fixture(conn, context.org_id, context.id, SAMPLE_BRANCH_ID)?;
    if inserted.total_inserted() > 0 {
        log::info!(
            "campaigns: sample fixture seeded ({} rows)",
            inserted.total_inserted()
        );
    }
    Ok(())
}

/// `POST /api/xrm/campaigns/fixture` — explicit administrator seed action.
pub async fn seed_fixture(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<FixtureReport>, (StatusCode, String)> {
    let (_, default_branch_id, _) = state.get_scope();
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal_error(&error, "campaigns_fixture_pool"))?;
    let role_admin = roles_are_admin(&roles_from_headers(&headers));
    let email = crate::scope::email_from_jwt(&headers)
        .or_else(|| crate::scope::email_from_session(&headers));
    let db_admin = workspace_admin(&mut conn, email.as_deref())
        .map_err(|error| internal_error(&error, "campaigns_fixture_admin"))?;
    if !role_admin && !db_admin {
        return Err((
            StatusCode::FORBIDDEN,
            "administrator access is required to load the sample fixture".to_string(),
        ));
    }
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or(default_branch_id);
    let Some(context) = bot_context(&mut conn, branch_id)
        .map_err(|error| internal_error(&error, "campaigns_fixture_context"))?
    else {
        return Err((
            StatusCode::CONFLICT,
            "the workspace needs a bot before the campaign sample fixture can be loaded".to_string(),
        ));
    };
    let inserted = seed_campaigns_fixture(&mut conn, context.org_id, context.id, branch_id)
        .map_err(|error| internal_error(&error, "campaigns_fixture_seed"))?;
    Ok(Json(FixtureReport {
        fixture: FIXTURE_VERSION.to_string(),
        branch_id,
        total_inserted: inserted.total_inserted(),
        inserted,
    }))
}
