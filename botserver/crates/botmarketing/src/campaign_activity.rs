//! #3074 — mirror campaign e-mail engagement onto the CRM contact timeline.
//!
//! Open/click tracking rows are keyed by `marketing_recipients.id`, while the
//! CRM timeline is keyed by `crm_contacts.id`. This module resolves the link
//! without a cross-schema join and writes one idempotent activity per event.

use chrono::Utc;
use diesel::prelude::*;
use uuid::Uuid;

use crate::schema::{
    bots, crm_activities, email_tracking, marketing_campaigns, marketing_recipients,
};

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
    let already = crm_activities::table
        .filter(crm_activities::contact_id.eq(Some(contact_id)))
        .filter(crm_activities::activity_type.eq("email"))
        .filter(crm_activities::subject.eq(Some(subject.clone())))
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

    if let Err(e) = diesel::insert_into(crm_activities::table)
        .values((
            crm_activities::id.eq(Uuid::new_v4()),
            crm_activities::org_id.eq(org_id),
            crm_activities::bot_id.eq(bot_id),
            crm_activities::branch_id.eq(branch_id),
            crm_activities::contact_id.eq(Some(contact_id)),
            crm_activities::activity_type.eq("email"),
            crm_activities::subject.eq(Some(subject)),
            crm_activities::created_at.eq(Utc::now()),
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
