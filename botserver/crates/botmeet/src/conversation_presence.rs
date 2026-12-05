//! Presence for meet rooms (#3150).
//!
//! Presence is never inferred: a member is `online`, `away` or `busy` only
//! after an explicit heartbeat, and the row is written with the moment that
//! heartbeat arrived. A row older than [`PRESENCE_TTL_SECONDS`] reads as
//! `offline`, so a browser that vanishes without saying goodbye stops showing
//! as present without anyone having to clean it up. `visible = FALSE` is the
//! privacy switch: other members see the person as offline and never receive
//! the last-seen timestamp.

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde::Serialize;
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

/// A heartbeat older than this reads as `offline`.
pub const PRESENCE_TTL_SECONDS: i64 = 60;
/// How long an expired last-seen timestamp is still reported.
pub const LAST_SEEN_RETENTION_SECONDS: i64 = 86_400;

/// Machine states. `in-call` is reserved for the call surface; the heartbeat
/// endpoint accepts only `online`, `away` and `busy` because those are the
/// states a client can honestly assert about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PresenceState {
    Online,
    Away,
    Busy,
    InCall,
    Offline,
}

impl PresenceState {
    /// Stable machine code; the UI switches on this, never on a translated
    /// label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Away => "away",
            Self::Busy => "busy",
            Self::InCall => "in-call",
            Self::Offline => "offline",
        }
    }

    /// Parses the state a heartbeat may assert. Anything else is refused with
    /// its own machine code instead of silently becoming `online`.
    pub fn from_heartbeat(raw: &str) -> Result<Self, ConversationError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "online" => Ok(Self::Online),
            "away" => Ok(Self::Away),
            "busy" => Ok(Self::Busy),
            _ => Err(ConversationError::InvalidPresenceState),
        }
    }

    /// Stored states only; `in-call` is derived and `offline` is written by an
    /// explicit goodbye, never by a heartbeat.
    fn from_stored(raw: &str) -> Self {
        match raw {
            "online" => Self::Online,
            "away" => Self::Away,
            "busy" => Self::Busy,
            "in-call" => Self::InCall,
            _ => Self::Offline,
        }
    }
}

impl std::fmt::Display for PresenceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a room member sees about one participant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PresenceView {
    pub state: PresenceState,
    /// `None` when the member hid presence or never sent a heartbeat.
    pub last_seen_at: Option<DateTime<Utc>>,
    /// The subject's own privacy choice, reported only to the subject.
    pub visible: bool,
}

impl PresenceView {
    pub fn offline() -> Self {
        Self {
            state: PresenceState::Offline,
            last_seen_at: None,
            visible: false,
        }
    }
}

/// One presence row as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceRecord {
    pub state: PresenceState,
    pub visible: bool,
    pub last_seen_at: DateTime<Utc>,
}

/// Whether a heartbeat is stale enough to mean "gone".
pub fn is_expired(last_seen_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    now.signed_duration_since(last_seen_at) > Duration::seconds(PRESENCE_TTL_SECONDS)
}

/// A heartbeat never moves `last_seen_at` backwards: a delayed request from a
/// second tab cannot make someone look less recently seen than they are.
pub fn advance_last_seen(
    previous: Option<DateTime<Utc>>,
    heartbeat_at: DateTime<Utc>,
) -> DateTime<Utc> {
    match previous {
        Some(previous) if previous > heartbeat_at => previous,
        _ => heartbeat_at,
    }
}

/// The state a viewer is allowed to see for a member.
///
/// * no row → offline, no timestamp;
/// * hidden and the viewer is someone else → offline, no timestamp;
/// * stale row → offline, with the last-seen timestamp when visible;
/// * fresh row → the stored state.
pub fn resolve_presence(
    record: Option<PresenceRecord>,
    now: DateTime<Utc>,
    viewer_is_subject: bool,
) -> PresenceView {
    let Some(record) = record else {
        return PresenceView::offline();
    };
    let visible_to_viewer = record.visible || viewer_is_subject;
    if !visible_to_viewer {
        return PresenceView::offline();
    }
    if is_expired(record.last_seen_at, now) {
        let retained = now.signed_duration_since(record.last_seen_at)
            <= Duration::seconds(LAST_SEEN_RETENTION_SECONDS);
        return PresenceView {
            state: PresenceState::Offline,
            last_seen_at: retained.then_some(record.last_seen_at),
            visible: record.visible,
        };
    }
    PresenceView {
        state: record.state,
        last_seen_at: Some(record.last_seen_at),
        visible: record.visible,
    }
}

fn internal(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet presence: storage failure: {error}");
    ConversationError::Internal
}

#[derive(diesel::QueryableByName)]
struct PresenceRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    state: Option<String>,
    #[diesel(sql_type = Nullable<Bool>)]
    visible: Option<bool>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_seen_at: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
struct SelfRow {
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Bool)]
    visible: bool,
    #[diesel(sql_type = Timestamptz)]
    last_seen_at: DateTime<Utc>,
}

/// Records one heartbeat and answers with the caller's own resolved presence.
pub async fn heartbeat(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
    state: PresenceState,
    visible: bool,
    at: DateTime<Utc>,
) -> Result<PresenceView, ConversationError> {
    if user_id.is_nil() {
        return Err(ConversationError::NotMember);
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let row = sql_query(
        "INSERT INTO meet_presence (conversation_id, user_id, state, visible, last_seen_at)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (conversation_id, user_id) DO UPDATE
         SET state = EXCLUDED.state,
             visible = EXCLUDED.visible,
             last_seen_at = GREATEST(meet_presence.last_seen_at, EXCLUDED.last_seen_at)
         RETURNING state, visible, last_seen_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(state.as_str())
    .bind::<Bool, _>(visible)
    .bind::<Timestamptz, _>(at)
    .get_result::<SelfRow>(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(resolve_presence(
        Some(PresenceRecord {
            state: PresenceState::from_stored(&row.state),
            visible: row.visible,
            last_seen_at: row.last_seen_at,
        }),
        at,
        true,
    ))
}

/// Records an explicit goodbye. The row survives so the last-seen timestamp of
/// the person is still readable; the stored state becomes `offline` at once,
/// without waiting for the TTL.
pub async fn go_offline(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    sql_query(
        "UPDATE meet_presence
         SET state = 'offline', last_seen_at = GREATEST(last_seen_at, NOW())
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(())
}

/// Presence of every active member of the room, as the viewer may see it.
pub async fn list_presence(
    pool: &DbPool,
    conversation_id: Uuid,
    viewer_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Vec<(Uuid, PresenceView)>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<PresenceRow> = sql_query(
        "SELECT m.user_id, p.state, p.visible, p.last_seen_at
         FROM meet_conversation_members m
         LEFT JOIN meet_presence p
           ON p.conversation_id = m.conversation_id AND p.user_id = m.user_id
         WHERE m.conversation_id = $1 AND m.status = 'active'
         ORDER BY m.joined_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let record = match (row.state, row.visible, row.last_seen_at) {
                (Some(state), Some(visible), Some(last_seen_at)) => Some(PresenceRecord {
                    state: PresenceState::from_stored(&state),
                    visible,
                    last_seen_at,
                }),
                _ => None,
            };
            (
                row.user_id,
                resolve_presence(record, now, row.user_id == viewer_id),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{
        advance_last_seen, is_expired, resolve_presence, PresenceRecord, PresenceState,
        PRESENCE_TTL_SECONDS,
    };
    use chrono::{Duration, Utc};

    fn record(state: PresenceState, visible: bool, seconds_ago: i64) -> PresenceRecord {
        PresenceRecord {
            state,
            visible,
            last_seen_at: Utc::now() - Duration::seconds(seconds_ago),
        }
    }

    #[test]
    fn a_stale_heartbeat_reads_as_offline_with_the_last_seen_time() {
        let now = Utc::now();
        let stale = record(PresenceState::Online, true, PRESENCE_TTL_SECONDS + 5);
        let view = resolve_presence(Some(stale), now, false);
        assert_eq!(view.state, PresenceState::Offline);
        assert_eq!(view.last_seen_at, Some(stale.last_seen_at));
    }

    #[test]
    fn a_fresh_heartbeat_reads_as_online() {
        let now = Utc::now();
        let fresh = record(PresenceState::Online, true, 10);
        let view = resolve_presence(Some(fresh), now, false);
        assert_eq!(view.state, PresenceState::Online);
        assert_eq!(view.last_seen_at, Some(fresh.last_seen_at));
        assert!(!is_expired(fresh.last_seen_at, now));
    }

    #[test]
    fn hidden_presence_is_offline_and_hides_the_timestamp() {
        let now = Utc::now();
        let hidden = record(PresenceState::Online, false, 5);
        let seen = resolve_presence(Some(hidden), now, false);
        assert_eq!(seen, super::PresenceView::offline());
        let own = resolve_presence(Some(hidden), now, true);
        assert_eq!(own.state, PresenceState::Online);
        assert!(own.last_seen_at.is_some());
    }

    #[test]
    fn a_late_heartbeat_never_moves_last_seen_backwards() {
        let now = Utc::now();
        let earlier = now - Duration::seconds(30);
        assert_eq!(advance_last_seen(Some(now), earlier), now);
        assert_eq!(advance_last_seen(Some(earlier), now), now);
        assert_eq!(advance_last_seen(None, now), now);
    }

    #[test]
    fn a_heartbeat_refreshes_last_seen_and_keeps_the_member_online() {
        let now = Utc::now();
        let expired = PresenceRecord {
            state: PresenceState::Online,
            visible: true,
            last_seen_at: now - Duration::seconds(PRESENCE_TTL_SECONDS + 30),
        };
        assert_eq!(
            resolve_presence(Some(expired), now, false).state,
            PresenceState::Offline
        );
        let refreshed = PresenceRecord {
            last_seen_at: advance_last_seen(Some(expired.last_seen_at), now),
            ..expired
        };
        let view = resolve_presence(Some(refreshed), now, false);
        assert_eq!(view.state, PresenceState::Online);
        assert_eq!(view.last_seen_at, Some(now));
    }

    #[test]
    fn only_real_states_are_accepted_from_a_heartbeat() {
        assert_eq!(
            PresenceState::from_heartbeat(" Away "),
            Ok(PresenceState::Away)
        );
        assert!(PresenceState::from_heartbeat("in-call").is_err());
        assert!(PresenceState::from_heartbeat("").is_err());
    }
}
