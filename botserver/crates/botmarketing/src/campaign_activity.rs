//! #3074 — mirror campaign e-mail engagement onto the XRM contact timeline.
//!
//! Open/click tracking rows are keyed by `marketing_recipients.id`, while the
//! XRM timeline is keyed by `xrm_contacts.id`. This module resolves the link
//! without a cross-schema join and writes one idempotent activity per event.

use chrono::Utc;
use diesel::prelude::*;
use std::collections::HashMap;
use uuid::Uuid;

use crate::schema::{
    bots, xrm_activities, email_tracking, marketing_campaigns, marketing_recipients,
};

/// #4732 — measured email opens/clicks per campaign from the tracking rows.
/// A campaign with tracking rows always reports its true zero; a campaign with
/// no tracking rows keeps whatever snapshot its stored metrics carry.
pub(crate) fn engagement_by_campaign(
    conn: &mut diesel::PgConnection,
    campaign_ids: &[Uuid],
) -> Result<HashMap<Uuid, (i64, i64)>, diesel::result::Error> {
    if campaign_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Option<Uuid>, Option<bool>, Option<bool>)> = email_tracking::table
        .filter(email_tracking::campaign_id.eq_any(campaign_ids))
        .select((
            email_tracking::campaign_id,
            email_tracking::opened,
            email_tracking::clicked,
        ))
        .load(conn)?;
    let mut counts: HashMap<Uuid, (i64, i64)> = HashMap::new();
    for (campaign_id, opened, clicked) in rows {
        let Some(campaign_id) = campaign_id else {
            continue;
        };
        let entry = counts.entry(campaign_id).or_insert((0, 0));
        if opened.unwrap_or(false) {
            entry.0 += 1;
        }
        if clicked.unwrap_or(false) {
            entry.1 += 1;
        }
    }
    Ok(counts)
}

pub(crate) fn mirror_email_event(
    conn: &mut diesel::PgConnection,
    tracking_id: Uuid,
    event: &str,
) {
    let tracked: Option<(Option<Uuid>, Option<Uuid>)> = email_tracking::table
        .filter(email_tracking::id.eq(tracking_id))
        .select((email_tracking::recipient_id, email_tracking::campaign_id))
        .first(conn)
        .optional()
        .unwrap_or(None);
    let Some((recipient_id, campaign_id)) = tracked else {
        return;
    };
    let (recipient_id, campaign_id) = match (recipient_id, campaign_id) {
        (Some(recipient_id), Some(campaign_id)) => (recipient_id, campaign_id),
        _ => return,
    };

    let contact_id: Option<Option<Uuid>> = marketing_recipients::table
        .filter(marketing_recipients::id.eq(recipient_id))
        .select(marketing_recipients::contact_id)
        .first(conn)
        .optional()
        .unwrap_or(None);
    let Some(Some(contact_id)) = contact_id else {
        return;
    };

    let campaign: Option<(Uuid, String, Option<serde_json::Value>)> = marketing_campaigns::table
        .filter(marketing_campaigns::id.eq(campaign_id))
        .select((
            marketing_campaigns::branch_id,
            marketing_campaigns::name,
            marketing_campaigns::metrics,
        ))
        .first(conn)
        .optional()
        .unwrap_or(None);
    let Some((branch_id, name, stored_metrics)) = campaign else {
        return;
    };

    let subject = format!("Email {event}: {name}");
    let already = xrm_activities::table
        .filter(xrm_activities::contact_id.eq(Some(contact_id)))
        .filter(xrm_activities::activity_type.eq("email"))
        .filter(xrm_activities::subject.eq(Some(subject.clone())))
        .count()
        .get_result::<i64>(conn)
        .unwrap_or(1);
    if already > 0 {
        return;
    }

    let (org_id, bot_id): (Uuid, Uuid) = bots::table
        .filter(bots::branch_id.eq(branch_id))
        .select((bots::org_id, bots::id))
        .first(conn)
        .unwrap_or((Uuid::nil(), Uuid::nil()));

    if let Err(e) = diesel::insert_into(xrm_activities::table)
        .values((
            xrm_activities::id.eq(Uuid::new_v4()),
            xrm_activities::org_id.eq(org_id),
            xrm_activities::bot_id.eq(bot_id),
            xrm_activities::branch_id.eq(branch_id),
            xrm_activities::contact_id.eq(Some(contact_id)),
            xrm_activities::activity_type.eq("email"),
            xrm_activities::subject.eq(Some(subject)),
            xrm_activities::created_at.eq(Utc::now()),
        ))
        .execute(conn)
    {
        log::warn!("could not mirror email {event} on contact timeline: {e}");
    }

    // #3074 — derive the dashboard counters from the tracking rows, not from
    // a stale send-time snapshot, so both users see the same honest numbers.
    let opened: i64 = email_tracking::table
        .filter(email_tracking::campaign_id.eq(campaign_id))
        .filter(email_tracking::opened.eq(true))
        .count()
        .get_result(conn)
        .unwrap_or(0);
    let clicked: i64 = email_tracking::table
        .filter(email_tracking::campaign_id.eq(campaign_id))
        .filter(email_tracking::clicked.eq(true))
        .count()
        .get_result(conn)
        .unwrap_or(0);
    let mut metrics = stored_metrics
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_else(Default::default);
    metrics.insert("opened".to_string(), serde_json::json!(opened));
    metrics.insert("clicked".to_string(), serde_json::json!(clicked));
    if let Err(e) = diesel::update(
        marketing_campaigns::table.filter(marketing_campaigns::id.eq(campaign_id)),
    )
    .set(marketing_campaigns::metrics.eq(Some(serde_json::Value::Object(metrics))))
    .execute(conn)
    {
        log::warn!("could not refresh campaign engagement counters: {e}");
    }
}
