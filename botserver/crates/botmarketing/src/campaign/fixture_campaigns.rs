//! Campaign-level seed builders for the Campaigns MVP fixture (#4732).

use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use super::experiment::{self, ExperimentWeights};
use super::fixture::{FixtureContact, FixtureCounts, FIXED_TS};
use super::fixture_rows::{
    fixed_time, seed_campaign, seed_event, seed_open, seed_recipient, seed_tracking,
    CampaignSeed, EventSeed, RecipientSeed,
};

#[derive(Clone, Copy)]
pub(super) struct SeedContext {
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch: Uuid,
    pub list_id: Uuid,
    pub template_email_id: Uuid,
    pub template_whatsapp_id: Uuid,
}

pub(super) type Suppressed = (Uuid, String, String);

pub(super) fn approval() -> Value {
    json!({
        "state": "approved",
        "requested_by": "sample.owner@example.com",
        "requested_at": FIXED_TS,
        "decided_by": "sample.reviewer@example.com",
        "decided_at": FIXED_TS
    })
}

pub(super) fn event<'a>(
    key: &'a str,
    campaign_id: Uuid,
    channel: &'a str,
    event_type: &'a str,
    email: &'a str,
    status: &'a str,
) -> EventSeed<'a> {
    EventSeed {
        key,
        campaign_id,
        channel: Some(channel),
        event_type,
        email: Some(email),
        status: Some(status),
    }
}

pub(super) fn seed_draft_campaign(
    conn: &mut diesel::PgConnection,
    context: &SeedContext,
    counts: &mut FixtureCounts,
) -> Result<(), diesel::result::Error> {
    counts.campaigns += seed_campaign(
        conn,
        context.org_id,
        context.bot_id,
        context.branch,
        &CampaignSeed {
            key: "campaign:draft-launch",
            name: "Sample draft launch",
            channel: "email",
            status: "draft",
            list_id: context.list_id,
            template_id: Some(context.template_email_id),
            subject: "A sample launch draft",
            body: "<p>Hello {{first_name}}, edit this fictional draft before sending.</p>",
            budget: "0.00",
            sent: false,
            extra_metrics: json!({ "approval": { "state": "none" } }),
        },
    )?;
    Ok(())
}

pub(super) fn seed_experiment_campaign(
    conn: &mut diesel::PgConnection,
    context: &SeedContext,
    contacts: &[FixtureContact],
    suppressed: &Suppressed,
    counts: &mut FixtureCounts,
) -> Result<(), diesel::result::Error> {
    let fixed: DateTime<Utc> = fixed_time();
    let campaign_id = super::fixture::fixture_id(context.branch, "campaign:ab-holdout");
    let weights = ExperimentWeights { a: 45.0, b: 45.0, holdout: 10.0 };
    let subject_a = "Your sample invite";
    let body_a = "<p>Hello {{first_name}}, join our fictional launch.</p>";
    let subject_b = "A different sample invite";
    let body_b = "<p>Hi {{first_name}}, here is another fictional launch note.</p>";
    let list_text = context.list_id.to_string();
    let version = experiment::version_for_definition(
        &list_text, weights, subject_a, body_a, subject_b, body_b,
        "external-conversion", 72.0,
    );
    let eligible_ids: Vec<Uuid> = contacts.iter().map(|row| row.1).collect();
    let roster_hash = experiment::roster_hash(&eligible_ids);
    let (groups, allocation) = experiment::assign_ids(&version, weights, &eligible_ids);
    let mut opened = [0i64; 3];
    let mut clicked = [0i64; 3];
    let mut seen = [0i64; 3];
    for (position, contact_id, email, name) in contacts {
        let group_index = match groups.get(contact_id) {
            Some(experiment::ExperimentGroup::VariantA) => 0,
            Some(experiment::ExperimentGroup::VariantB) => 1,
            _ => 2,
        };
        let seen_here = seen[group_index];
        seen[group_index] += 1;
        let is_open = match group_index {
            0 => seen_here < allocation.a.min(3) as i64,
            1 => seen_here < allocation.b.min(3) as i64,
            _ => false,
        };
        let is_click = match group_index {
            0 => seen_here < allocation.a.min(1) as i64,
            1 => seen_here < allocation.b.min(2) as i64,
            _ => false,
        };
        if group_index < 2 {
            if is_open { opened[group_index] += 1; }
            if is_click { clicked[group_index] += 1; }
        }
        let group_key = match group_index { 0 => "a", 1 => "b", _ => "holdout" };
        let (status, error) = if group_index == 2 {
            ("skipped", Some("experiment_holdout"))
        } else {
            ("sent", None)
        };
        let seed = RecipientSeed {
            key: &format!("ab:{position}"),
            campaign_id,
            contact_id: *contact_id,
            channel: "email",
            list_id: context.list_id,
            status,
            email,
            name: Some(name.as_str()),
            sent_at: (group_index < 2).then_some(fixed),
            delivered_at: (group_index < 2).then_some(fixed),
            failed_at: None,
            error_message: error,
            response: (group_index < 2).then(|| json!({ "experiment_group": group_key })),
            opened_at: (is_open && group_index < 2).then_some(fixed),
            clicked_at: (is_click && group_index < 2).then_some(fixed),
        };
        let (recipient_id, affected) = seed_recipient(conn, context.branch, &seed)?;
        counts.recipients += affected;
        if group_index < 2 {
            counts.email_tracking += seed_tracking(
                conn, context.branch, &format!("ab:{position}"), recipient_id,
                campaign_id, is_open, is_click,
            )?;
            if is_open {
                counts.email_opens += seed_open(
                    conn, context.branch, &format!("ab:{position}"), campaign_id, email,
                )?;
            }
        } else {
            counts.campaign_events += seed_event(
                conn,
                context.branch,
                &event(
                    &format!("ab:holdout:{position}"), campaign_id, "experiment",
                    "skip", email, "holdout",
                ),
            )?;
        }
    }
    counts.recipients += seed_recipient(
        conn,
        context.branch,
        &RecipientSeed {
            key: "ab:suppressed",
            campaign_id,
            contact_id: suppressed.0,
            channel: "email",
            list_id: context.list_id,
            status: "suppressed",
            email: &suppressed.1,
            name: Some(suppressed.2.as_str()),
            sent_at: None,
            delivered_at: None,
            failed_at: None,
            error_message: Some("unsubscribed"),
            response: None,
            opened_at: None,
            clicked_at: None,
        },
    )?.1;
    let extra = json!({
        "audience": { "eligible": 12, "excluded": 1 },
        "approval": approval(),
        "replied": 1,
        "opened": opened[0] + opened[1],
        "clicked": clicked[0] + clicked[1],
        "experiment": {
            "enabled": true,
            "version": version,
            "reviewed_version": version,
            "roster_hash": roster_hash,
            "weights": { "a": 45, "b": 45, "holdout": 10 },
            "variant_b": { "subject": subject_b, "body": body_b },
            "metric": { "event": "external-conversion", "window_hours": 72 },
            "allocation": {
                "eligible": eligible_ids.len(),
                "excluded": 1,
                "counts": { "a": allocation.a, "b": allocation.b, "holdout": allocation.holdout },
                "remainder_rule": "largest-remainder"
            },
            "outcomes": {
                "observed_hours": 96,
                "groups": {
                    "a": { "sent": allocation.a, "conversions": 2, "opens": opened[0] },
                    "b": { "sent": allocation.b, "conversions": 2, "opens": opened[1] },
                    "holdout": { "sent": 0, "conversions": 0 }
                }
            }
        }
    });
    counts.campaigns += seed_campaign(
        conn,
        context.org_id,
        context.bot_id,
        context.branch,
        &CampaignSeed {
            key: "campaign:ab-holdout",
            name: "Sample A/B holdout experiment (sent)",
            channel: "email",
            status: "completed",
            list_id: context.list_id,
            template_id: Some(context.template_email_id),
            subject: subject_a,
            body: body_a,
            budget: "300.00",
            sent: true,
            extra_metrics: extra,
        },
    )?;
    Ok(())
}
