//! Row-level idempotent insert helpers for the Campaigns MVP fixture (#4732).

use chrono::{DateTime, Utc};
use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use super::fixture::{fixture_id, FIXED_TS, FIXTURE_VERSION};

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub(super) fn fixed_time() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(FIXED_TS)
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|_| DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now))
}

fn contact_id_by_email(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    email: &str,
) -> Result<Option<Uuid>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id FROM marketing_contacts \
         WHERE branch_id = $1 AND lower(btrim(email)) = lower(btrim($2)) LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(email)
    .get_result::<IdRow>(conn)
    .optional()
    .map(|row| row.map(|value| value.id))
}

pub(super) fn upsert_contact(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    key: &str,
    email: &str,
    name: Option<&str>,
    subscribed: bool,
) -> Result<(Uuid, i64), diesel::result::Error> {
    let id = fixture_id(branch, key);
    let metadata = json!({ "fixture": FIXTURE_VERSION, "consent_email": subscribed });
    let affected = diesel::sql_query(
        "INSERT INTO marketing_contacts \
            (id, branch_id, list_id, email, name, phone, metadata, subscribed, created_at, updated_at) \
         VALUES ($1, $2, NULL, $3, $4, NULL, $5, $6, \
                 TIMESTAMPTZ '2026-12-01T09:00:00Z', TIMESTAMPTZ '2026-12-01T09:00:00Z') \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(email)
    .bind::<Nullable<Text>, _>(name)
    .bind::<Jsonb, _>(metadata)
    .bind::<Bool, _>(subscribed)
    .execute(conn)? as i64;
    let resolved = match contact_id_by_email(conn, branch, email)? {
        Some(existing) => existing,
        None => id,
    };
    Ok((resolved, affected))
}

pub(super) fn seed_list(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch: Uuid,
    key: &str,
    name: &str,
    description: &str,
) -> Result<(Uuid, i64), diesel::result::Error> {
    let id = fixture_id(branch, key);
    let affected = diesel::sql_query(
        "INSERT INTO marketing_lists \
            (id, org_id, bot_id, name, list_type, query_text, contact_count, created_at, updated_at, \
             branch_id, description, member_count, is_dynamic, criteria) \
         VALUES ($1, $2, $3, $4, 'static', NULL, 0, \
                 TIMESTAMPTZ '2026-12-01T09:00:00Z', TIMESTAMPTZ '2026-12-01T09:00:00Z', \
                 $5, $6, 0, false, '{}'::jsonb) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(name)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(description)
    .execute(conn)? as i64;
    Ok((id, affected))
}

pub(super) fn seed_membership(
    conn: &mut diesel::PgConnection,
    list_id: Uuid,
    contact_id: Uuid,
) -> Result<i64, diesel::result::Error> {
    Ok(diesel::sql_query(
        "INSERT INTO marketing_list_contacts (list_id, contact_id, added_at) \
         VALUES ($1, $2, TIMESTAMPTZ '2026-12-01T09:00:00Z') \
         ON CONFLICT (list_id, contact_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(list_id)
    .bind::<SqlUuid, _>(contact_id)
    .execute(conn)? as i64)
}

pub(super) fn refresh_list_counts(
    conn: &mut diesel::PgConnection,
    list_id: Uuid,
) -> Result<(), diesel::result::Error> {
    diesel::sql_query(
        "UPDATE marketing_lists SET \
            member_count = (SELECT count(*) FROM marketing_list_contacts WHERE list_id = $1), \
            contact_count = (SELECT count(*) FROM marketing_list_contacts WHERE list_id = $1), \
            updated_at = TIMESTAMPTZ '2026-12-01T09:00:00Z' \
         WHERE id = $1",
    )
    .bind::<SqlUuid, _>(list_id)
    .execute(conn)?;
    Ok(())
}

pub(super) struct TemplateSeed<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub channel: &'a str,
    pub subject: Option<&'a str>,
    pub body: &'a str,
}

pub(super) fn seed_template(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch: Uuid,
    seed: &TemplateSeed<'_>,
) -> Result<(Uuid, i64), diesel::result::Error> {
    let id = fixture_id(branch, seed.key);
    let affected = diesel::sql_query(
        "INSERT INTO marketing_templates \
            (id, org_id, bot_id, name, channel, subject, body, media_url, ai_prompt, \
             variables, approved, meta_template_id, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, NULL, '[]'::jsonb, true, NULL, \
                 TIMESTAMPTZ '2026-12-01T09:00:00Z', TIMESTAMPTZ '2026-12-01T09:00:00Z', $8) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(seed.name)
    .bind::<Text, _>(seed.channel)
    .bind::<Nullable<Text>, _>(seed.subject)
    .bind::<Text, _>(seed.body)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)? as i64;
    Ok((id, affected))
}

pub(super) fn seed_suppression(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    key: &str,
    email: &str,
    reason: &str,
) -> Result<i64, diesel::result::Error> {
    Ok(diesel::sql_query(
        "INSERT INTO marketing_suppressions (id, branch_id, email, channel, reason, created_at) \
         VALUES ($1, $2, $3, 'email', $4, TIMESTAMPTZ '2026-12-01T09:00:00Z') \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch, key))
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(email)
    .bind::<Text, _>(reason)
    .execute(conn)? as i64)
}

pub(super) struct CampaignSeed<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub channel: &'a str,
    pub status: &'a str,
    pub list_id: Uuid,
    pub template_id: Option<Uuid>,
    pub subject: &'a str,
    pub body: &'a str,
    pub budget: &'a str,
    pub sent: bool,
    pub extra_metrics: Value,
}

pub(super) fn seed_campaign(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch: Uuid,
    seed: &CampaignSeed<'_>,
) -> Result<i64, diesel::result::Error> {
    let id = fixture_id(branch, seed.key);
    let mut metrics = json!({
        "subject": seed.subject,
        "body": seed.body,
        "list_id": seed.list_id.to_string(),
    });
    if let (Some(map), Some(template_id)) = (metrics.as_object_mut(), seed.template_id) {
        map.insert("template_id".to_string(), json!(template_id.to_string()));
    }
    if let (Some(map), Some(extra)) = (metrics.as_object_mut(), seed.extra_metrics.as_object()) {
        for (name, value) in extra {
            map.insert(name.clone(), value.clone());
        }
    }
    let stamp = fixed_time();
    let sent_at = if seed.sent { Some(stamp) } else { None };
    let affected = diesel::sql_query(
        "INSERT INTO marketing_campaigns \
            (id, org_id, bot_id, name, status, campaign_type, content_template, starts_at, sent_at, \
             ends_at, metrics, budget, created_at, updated_at, deal_id, branch_id, run_offset, \
             pause_requested, stop_requested, started_at, completed_at) \
         VALUES ($1, $2, $3, $4, $5, $6, '{}'::jsonb, $7, $8, NULL, $9, $10::numeric, \
                 TIMESTAMPTZ '2026-12-01T09:00:00Z', TIMESTAMPTZ '2026-12-01T09:00:00Z', \
                 NULL, $11, 0, false, false, $7, $8) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(seed.name)
    .bind::<Text, _>(seed.status)
    .bind::<Text, _>(seed.channel)
    .bind::<Nullable<Timestamptz>, _>(Some(stamp))
    .bind::<Nullable<Timestamptz>, _>(sent_at)
    .bind::<Jsonb, _>(metrics)
    .bind::<Text, _>(seed.budget)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)? as i64;
    Ok(affected)
}

pub(super) struct RecipientSeed<'a> {
    pub key: &'a str,
    pub campaign_id: Uuid,
    pub contact_id: Uuid,
    pub channel: &'a str,
    pub list_id: Uuid,
    pub status: &'a str,
    pub email: &'a str,
    pub name: Option<&'a str>,
    pub sent_at: Option<DateTime<Utc>>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub failed_at: Option<DateTime<Utc>>,
    pub error_message: Option<&'a str>,
    pub response: Option<Value>,
    pub opened_at: Option<DateTime<Utc>>,
    pub clicked_at: Option<DateTime<Utc>>,
}

pub(super) fn seed_recipient(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    seed: &RecipientSeed<'_>,
) -> Result<(Uuid, i64), diesel::result::Error> {
    let id = fixture_id(branch, &format!("recipient:{}", seed.key));
    let affected = diesel::sql_query(
        "INSERT INTO marketing_recipients \
            (id, campaign_id, contact_id, deal_id, channel, status, sent_at, delivered_at, \
             failed_at, error_message, response, created_at, branch_id, list_id, email, name, \
             opened_at, clicked_at) \
         VALUES ($1, $2, $3, NULL, $4, $5, $6, $7, $8, $9, $10, \
                 TIMESTAMPTZ '2026-12-01T09:00:00Z', $11, $12, $13, $14, $15, $16) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(seed.campaign_id)
    .bind::<SqlUuid, _>(seed.contact_id)
    .bind::<Text, _>(seed.channel)
    .bind::<Text, _>(seed.status)
    .bind::<Nullable<Timestamptz>, _>(seed.sent_at)
    .bind::<Nullable<Timestamptz>, _>(seed.delivered_at)
    .bind::<Nullable<Timestamptz>, _>(seed.failed_at)
    .bind::<Nullable<Text>, _>(seed.error_message)
    .bind::<Nullable<Jsonb>, _>(seed.response.clone())
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(seed.list_id)
    .bind::<Text, _>(seed.email)
    .bind::<Nullable<Text>, _>(seed.name)
    .bind::<Nullable<Timestamptz>, _>(seed.opened_at)
    .bind::<Nullable<Timestamptz>, _>(seed.clicked_at)
    .execute(conn)? as i64;
    Ok((id, affected))
}

pub(super) fn seed_tracking(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    key: &str,
    recipient_id: Uuid,
    campaign_id: Uuid,
    opened: bool,
    clicked: bool,
) -> Result<i64, diesel::result::Error> {
    let id = fixture_id(branch, &format!("tracking:{key}"));
    let open_token = fixture_id(branch, &format!("tracking-token:{key}"));
    let fixed = fixed_time();
    let affected = diesel::sql_query(
        "INSERT INTO email_tracking \
            (id, recipient_id, campaign_id, message_id, open_token, open_tracking_enabled, \
             opened, opened_at, clicked, clicked_at, ip_address, user_agent, created_at) \
         VALUES ($1, $2, $3, NULL, $4, true, $5, $6, $7, $8, NULL, NULL, \
                 TIMESTAMPTZ '2026-12-01T09:00:00Z') \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(recipient_id)
    .bind::<SqlUuid, _>(campaign_id)
    .bind::<SqlUuid, _>(open_token)
    .bind::<Bool, _>(opened)
    .bind::<Nullable<Timestamptz>, _>(opened.then_some(fixed))
    .bind::<Bool, _>(clicked)
    .bind::<Nullable<Timestamptz>, _>(clicked.then_some(fixed))
    .execute(conn)? as i64;
    Ok(affected)
}

pub(super) fn seed_open(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    key: &str,
    campaign_id: Uuid,
    email: &str,
) -> Result<i64, diesel::result::Error> {
    Ok(diesel::sql_query(
        "INSERT INTO marketing_email_opens \
            (id, branch_id, campaign_id, email, opened_at, ip_address, user_agent) \
         VALUES ($1, $2, $3, $4, TIMESTAMPTZ '2026-12-01T09:05:00Z', NULL, NULL) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch, &format!("open:{key}")))
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(campaign_id)
    .bind::<Text, _>(email)
    .execute(conn)? as i64)
}

pub(super) struct EventSeed<'a> {
    pub key: &'a str,
    pub campaign_id: Uuid,
    pub channel: Option<&'a str>,
    pub event_type: &'a str,
    pub email: Option<&'a str>,
    pub status: Option<&'a str>,
}

pub(super) fn seed_event(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    seed: &EventSeed<'_>,
) -> Result<i64, diesel::result::Error> {
    Ok(diesel::sql_query(
        "INSERT INTO marketing_campaign_events \
            (id, branch_id, campaign_id, channel, event_type, recipient_email, status, error_message, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, TIMESTAMPTZ '2026-12-01T09:00:00Z') \
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch, &format!("event:{}", seed.key)))
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(seed.campaign_id)
    .bind::<Nullable<Text>, _>(seed.channel)
    .bind::<Text, _>(seed.event_type)
    .bind::<Nullable<Text>, _>(seed.email)
    .bind::<Nullable<Text>, _>(seed.status)
    .execute(conn)? as i64)
}
