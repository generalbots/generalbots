//! Per-recipient publish state helpers (#4416).
//!
//! Kept separate from `publish.rs` and `publish_support.rs` so both stay
//! within the file-size limit while the recipient-state rules live in one
//! place.

use diesel::prelude::*;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::compliance::ChannelError;
use crate::publish_support::{log_state_result, record_skip_event, set_recipient_state};

/// Records a channel whose configured transport was unavailable for every
/// attempted recipient, so the publish response reports an actionable
/// configuration state instead of a silent zero-send success.
pub(crate) fn record_transport_unavailable(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    campaign_id: Uuid,
    channel: &str,
    channel_errors: &mut Map<String, Value>,
) {
    let error = ChannelError::TransportUnavailable {
        channel: channel.to_string(),
    };
    channel_errors.insert(channel.to_string(), error.to_value());
    record_skip_event(conn, branch_id, campaign_id, channel, None, error.code());
}

/// Records a compliance skip event and recipient state together.
pub(crate) fn skip_recipient(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    campaign_id: Uuid,
    channel: &str,
    address: Option<&str>,
    contact_id: Uuid,
    status: &str,
) {
    record_skip_event(conn, branch_id, campaign_id, channel, address, status);
    if let Err(error) = set_recipient_state(conn, campaign_id, contact_id, status, None) {
        log::error!("{channel} skip state not persisted: {error}");
    }
}

/// Persists an accepted recipient state and logs any write failure.
pub(crate) fn mark_recipient_sent(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    contact_id: Uuid,
    channel: &str,
) {
    log_state_result(
        set_recipient_state(conn, campaign_id, contact_id, "sent", None),
        channel,
    );
}

/// Persists a refused recipient state and logs any write failure.
pub(crate) fn fail_recipient(
    conn: &mut diesel::PgConnection,
    campaign_id: Uuid,
    contact_id: Uuid,
    channel: &str,
    error: Option<&str>,
) {
    log_state_result(
        set_recipient_state(conn, campaign_id, contact_id, "failed", error),
        channel,
    );
}
