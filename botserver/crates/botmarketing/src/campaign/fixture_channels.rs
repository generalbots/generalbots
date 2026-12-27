//! Sent email and WhatsApp campaign fixtures for the Campaigns MVP seed (#4732).

use chrono::{DateTime, Utc};
use serde_json::json;

use super::fixture::{FixtureContact, FixtureCounts};
use super::fixture_campaigns::{approval, event, SeedContext, Suppressed};
use super::fixture_rows::{
    fixed_time, seed_campaign, seed_event, seed_open, seed_recipient, seed_tracking,
    CampaignSeed, RecipientSeed,
};

pub(super) fn seed_email_campaign(
    conn: &mut diesel::PgConnection,
    context: &SeedContext,
    contacts: &[FixtureContact],
    suppressed: &Suppressed,
    counts: &mut FixtureCounts,
) -> Result<(), diesel::result::Error> {
    let fixed: DateTime<Utc> = fixed_time();
    let campaign_id = super::fixture::fixture_id(context.branch, "campaign:email-sent");
    let extra = json!({
        "audience": { "eligible": 12, "excluded": 1 },
        "approval": approval(),
        "replied": 1,
        "opened": 5,
        "clicked": 3
    });
    counts.campaigns += seed_campaign(
        conn,
        context.org_id,
        context.bot_id,
        context.branch,
        &CampaignSeed {
            key: "campaign:email-sent",
            name: "Sample welcome series (sent)",
            channel: "email",
            status: "completed",
            list_id: context.list_id,
            template_id: Some(context.template_email_id),
            subject: "Your sample week, {{first_name}}",
            body: "<p>Hello {{first_name}}, here is your fictional weekly update.</p>",
            budget: "250.00",
            sent: true,
            extra_metrics: extra,
        },
    )?;
    for (index, (position, contact_id, email, name)) in contacts.iter().enumerate() {
        let (status, error) = if index < 8 {
            ("sent", None)
        } else if index == 8 {
            ("failed", Some("Sample delivery refused"))
        } else if index == 9 {
            ("suppressed", Some("unsubscribed"))
        } else {
            ("queued", None)
        };
        let opened = index < 5;
        let clicked = index < 3;
        let mut response = (index == 0).then(|| json!({ "type": "reply" }));
        if index < 8 {
            let fixture_recipient = super::fixture::fixture_id(
                context.branch,
                &format!("recipient:email:{position}"),
            );
            let snapshot = crate::campaign_eml::fixture::sample_snapshot(
                campaign_id,
                Some(context.org_id),
                Some(context.branch),
                Some(context.bot_id),
                Some(context.template_email_id),
                fixture_recipient,
                Some(*contact_id),
                email,
                name,
                index,
            );
            if let Ok(map) =
                crate::campaign_eml::store::response_with_snapshot(response.take(), &snapshot)
            {
                response = Some(serde_json::Value::Object(map));
            }
        }
        let seed = RecipientSeed {
            key: &format!("email:{position}"),
            campaign_id,
            contact_id: *contact_id,
            channel: "email",
            list_id: context.list_id,
            status,
            email,
            name: Some(name.as_str()),
            sent_at: (index < 8).then_some(fixed),
            delivered_at: (index < 8).then_some(fixed),
            failed_at: (status == "failed").then_some(fixed),
            error_message: error,
            response,
            opened_at: opened.then_some(fixed),
            clicked_at: clicked.then_some(fixed),
        };
        let (recipient_id, affected) = seed_recipient(conn, context.branch, &seed)?;
        counts.recipients += affected;
        if index < 8 {
            counts.email_tracking += seed_tracking(
                conn, context.branch, &format!("email:{position}"), recipient_id,
                campaign_id, opened, clicked,
            )?;
        }
        if opened {
            counts.email_opens += seed_open(
                conn, context.branch, &format!("email:{position}"), campaign_id, email,
            )?;
        }
    }
    counts.recipients += seed_recipient(
        conn,
        context.branch,
        &RecipientSeed {
            key: "email:suppressed",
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
    let events = [
        ("email:send:1", "send", contacts[0].2.as_str(), "sent"),
        ("email:deliver:1", "deliver", contacts[0].2.as_str(), "delivered"),
        ("email:open:1", "open", contacts[0].2.as_str(), "opened"),
        ("email:click:1", "click", contacts[0].2.as_str(), "clicked"),
        ("email:fail:1", "fail", contacts[8].2.as_str(), "failed"),
        ("email:skip:1", "skip", suppressed.1.as_str(), "suppressed"),
    ];
    for (key, kind, email, status) in events {
        counts.campaign_events += seed_event(
            conn,
            context.branch,
            &event(key, campaign_id, "email", kind, email, status),
        )?;
    }
    Ok(())
}

pub(super) fn seed_whatsapp_campaign(
    conn: &mut diesel::PgConnection,
    context: &SeedContext,
    contacts: &[FixtureContact],
    suppressed: &Suppressed,
    counts: &mut FixtureCounts,
) -> Result<(), diesel::result::Error> {
    let fixed = fixed_time();
    let campaign_id = super::fixture::fixture_id(context.branch, "campaign:whatsapp-sent");
    let extra = json!({
        "audience": { "eligible": 12, "excluded": 1 },
        "approval": approval(),
        "replied": 1
    });
    counts.campaigns += seed_campaign(
        conn,
        context.org_id,
        context.bot_id,
        context.branch,
        &CampaignSeed {
            key: "campaign:whatsapp-sent",
            name: "Sample WhatsApp reminder (sent)",
            channel: "whatsapp",
            status: "completed",
            list_id: context.list_id,
            template_id: Some(context.template_whatsapp_id),
            subject: "",
            body: "Hi {{first_name}}, this is a fictional appointment reminder.",
            budget: "80.00",
            sent: true,
            extra_metrics: extra,
        },
    )?;
    for (index, (position, contact_id, email, name)) in contacts.iter().enumerate() {
        let (status, error) = if index < 8 {
            ("sent", None)
        } else if index == 8 {
            ("failed", Some("Sample WhatsApp refusal"))
        } else if index == 9 {
            ("suppressed", Some("unsubscribed"))
        } else {
            ("queued", None)
        };
        counts.recipients += seed_recipient(
            conn,
            context.branch,
            &RecipientSeed {
                key: &format!("whatsapp:{position}"),
                campaign_id,
                contact_id: *contact_id,
                channel: "whatsapp",
                list_id: context.list_id,
                status,
                email,
                name: Some(name.as_str()),
                sent_at: (index < 8).then_some(fixed),
                delivered_at: (index < 8).then_some(fixed),
                failed_at: (status == "failed").then_some(fixed),
                error_message: error,
                response: None,
                opened_at: None,
                clicked_at: None,
            },
        )?.1;
    }
    counts.recipients += seed_recipient(
        conn,
        context.branch,
        &RecipientSeed {
            key: "whatsapp:suppressed",
            campaign_id,
            contact_id: suppressed.0,
            channel: "whatsapp",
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
    let events = [
        ("whatsapp:send:1", "send", contacts[0].2.as_str(), "sent"),
        ("whatsapp:fail:1", "fail", contacts[8].2.as_str(), "failed"),
        ("whatsapp:skip:1", "skip", suppressed.1.as_str(), "suppressed"),
    ];
    for (key, kind, email, status) in events {
        counts.campaign_events += seed_event(
            conn,
            context.branch,
            &event(key, campaign_id, "whatsapp", kind, email, status),
        )?;
    }
    Ok(())
}
