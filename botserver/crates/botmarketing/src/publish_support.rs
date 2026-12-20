//! Helpers shared by the campaign publish fan-out (#2536).
//!
//! Kept out of `publish.rs` so the route handler stays within the file-size
//! limit while the channel gate and typed-error logic remain in one place.

use axum::http::StatusCode;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::compliance::suppression::hydrate_suppressions;
use crate::compliance::ChannelError;
use crate::schema::{
    marketing_campaign_events, marketing_campaigns, marketing_contacts, marketing_list_contacts,
    marketing_publish_keys, marketing_recipients, xrm_contacts,
};
use crate::state::AppState;

/// Minimal HTML tag stripper for WhatsApp/Instagram plain-text payloads.
pub(crate) fn plain_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
            out.push(' ');
        } else if !in_tag {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One resolved recipient: `(contact_id, email, name, phone, subscribed, metadata)`.
pub(crate) type RecipientRow = (
    Uuid,
    String,
    Option<String>,
    Option<String>,
    Option<bool>,
    Option<Value>,
);

/// #2536/#3074 — resolve the audience for one publish. Membership lives in
/// `marketing_contacts`; a saved segment materializes into
/// `marketing_list_contacts`, so fall back to the XRM rows behind it. Consent
/// columns stay on the tuple because the per-channel gate runs again at send
/// time. XRM suppression is applied here, never at list-refresh time.
pub(crate) fn resolve_recipients(
    conn: &mut diesel::PgConnection,
    campaign: &crate::campaigns::XrmCampaign,
    list_id: Uuid,
) -> Result<Vec<RecipientRow>, (StatusCode, String)> {
    let mut contact_rows: Vec<RecipientRow> = marketing_contacts::table
        .inner_join(
            marketing_list_contacts::table
                .on(marketing_list_contacts::contact_id.eq(marketing_contacts::id)),
        )
        .filter(marketing_list_contacts::list_id.eq(list_id))
        .filter(marketing_contacts::branch_id.eq(campaign.branch_id))
        .select((
            marketing_contacts::id,
            marketing_contacts::email,
            marketing_contacts::name,
            marketing_contacts::phone,
            marketing_contacts::subscribed,
            marketing_contacts::metadata,
        ))
        .load(conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Recipients query: {e}")))?;

    if contact_rows.is_empty() {
        contact_rows = marketing_contacts::table
            .filter(marketing_contacts::list_id.eq(list_id))
            .select((
                marketing_contacts::id,
                marketing_contacts::email,
                marketing_contacts::name,
                marketing_contacts::phone,
                marketing_contacts::subscribed,
                marketing_contacts::metadata,
            ))
            .load(conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Recipients query: {e}")))?;
    }

    if contact_rows.is_empty() {
        let member_ids: Vec<Uuid> = marketing_list_contacts::table
            .filter(marketing_list_contacts::list_id.eq(list_id))
            .select(marketing_list_contacts::contact_id)
            .load(conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Membership query: {e}")))?;
        let rows: Vec<(
            Uuid,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<Value>,
        )> = xrm_contacts::table
            .filter(xrm_contacts::id.eq_any(member_ids))
            .filter(xrm_contacts::branch_id.eq(campaign.branch_id))
            .select((
                xrm_contacts::id,
                xrm_contacts::email,
                xrm_contacts::first_name,
                xrm_contacts::phone,
                xrm_contacts::custom_fields,
            ))
            .load(conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Membership query: {e}")))?;
        contact_rows = rows
            .into_iter()
            .map(|(id, email, name, phone, custom)| {
                let subscribed = crate::segment::consent_flags(custom.as_ref()).email;
                (
                    id,
                    email.unwrap_or_else(Default::default),
                    name,
                    phone,
                    subscribed,
                    custom,
                )
            })
            .collect();
    }

    let suppressed = crate::segment::suppressed_xrm_emails(conn, campaign.branch_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Suppression query: {e}")))?;
    let contacts: Vec<RecipientRow> = contact_rows
        .into_iter()
        .filter(|(_, email, _, _, _, _)| !suppressed.contains(&email.trim().to_lowercase()))
        .collect();

    if contacts.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "No recipients resolved for this list".to_string()));
    }
    Ok(contacts)
}

fn validated_publish_key(key: Option<&str>) -> Result<Option<&str>, (StatusCode, String)> {
    let Some(key) = key.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if key.len() > 200 {
        return Err((
            StatusCode::BAD_REQUEST,
            "idempotency_key must be at most 200 characters".to_string(),
        ));
    }
    Ok(Some(key))
}

/// #4310 — replay a finished publish before resolving recipients again. A
/// retry after a lost response must return the stored result even if list
/// membership or consent changed after the original fan-out.
pub(crate) fn lookup_publish_result(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    key: Option<&str>,
) -> Result<Option<Value>, (StatusCode, String)> {
    let Some(key) = validated_publish_key(key)? else {
        return Ok(None);
    };
    let stored: Option<Option<Value>> = marketing_publish_keys::table
        .filter(marketing_publish_keys::campaign_id.eq(campaign_id))
        .filter(marketing_publish_keys::idempotency_key.eq(key))
        .select(marketing_publish_keys::result)
        .first(conn)
        .optional()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Idempotency lookup: {e}")))?;
    match stored.flatten() {
        Some(mut result) => {
            if let Some(object) = result.as_object_mut() {
                object.insert("deduped".to_string(), json!(true));
            }
            Ok(Some(result))
        }
        None => Ok(None),
    }
}

/// #3363 — validate and atomically claim the optional idempotency key.
///
/// `Ok(None)` means the caller owns the fan-out (either no key was sent or the
/// claim succeeded). `Ok(Some(prior))` means an earlier request with the same
/// key already finished and its result must be replayed unchanged.
pub(crate) fn begin_publish(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    key: Option<&str>,
) -> Result<Option<Value>, (StatusCode, String)> {
    let Some(key) = validated_publish_key(key)? else {
        return Ok(None);
    };

    let claimed = diesel::insert_into(marketing_publish_keys::table)
        .values((
            marketing_publish_keys::id.eq(Uuid::new_v4()),
            marketing_publish_keys::campaign_id.eq(campaign_id),
            marketing_publish_keys::idempotency_key.eq(key),
            marketing_publish_keys::created_at.eq(chrono::Utc::now()),
        ))
        .on_conflict((
            marketing_publish_keys::campaign_id,
            marketing_publish_keys::idempotency_key,
        ))
        .do_nothing()
        .execute(conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Idempotency claim: {e}")))?;
    if claimed == 1 {
        return Ok(None);
    }

    if let Some(prior) = lookup_publish_result(conn, campaign_id, Some(key))? {
        return Ok(Some(prior));
    }
    Err((
        StatusCode::CONFLICT,
        "A publish with this idempotency key is already in progress".to_string(),
    ))
}

/// #3363 — remember the finished fan-out so a retry can replay it.
pub(crate) fn finish_publish(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    key: Option<&str>,
    result: &Value,
) {
    let Some(key) = key.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    if let Err(error) = diesel::update(
        marketing_publish_keys::table
            .filter(marketing_publish_keys::campaign_id.eq(campaign_id))
            .filter(marketing_publish_keys::idempotency_key.eq(key)),
    )
    .set((
        marketing_publish_keys::result.eq(Some(result.clone())),
        marketing_publish_keys::completed_at.eq(Some(chrono::Utc::now())),
    ))
    .execute(conn)
    {
        log::error!("publish result not stored for idempotency key: {error}");
    }
}

/// #3363 — an attempt that sent nothing releases its key so the same operation
/// can be retried instead of receiving a permanent "in progress" answer.
pub(crate) fn abandon_publish(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    key: Option<&str>,
) {
    let Some(key) = key.map(str::trim).filter(|value| !value.is_empty()) else {
        return;
    };
    if let Err(error) = diesel::delete(
        marketing_publish_keys::table
            .filter(marketing_publish_keys::campaign_id.eq(campaign_id))
            .filter(marketing_publish_keys::idempotency_key.eq(key)),
    )
    .execute(conn)
    {
        log::error!("publish claim not released for idempotency key: {error}");
    }
}

pub(crate) async fn publish_instagram(
    state: &Arc<AppState>,
    bot_id: &Uuid,
    image_url: &str,
    caption: &str,
) -> Result<String, String> {
    let inner = state.get_config.clone();
    let get_config: botinstagram::state::GetConfigFn = std::sync::Arc::new(move |bot_id_str, key, default| {
        inner(&Uuid::parse_str(bot_id_str).unwrap_or_else(|_| Uuid::nil()), key, default)
    });
    let adapter = botinstagram::adapter::InstagramAdapter::with_config(&get_config, &bot_id.to_string());
    adapter
        .post_to_instagram(image_url, caption)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) fn set_recipient_state(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    contact_id: Uuid,
    status: &str,
    error_message: Option<&str>,
) -> diesel::QueryResult<usize> {
    let target = marketing_recipients::table
        .filter(marketing_recipients::campaign_id.eq(campaign_id))
        .filter(marketing_recipients::contact_id.eq(contact_id));
    if status == "failed" {
        diesel::update(target)
            .set((
                marketing_recipients::status.eq(status),
                marketing_recipients::failed_at.eq(Some(chrono::Utc::now())),
                marketing_recipients::error_message.eq(error_message.map(String::from)),
            ))
            .execute(conn)
    } else if status == "sent" {
        diesel::update(target)
            .set((
                marketing_recipients::status.eq(status),
                marketing_recipients::sent_at.eq(Some(chrono::Utc::now())),
                marketing_recipients::error_message.eq(error_message.map(String::from)),
            ))
            .execute(conn)
    } else {
        // Compliance skip: record the status only, never a send timestamp.
        diesel::update(target)
            .set((
                marketing_recipients::status.eq(status),
                marketing_recipients::error_message.eq(error_message.map(String::from)),
            ))
            .execute(conn)
    }
}

pub(crate) fn merge_metrics(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    totals: &Map<String, Value>,
) -> diesel::QueryResult<()> {
    let mut stored: Value = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(campaign_id))
        .select(marketing_campaigns::metrics)
        .first::<Option<Value>>(conn)
        .optional()?
        .flatten()
        .unwrap_or_else(|| json!({}));

    let total_sent: i64 = totals.values().map(|v| v["sent"].as_i64().unwrap_or(0)).sum();
    let total_failed: i64 = totals.values().map(|v| v["failed"].as_i64().unwrap_or(0)).sum();

    if let Some(obj) = stored.as_object_mut() {
        let sent = obj.get("sent").and_then(|v| v.as_i64()).unwrap_or(0) + total_sent;
        let failed = obj.get("failed").and_then(|v| v.as_i64()).unwrap_or(0) + total_failed;
        obj.insert("sent".into(), json!(sent));
        obj.insert("failed".into(), json!(failed));
        obj.insert("channels".into(), json!(totals));
    }

    diesel::update(marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)))
        .set((
            marketing_campaigns::metrics.eq(Some(stored)),
            marketing_campaigns::status.eq(Some(if total_failed > 0 && total_sent == 0 {
                "failed"
            } else {
                "completed"
            })),
        ))
        .execute(conn)?;

    Ok(())
}

/// #2536 — hydrate the durable do-not-contact list before a publish fan-out.
pub(crate) fn hydrate_gate(conn: &mut diesel::PgConnection) {
    if let Err(error) = hydrate_suppressions(conn) {
        log::error!("publish could not hydrate suppressions: {error}");
    }
}

/// #2536 — uniform handling for a channel with no provider: a typed error for
/// the response plus an event row for the monitor. No send is attempted.
pub(crate) fn channel_failure(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    campaign_id: Uuid,
    channel: &str,
) -> Value {
    let error = ChannelError::UnsupportedChannel {
        channel: channel.to_string(),
    };
    record_skip_event(conn, branch_id, campaign_id, channel, None, error.code());
    error.to_value()
}

/// Logs a failed recipient-state write instead of silently discarding it.
/// Persisted status is what drives retry, dead-letter and bounce reporting.
pub(crate) fn log_state_result(result: diesel::QueryResult<usize>, context: &str) {
    if let Err(error) = result {
        log::error!("publish state not persisted ({context}): {error}");
    }
}

/// Records a compliance skip in the campaign event stream. Best effort: a
/// monitoring write must never fail a send, but a failure is always logged.
pub(crate) fn record_skip_event(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    campaign_id: Uuid,
    channel: &str,
    recipient_email: Option<&str>,
    status: &str,
) {
    if let Err(error) = diesel::insert_into(marketing_campaign_events::table)
        .values((
            marketing_campaign_events::branch_id.eq(branch_id),
            marketing_campaign_events::campaign_id.eq(campaign_id),
            marketing_campaign_events::channel.eq(Some(channel.to_string())),
            marketing_campaign_events::event_type.eq("skip".to_string()),
            marketing_campaign_events::recipient_email.eq(recipient_email.map(str::to_string)),
            marketing_campaign_events::status.eq(Some(status.to_string())),
        ))
        .execute(conn)
    {
        log::error!("publish skip event not recorded for campaign {campaign_id}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::plain_text;

    #[test]
    fn plain_text_strips_tags_and_collapses_whitespace() {
        assert_eq!(plain_text("<p>Hello <b>world</b></p>"), "Hello world");
        assert_eq!(plain_text(""), "");
    }
}
