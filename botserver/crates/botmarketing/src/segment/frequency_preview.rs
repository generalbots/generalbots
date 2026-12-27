//! #4099 — database-backed delivery ledger for the rolling frequency preview.
//!
//! Kept separate from `store.rs` so the preview and materialization paths stay
//! within the file-size limit. Read-only: no reservation or membership row is
//! written here.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use diesel::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

use crate::schema::marketing_recipients;

use super::evaluate::{candidate_matches, is_suppressed};
use super::frequency::{evaluate_frequency, DeliveryEvent, FrequencyPolicy, MatchedContact};
use super::model::Segment;
use super::store::{load_candidates, SegmentPreview, SegmentPreviewMatch, SegmentStoreError};
use super::validate::parse_segment;

/// Body of `POST /api/xrm/lists/:id/preview` (#4099). The segment stays
/// optional so the stored list can be previewed, and the frequency policy is
/// optional so every existing caller keeps its current response shape.
#[derive(Debug, Deserialize)]
pub struct PreviewListRequest {
    pub segment: Option<Value>,
    pub frequency: Option<FrequencyPolicy>,
    pub scheduled_at: Option<DateTime<Utc>>,
}

/// #4099 — same side-effect-free preview, additionally classifying the
/// non-suppressed matches against a rolling delivery limit. The ledger is a
/// read of `marketing_recipients`; nothing is reserved or written.
pub fn preview_segment_with_frequency(
    conn: &mut PgConnection,
    branch_id: Uuid,
    segment: &Segment,
    frequency: Option<&FrequencyPolicy>,
    scheduled_at: Option<DateTime<Utc>>,
) -> Result<SegmentPreview, SegmentStoreError> {
    let validated = parse_segment(segment)?;
    let candidates = load_candidates(conn, branch_id)?;
    let at = scheduled_at.unwrap_or_else(Utc::now);
    let mut matched_count = 0i64;
    let mut suppressed_count = 0i64;
    let mut first_matches: Vec<SegmentPreviewMatch> = Vec::new();
    let mut eligible_contacts: Vec<MatchedContact> = Vec::new();
    for candidate in &candidates {
        if !candidate_matches(candidate, &validated) {
            continue;
        }
        if is_suppressed(candidate) {
            suppressed_count += 1;
            continue;
        }
        matched_count += 1;
        if frequency.is_some() {
            eligible_contacts.push(MatchedContact {
                id: candidate.id,
                name: candidate.display_name(),
                email: candidate.email.clone(),
            });
        }
        if first_matches.len() < 10 {
            first_matches.push(SegmentPreviewMatch {
                id: candidate.id,
                name: candidate.display_name(),
                email: candidate.email.clone(),
                status: candidate.status.clone(),
            });
        }
    }

    let frequency = match frequency {
        Some(policy) => {
            policy.validate()?;
            let events = load_delivery_events(conn, branch_id, policy, at)?;
            let mut preview = evaluate_frequency(&eligible_contacts, &events, policy, at);
            // The recipient sample must not present a held contact as if it
            // were eligible; classify first, then keep the sample consistent.
            let held_ids: HashSet<Uuid> = preview.held.iter().map(|item| item.id).collect();
            first_matches.retain(|item| !held_ids.contains(&item.id));
            preview.held.truncate(10);
            preview.suppressed_count = suppressed_count;
            Some(preview)
        }
        None => None,
    };

    Ok(SegmentPreview {
        matched_count,
        suppressed_count,
        first_matches,
        frequency,
    })
}

/// Reads the simulated delivery ledger for the rolling window. Only statuses
/// that actually delivered and rows with a send timestamp are considered.
fn load_delivery_events(
    conn: &mut PgConnection,
    branch_id: Uuid,
    policy: &FrequencyPolicy,
    scheduled_at: DateTime<Utc>,
) -> Result<Vec<DeliveryEvent>, SegmentStoreError> {
    let start = policy.window_start(scheduled_at);
    type LedgerRow = (
        Uuid,
        Option<Uuid>,
        Option<String>,
        Option<String>,
        Option<DateTime<Utc>>,
    );
    let rows: Vec<LedgerRow> = marketing_recipients::table
        .filter(marketing_recipients::branch_id.eq(branch_id))
        .filter(marketing_recipients::sent_at.is_not_null())
        .select((
            marketing_recipients::id,
            marketing_recipients::contact_id,
            marketing_recipients::channel,
            marketing_recipients::status,
            marketing_recipients::sent_at,
        ))
        .load(conn)?;
    let events = rows
        .into_iter()
        .filter_map(|(delivery_id, contact_id, channel, status, sent_at)| {
            let contact_id = contact_id?;
            let delivered_at = sent_at?;
            // Rolling window: open on the left, closed on the right.
            if delivered_at <= start || delivered_at > scheduled_at {
                return None;
            }
            Some(DeliveryEvent {
                delivery_id,
                contact_id,
                channel: channel.unwrap_or_else(|| "email".to_string()),
                delivery_type: status.unwrap_or_else(|| "sent".to_string()),
                delivered_at,
            })
        })
        .collect();
    Ok(events)
}
