//! Opt-in "possible open" notifications (#3469).
//!
//! A notification is written only for an eligible, committed load, only for the
//! authenticated sender's account, at most once per sent message, and after the
//! sender's mute and quiet-hour preferences are applied. The title and body are
//! deliberately generic so a lock screen never shows a subject or a recipient.

use chrono::{DateTime, Duration, Timelike, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::DbPool;
use crate::tracking_guard::{token_state, TokenState};

pub const NOTIFICATION_KIND: &str = "mail_possible_open";
pub const RESOURCE_TYPE: &str = "email_message";
pub const PREFERENCE_KEY: &str = "mail_tracking";

/// Per-user preferences, stored as JSON in `user_preferences`. Everything is
/// off unless the sender enabled it per message or here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationPrefs {
    #[serde(default)]
    pub notify_default: bool,
    #[serde(default)]
    pub muted_until: Option<DateTime<Utc>>,
    #[serde(default)]
    pub quiet_start: Option<u32>,
    #[serde(default)]
    pub quiet_end: Option<u32>,
    /// Offset from UTC for the quiet window, in minutes (e.g. -180).
    #[serde(default)]
    pub quiet_offset_minutes: i32,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            notify_default: false,
            muted_until: None,
            quiet_start: None,
            quiet_end: None,
            quiet_offset_minutes: 0,
        }
    }
}

/// `true` when a notification may be delivered now. Quiet hours postpone (the
/// tracking row stays un-notified) instead of dropping the signal.
pub fn notification_allowed(prefs: &NotificationPrefs, now: DateTime<Utc>) -> bool {
    if let Some(until) = prefs.muted_until {
        if now < until {
            return false;
        }
    }
    let (Some(start), Some(end)) = (prefs.quiet_start, prefs.quiet_end) else {
        return true;
    };
    let start = start.min(23);
    let end = end.min(23);
    if start == end {
        return true;
    }
    let local = now + Duration::minutes(i64::from(prefs.quiet_offset_minutes));
    let hour = local.hour();
    let quiet = if start < end {
        hour >= start && hour < end
    } else {
        // The window wraps midnight (22 → 7).
        hour >= start || hour < end
    };
    !quiet
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifyOutcome {
    /// A notification row was created.
    Delivered,
    /// Another event already notified for this message.
    AlreadyNotified,
    /// The sender did not opt in for this message.
    NotRequested,
    /// Token revoked or expired before the event was committed.
    Inactive,
    /// Muted, inside quiet hours, or the account has no owner.
    Suppressed,
}

pub fn parse_prefs(raw: Option<&str>) -> NotificationPrefs {
    match raw {
        Some(value) => serde_json::from_str(value).unwrap_or_default(),
        None => NotificationPrefs::default(),
    }
}

pub fn load_prefs(conn: &mut PgConnection, user_id: Uuid) -> NotificationPrefs {
    #[derive(QueryableByName)]
    struct PrefRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        value: String,
    }
    let row = diesel::sql_query(
        "SELECT preference_value::text AS value FROM user_preferences \
         WHERE user_id = $1 AND preference_key = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(PREFERENCE_KEY)
    .get_result::<PrefRow>(conn)
    .optional();
    match row {
        Ok(Some(row)) => parse_prefs(Some(&row.value)),
        Ok(None) => NotificationPrefs::default(),
        Err(error) => {
            log::warn!("Mail notification preferences could not be read: {error}");
            NotificationPrefs::default()
        }
    }
}

pub fn save_prefs(
    conn: &mut PgConnection,
    user_id: Uuid,
    prefs: &NotificationPrefs,
) -> Result<(), diesel::result::Error> {
    let value = serde_json::to_string(prefs).unwrap_or_else(|_| "{}".to_string());
    diesel::sql_query(
        "INSERT INTO user_preferences (user_id, preference_key, preference_value) \
         VALUES ($1, $2, $3::jsonb) \
         ON CONFLICT (user_id, preference_key) \
         DO UPDATE SET preference_value = EXCLUDED.preference_value, updated_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(PREFERENCE_KEY)
    .bind::<diesel::sql_types::Text, _>(&value)
    .execute(conn)?;
    Ok(())
}

struct OwnerRow {
    user_id: Uuid,
    sent_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
    notify_opens: bool,
    notified_at: Option<DateTime<Utc>>,
}

fn owner(conn: &mut PgConnection, tracking_id: Uuid) -> Result<OwnerRow, String> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        user_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        sent_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        revoked_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        notify_opens: bool,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        notified_at: Option<DateTime<Utc>>,
    }
    let row: Row = diesel::sql_query(
        "SELECT a.user_id, t.sent_at, t.revoked_at, t.notify_opens, t.notified_at \
         FROM sent_email_tracking t \
         JOIN user_email_accounts a ON a.id = t.account_id AND a.is_active = true \
         WHERE t.tracking_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(tracking_id)
    .get_result(conn)
    .map_err(|error| format!("tracking owner lookup failed: {error}"))?;
    Ok(OwnerRow {
        user_id: row.user_id,
        sent_at: row.sent_at,
        revoked_at: row.revoked_at,
        notify_opens: row.notify_opens,
        notified_at: row.notified_at,
    })
}

/// Marks the message notified before inserting the feed row, so two pixel
/// requests that arrive together cannot create two notifications.
fn claim_notification(conn: &mut PgConnection, tracking_id: Uuid, now: DateTime<Utc>) -> Result<bool, String> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let updated: Vec<Row> = diesel::sql_query(
        "UPDATE sent_email_tracking SET notified_at = $2 \
         WHERE tracking_id = $1 AND notified_at IS NULL AND revoked_at IS NULL \
         RETURNING id",
    )
    .bind::<diesel::sql_types::Uuid, _>(tracking_id)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .load(conn)
    .map_err(|error| format!("notification claim failed: {error}"))?;
    Ok(!updated.is_empty())
}

fn insert_feed_row(
    conn: &mut PgConnection,
    user_id: Uuid,
    tracking_id: Uuid,
    now: DateTime<Utc>,
) -> Result<bool, String> {
    let title = botlib::i18n::translate(
        &botlib::i18n::locale_from_request(None, None),
        "mail-possible-open-title",
        &[],
    );
    let body = botlib::i18n::translate(
        &botlib::i18n::locale_from_request(None, None),
        "mail-possible-open-body",
        &[],
    );
    let params = serde_json::json!({ "folder": "sent" }).to_string();
    let inserted = diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, kind, resource_type, resource_id, title, body, deep_app, deep_params) \
         VALUES ($1, $2, $3, $4, $5, $6, 'mail', $7::jsonb) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(NOTIFICATION_KIND)
    .bind::<diesel::sql_types::Text, _>(RESOURCE_TYPE)
    .bind::<diesel::sql_types::Text, _>(tracking_id.to_string())
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Text, _>(&body)
    .bind::<diesel::sql_types::Text, _>(&params)
    .execute(conn)
    .map_err(|error| format!("notification insert failed: {error}"))?;
    Ok(inserted > 0)
}

/// Notifies the sender of one committed, eligible load. Best-effort: a failure
/// is logged and never fails the pixel response.
pub fn notify_possible_open(pool: &Arc<DbPool>, tracking_id: Uuid) -> NotifyOutcome {
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("Possible-open notification skipped: no database connection ({error})");
            return NotifyOutcome::Suppressed;
        }
    };
    let now = Utc::now();
    let owner = match owner(&mut conn, tracking_id) {
        Ok(row) => row,
        Err(error) => {
            log::warn!("Possible-open notification skipped: {error}");
            return NotifyOutcome::Suppressed;
        }
    };
    if matches!(
        token_state(owner.sent_at, owner.revoked_at, now),
        TokenState::Revoked | TokenState::Expired
    ) {
        return NotifyOutcome::Inactive;
    }
    if !owner.notify_opens {
        return NotifyOutcome::NotRequested;
    }
    if owner.notified_at.is_some() {
        return NotifyOutcome::AlreadyNotified;
    }
    let prefs = load_prefs(&mut conn, owner.user_id);
    if !notification_allowed(&prefs, now) {
        return NotifyOutcome::Suppressed;
    }
    match claim_notification(&mut conn, tracking_id, now) {
        Ok(true) => {}
        Ok(false) => return NotifyOutcome::AlreadyNotified,
        Err(error) => {
            log::warn!("Possible-open notification not claimed: {error}");
            return NotifyOutcome::Suppressed;
        }
    }
    match insert_feed_row(&mut conn, owner.user_id, tracking_id, now) {
        Ok(true) => NotifyOutcome::Delivered,
        Ok(false) => NotifyOutcome::AlreadyNotified,
        Err(error) => {
            log::warn!("Possible-open notification not stored: {error}");
            NotifyOutcome::Suppressed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: u32) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0)
            .map(|value| value + Duration::hours(i64::from(hour) - value.hour() as i64))
            .unwrap_or_else(Utc::now)
    }

    #[test]
    fn notifications_are_off_by_default() {
        assert!(!NotificationPrefs::default().notify_default);
        assert!(notification_allowed(&NotificationPrefs::default(), at(12)));
    }

    #[test]
    fn mute_and_quiet_hours_suppress_delivery() {
        let mut prefs = NotificationPrefs::default();
        prefs.muted_until = Some(at(12) + Duration::hours(2));
        assert!(!notification_allowed(&prefs, at(12)));

        let mut quiet = NotificationPrefs::default();
        quiet.quiet_start = Some(22);
        quiet.quiet_end = Some(7);
        assert!(!notification_allowed(&quiet, at(23)));
        assert!(!notification_allowed(&quiet, at(3)));
        assert!(notification_allowed(&quiet, at(12)));
    }

    #[test]
    fn preferences_round_trip_as_json() {
        let prefs = NotificationPrefs {
            notify_default: false,
            muted_until: None,
            quiet_start: Some(21),
            quiet_end: Some(8),
            quiet_offset_minutes: -180,
        };
        let json = serde_json::to_string(&prefs).unwrap_or_default();
        assert_eq!(parse_prefs(Some(&json)), prefs);
        assert_eq!(parse_prefs(Some("not json")), NotificationPrefs::default());
        assert_eq!(parse_prefs(None), NotificationPrefs::default());
    }
}
