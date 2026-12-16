//! Server-rendered Sent-activity views (#3468/#3469).
//!
//! The Tracking sidebar and the Sent summary show an estimate, never a receipt:
//! eligible loads are labelled "possible", machine and unknown loads are shown
//! as unknown, and zero loads never mean "unread". The token is opaque; the
//! detail view exposes revoke and delete.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
};
use std::sync::Arc;
use uuid::Uuid;

use crate::handlers::tracking::{get_tracking_record, list_tracking_records};
use crate::models::{extract_user_from_session, AppState};
use crate::types::{ListTrackingQuery, TrackingStatusResponse};

pub struct TrackingViewError(pub StatusCode, pub &'static str);

impl IntoResponse for TrackingViewError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

fn escape(value: &str) -> String {
    botsecurity_core::validation::sanitize_html(value)
}

fn when(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "—".to_string())
}

/// One row per sent message with its estimate.
pub fn list_html(records: &[TrackingStatusResponse]) -> String {
    if records.is_empty() {
        return r#"<div class="mail-tracking-empty" role="status"><h3 data-i18n="mail-tracking-empty-title">No tracked messages</h3><p data-i18n="mail-tracking-empty-desc">Read tracking is optional and off by default. Turn it on for one message in the composer when you want an estimate.</p></div>"#.to_string();
    }
    let mut html = String::from(
        r#"<div class="mail-tracking-list" role="list"><div class="mail-tracking-note" data-i18n="mail-tracking-disclaimer">An image load does not prove a person read the message. These numbers are estimates.</div>"#,
    );
    for record in records {
        let (label_key, label) = match record.estimated_opens {
            None if record.read_count == 0 => ("mail-tracking-none", "No activity".to_string()),
            Some(1) => ("mail-tracking-one", "Possible open".to_string()),
            Some(count) => (
                "mail-tracking-many",
                format!("{count} possible opens"),
            ),
            None => ("mail-tracking-unknown", "Activity — unknown".to_string()),
        };
        let params = format!(
            r#" data-i18n-params='{{"count":{}}}'"#,
            record.estimated_opens.unwrap_or(0)
        );
        let confidence = if record.uncertain {
            r#"<span class="mail-tracking-chip mail-tracking-uncertain" data-i18n="mail-tracking-uncertain">uncertain</span>"#
        } else {
            r#"<span class="mail-tracking-chip" data-i18n="mail-tracking-estimated">estimated</span>"#
        };
        let revoked = if record.revoked_at.is_some() {
            r#"<span class="mail-tracking-chip mail-tracking-revoked" data-i18n="mail-tracking-revoked">revoked</span>"#
        } else {
            ""
        };
        let subject = escape(&record.subject);
        if let Err(error) = std::fmt::Write::write_fmt(
            &mut html,
            format_args!(
                r##"<button type="button" class="mail-tracking-row" role="listitem" data-token="{token}" hx-get="/api/ui/email/tracking/{token}" hx-target="#mail-content" hx-swap="innerHTML"><span class="mail-tracking-subject">{subject}</span><span class="mail-tracking-estimate" data-i18n="{label_key}"{params}>{label}</span>{confidence}{revoked}<span class="mail-tracking-last" data-i18n="mail-tracking-last" data-i18n-params='{{"date":"{last}"}}'>Last activity: {last}</span></button>"##,
                token = escape(&record.tracking_id),
                subject = subject,
                label_key = label_key,
                params = params,
                label = label,
                confidence = confidence,
                revoked = revoked,
                last = when(&record.last_activity_at),
            )
        ) {
            log::warn!("Failed to render a tracking row: {error}");
        }
    }
    html.push_str("</div>");
    html.push_str(
        r##"<details class="mail-tracking-prefs"><summary data-i18n="mail-tracking-prefs">Notification settings</summary><label class="mail-tracking-pref"><input type="checkbox" id="mail-tracking-mute" /> <span data-i18n="mail-tracking-mute">Mute possible-open notifications for 24 hours</span></label><div class="mail-tracking-quiet"><span data-i18n="mail-tracking-quiet">Quiet hours</span><label><span data-i18n="mail-tracking-quiet-from">from</span> <input type="number" id="mail-tracking-quiet-start" min="0" max="23" /></label><label><span data-i18n="mail-tracking-quiet-to">to</span> <input type="number" id="mail-tracking-quiet-end" min="0" max="23" /></label></div><button type="button" class="btn-secondary" data-tracking-prefs data-i18n="mail-tracking-prefs-save">Save notification settings</button><p class="mail-tracking-prefs-status" id="mail-tracking-prefs-status" role="status" aria-live="polite"></p></details>"##,
    );
    html
}

/// Detail for one tracked message. The recipient address shown is one the
/// sender wrote themselves; Bcc is never included.
pub fn detail_html(record: &TrackingStatusResponse) -> String {
    let estimate = match record.estimated_opens {
        Some(count) => format!(
            r#"<strong class="mail-tracking-number">{count}</strong><span data-i18n="mail-tracking-estimated-opens">possible opens (estimate)</span>"#
        ),
        None => r#"<strong class="mail-tracking-number" data-i18n="mail-tracking-unknown-short">Unknown</strong><span data-i18n="mail-tracking-no-eligible">No request could be attributed to a person.</span>"#.to_string(),
    };
    let revoke = if record.revoked_at.is_none() {
        format!(
            r#"<button type="button" class="btn-secondary" data-tracking-revoke="{}" data-i18n="mail-tracking-revoke">Revoke tracking</button>"#,
            escape(&record.tracking_id)
        )
    } else {
        r#"<p class="mail-tracking-revoked-note" data-i18n="mail-tracking-revoked-note">Tracking was revoked. Later requests are ignored.</p>"#.to_string()
    };
    format!(
        r##"<div class="thread-view mail-tracking-detail" data-token="{token}"><div class="thread-header"><div class="thread-heading"><h2>{subject}</h2><p class="thread-meta" data-i18n="mail-tracking-detail-meta">Sent activity for this message</p></div></div><dl class="mail-tracking-meta"><dt data-i18n="mail-tracking-sent">Sent</dt><dd>{sent}</dd><dt data-i18n="mail-tracking-to">To</dt><dd>{to}</dd><dt data-i18n="mail-tracking-last">Last activity</dt><dd>{last}</dd><dt data-i18n="mail-tracking-expires">Token expires</dt><dd>{expires}</dd></dl><div class="mail-tracking-summary">{estimate}</div><p class="mail-tracking-breakdown" data-i18n-params='{{"raw":{raw},"unknown":{unknown}}}' data-i18n="mail-tracking-breakdown">Raw image loads: {raw} · not attributed: {unknown}</p><p class="mail-tracking-disclaimer" data-i18n="mail-tracking-disclaimer">An image load does not prove a person read the message. These numbers are estimates.</p><div class="mail-tracking-actions">{revoke}<button type="button" class="btn-danger" data-tracking-delete="{token}" data-i18n="mail-tracking-delete">Delete tracking data</button><a class="btn-secondary" href="/mail?folder=sent" data-i18n="mail-tracking-back">Back to Sent</a></div></div>"##,
        token = escape(&record.tracking_id),
        subject = escape(&record.subject),
        sent = escape(&record.sent_at),
        to = escape(&record.to_email),
        last = when(&record.last_activity_at),
        expires = when(&record.expires_at),
        estimate = estimate,
        raw = record.read_count,
        unknown = record.unknown_loads,
        revoke = revoke,
    )
}

/// A short strip above the Sent list, so the sender sees the estimate without
/// opening the separate Tracking view.
pub fn sent_summary_html(records: &[TrackingStatusResponse]) -> String {
    if records.is_empty() {
        return String::new();
    }
    let possible: i64 = records.iter().filter_map(|row| row.estimated_opens).sum();
    let unknown = records
        .iter()
        .filter(|row| row.estimated_opens.is_none() && row.read_count > 0)
        .count();
    format!(
        r##"<div class="mail-sent-summary" role="status"><span data-i18n-params='{{"count":{possible}}}' data-i18n="mail-sent-summary-possible">{possible} possible opens (estimate)</span><span data-i18n-params='{{"count":{unknown}}}' data-i18n="mail-sent-summary-unknown">{unknown} with activity that could not be attributed</span><a href="/mail" hx-get="/api/ui/email/tracking" hx-target="#mail-list" hx-swap="innerHTML" data-i18n="mail-sent-summary-details">See Sent activity</a></div>"##
    )
}

pub async fn tracking_list_view(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Html<String>, TrackingViewError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| TrackingViewError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let pool = state.pool.clone();
    let records = tokio::task::spawn_blocking(move || {
        list_tracking_records(
            pool,
            user_id,
            ListTrackingQuery {
                account_id: None,
                limit: Some(100),
                offset: Some(0),
                filter: None,
            },
        )
    })
    .await
    .map_err(|error| {
        log::warn!("Tracking view task failed: {error}");
        TrackingViewError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking unavailable")
    })?
    .map_err(|error| {
        log::warn!("Tracking view query failed: {error}");
        TrackingViewError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking unavailable")
    })?;
    Ok(Html(list_html(&records)))
}

pub async fn tracking_detail_view(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(tracking_id): Path<String>,
) -> Result<Html<String>, TrackingViewError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| TrackingViewError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let token = Uuid::parse_str(&tracking_id)
        .map_err(|_| TrackingViewError(StatusCode::NOT_FOUND, "Tracking record not found"))?;
    let pool = state.pool.clone();
    let record = tokio::task::spawn_blocking(move || get_tracking_record(pool, user_id, token))
        .await
        .map_err(|error| {
            log::warn!("Tracking detail task failed: {error}");
            TrackingViewError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking unavailable")
        })?
        .map_err(|error| {
            log::warn!("Tracking detail query failed: {error}");
            TrackingViewError(StatusCode::NOT_FOUND, "Tracking record not found")
        })?;
    Ok(Html(detail_html(&record)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(opens: Option<i64>, raw: i32) -> TrackingStatusResponse {
        TrackingStatusResponse {
            tracking_id: "3f2504e0-4f89-11d3-9a0c-0305e82c3301".to_string(),
            account_id: "9c8f2a64-2f43-4f5f-9a4a-2b8f0e1d7c31".to_string(),
            to_email: "ana@example.com".to_string(),
            subject: "Budget".to_string(),
            sent_at: "2026-12-01T10:00:00+00:00".to_string(),
            is_read: opens.is_some(),
            read_at: None,
            read_count: raw,
            eligible_read_count: opens.unwrap_or(0) as i32,
            estimated_opens: opens,
            unknown_loads: (i64::from(raw) - opens.unwrap_or(0)).max(0),
            confidence: "low".to_string(),
            uncertain: true,
            last_activity_at: None,
            expires_at: Some("2027-05-30T10:00:00+00:00".to_string()),
            revoked_at: None,
        }
    }

    #[test]
    fn zero_loads_are_never_labelled_unread() {
        let html = list_html(&[record(None, 0)]);
        assert!(html.contains("mail-tracking-none"), "{html}");
        assert!(!html.contains("unread"), "{html}");
    }

    #[test]
    fn an_unattributed_load_is_shown_as_unknown() {
        let html = list_html(&[record(None, 4)]);
        assert!(html.contains("mail-tracking-unknown"), "{html}");
        assert!(html.contains("mail-tracking-uncertain"), "{html}");
    }

    #[test]
    fn the_detail_offers_revoke_and_delete() {
        let html = detail_html(&record(Some(2), 5));
        assert!(html.contains("data-tracking-revoke"), "{html}");
        assert!(html.contains("data-tracking-delete"), "{html}");
        assert!(html.contains("not attributed: 3"), "{html}");
    }

    #[test]
    fn the_sent_summary_separates_estimates_from_unknown_activity() {
        let html = sent_summary_html(&[record(Some(2), 5), record(None, 1)]);
        assert!(html.contains("mail-sent-summary-possible"), "{html}");
        assert!(html.contains("mail-sent-summary-unknown"), "{html}");
    }
}
