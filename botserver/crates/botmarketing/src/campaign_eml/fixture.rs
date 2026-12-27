//! Deterministic offline `.eml` snapshots for the Campaigns MVP fixture (#4659).

use chrono::{DateTime, Utc};
use std::collections::HashMap;
use uuid::Uuid;

use crate::campaign_eml::assets::{
    archive_html_with_results, ArchivePolicy, FetchedAsset,
};
use crate::campaign_eml::mime::base64_decode;
use crate::campaign_eml::snapshot::{
    build_snapshot, ArchiveRetention, CampaignEmailSnapshot, SnapshotInput,
};

const SAMPLE_PNG_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
pub const SAMPLE_FIXED_TS: &str = "2026-12-01T09:00:00Z";

fn sample_time() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(SAMPLE_FIXED_TS)
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|_| DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now))
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn sample_snapshot(
    campaign_id: Uuid,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    bot_id: Option<Uuid>,
    template_id: Option<Uuid>,
    recipient_id: Uuid,
    contact_id: Option<Uuid>,
    email: &str,
    name: &str,
    index: usize,
) -> CampaignEmailSnapshot {
    let timestamp = sample_time();
    let image_url = format!("https://assets.example.test/sample-{index}.png");
    let html = format!(
        "<p>Hello {}, here is your fictional weekly update.</p><p><img src=\"{}\" alt=\"Sample graphic\"></p>",
        escape_text(name),
        image_url
    );
    let pixel = base64_decode(SAMPLE_PNG_BASE64).unwrap_or_default();
    let mut results = HashMap::new();
    results.insert(
        image_url,
        Ok(FetchedAsset {
            bytes: pixel,
            content_type: "image/png".to_string(),
        }),
    );
    let archive = archive_html_with_results(&html, &ArchivePolicy::default(), &timestamp, &results);
    let input = SnapshotInput {
        org_id,
        branch_id,
        bot_id,
        campaign_id: Some(campaign_id),
        run_id: format!("sample-run-{index}"),
        recipient_id: Some(recipient_id),
        contact_id,
        recipient_email: email.to_string(),
        template_id,
        template_revision: Some(1),
        provider_message_id: Some(format!("sample-provider-message-{index}")),
        delivery_status: "sent".to_string(),
        timestamp,
        subject: "Your sample week".to_string(),
        body_html: html,
        body_text: None,
        custom_headers: String::new(),
        retention: ArchiveRetention::none(),
    };
    build_snapshot(&input, &archive)
}
