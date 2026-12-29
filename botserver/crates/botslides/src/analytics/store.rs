//! #4853 — deduped aggregate events and cleanup for Slides share-link views.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};

use super::config::{
    generate_event_id, measurement_config, valid_opaque_id, ANONYMOUS_ACTOR_ID,
    ANONYMOUS_ACTOR_NAME, RATE_LIMIT_DECK_PER_MINUTE, RATE_LIMIT_SESSION_PER_MINUTE,
    SLIDE_ENTER_ACTION, VIEW_ACTION, VIA_SHARED_LINK,
};
use crate::storage::DriveOps;
use crate::SlidesState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedEventKind {
    Open,
    SlideEnter,
}

impl SharedEventKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" | "view" => Some(Self::Open),
            "slide-enter" | "slide_enter" | "enter" | "slide" => Some(Self::SlideEnter),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::SlideEnter => "slide-enter",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordOutcome {
    Recorded,
    Duplicate,
    MeasurementDisabled,
    Invalid(&'static str),
    SlideNotFound,
    RateLimited,
}

pub struct EventRecord<'a> {
    pub kind: SharedEventKind,
    pub session_id: &'a str,
    pub event_id: &'a str,
    pub slide_id: Option<&'a str>,
    pub slide_index: Option<usize>,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

fn prune_expired(conn: &mut PgConnection, deck_id: &str, retention_days: i64) {
    if let Err(error) = diesel::sql_query(
        "DELETE FROM slides_analytics_events \
         WHERE resource_id = $1 AND created_at < NOW() - ($2::int * INTERVAL '1 day')",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Integer, _>(retention_days as i32)
    .execute(conn)
    {
        log::warn!("slides analytics event prune failed for {deck_id}: {error}");
    }
    if let Err(error) = diesel::sql_query(
        "DELETE FROM collab_activity \
         WHERE resource_type = 'slides' AND resource_id = $1 \
           AND action IN ('view', 'slide-enter') \
           AND created_at < NOW() - ($2::int * INTERVAL '1 day')",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Integer, _>(retention_days as i32)
    .execute(conn)
    {
        log::warn!("slides analytics activity prune failed for {deck_id}: {error}");
    }
}

fn append_activity(
    conn: &mut PgConnection,
    deck_id: &str,
    record: &EventRecord<'_>,
    index: Option<usize>,
) {
    let mut payload = serde_json::json!({
        "via": VIA_SHARED_LINK,
        "event_type": record.kind.as_str(),
    });
    if let Some(object) = payload.as_object_mut() {
        if let Some(slide) = record.slide_id {
            object.insert("slide_id".to_string(), serde_json::json!(slide));
        }
        if let Some(slide_index) = index {
            object.insert("slide_index".to_string(), serde_json::json!(slide_index));
        }
    }
    let payload_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    let action = match record.kind {
        SharedEventKind::Open => VIEW_ACTION,
        SharedEventKind::SlideEnter => SLIDE_ENTER_ACTION,
    };
    let result = diesel::sql_query(
        "INSERT INTO collab_activity \
         (resource_type, resource_id, actor_id, actor_name, action, payload) \
         VALUES ('slides', $1, $2, $3, $4, $5)",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Text, _>(ANONYMOUS_ACTOR_ID)
    .bind::<Text, _>(ANONYMOUS_ACTOR_NAME)
    .bind::<Text, _>(action)
    .bind::<Text, _>(&payload_json)
    .execute(conn);
    if let Err(error) = result {
        log::warn!("slides analytics activity insert failed: {error}");
    }
}

/// Record one accepted open or slide-enter event. Retries with the same event
/// ID (within deck + session) are deduplicated and never change totals.
pub fn record_event(
    conn: &mut PgConnection,
    deck_id: &str,
    owner_id: &str,
    slide_ids: &[String],
    record: &EventRecord<'_>,
) -> Result<RecordOutcome, String> {
    if !valid_opaque_id(record.session_id) || !valid_opaque_id(record.event_id) {
        return Ok(RecordOutcome::Invalid("invalid-opaque-id"));
    }
    let config = measurement_config(conn, deck_id, owner_id);
    if !config.enabled {
        return Ok(RecordOutcome::MeasurementDisabled);
    }
    let mut resolved_index = None;
    let mut resolved_slide_id: Option<String> = None;
    if record.kind == SharedEventKind::SlideEnter {
        if let Some(slide_id) = record.slide_id {
            let found = slide_ids.iter().position(|candidate| candidate == slide_id);
            let Some(found) = found else {
                return Ok(RecordOutcome::SlideNotFound);
            };
            resolved_index = Some(found);
            resolved_slide_id = Some(slide_ids[found].clone());
        }
        if let Some(index) = record.slide_index {
            let Some(slide_id) = slide_ids.get(index) else {
                return Ok(RecordOutcome::SlideNotFound);
            };
            if resolved_index.is_some_and(|existing| existing != index) {
                return Ok(RecordOutcome::Invalid("slide-mismatch"));
            }
            resolved_index = Some(index);
            resolved_slide_id = Some(slide_id.clone());
        }
        if resolved_index.is_none() {
            return Ok(RecordOutcome::Invalid("slide-required"));
        }
    }
    prune_expired(conn, deck_id, config.retention_days);
    let session_count = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM slides_analytics_events \
         WHERE resource_id = $1 AND session_id = $2 \
           AND created_at > NOW() - INTERVAL '1 minute'",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Text, _>(record.session_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .count;
    if session_count >= RATE_LIMIT_SESSION_PER_MINUTE {
        return Ok(RecordOutcome::RateLimited);
    }
    let deck_count = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM slides_analytics_events \
         WHERE resource_id = $1 AND created_at > NOW() - INTERVAL '1 minute'",
    )
    .bind::<Text, _>(deck_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .count;
    if deck_count >= RATE_LIMIT_DECK_PER_MINUTE {
        return Ok(RecordOutcome::RateLimited);
    }
    let index_i32 = resolved_index.map(|index| index as i32);
    let inserted = diesel::sql_query(
        "INSERT INTO slides_analytics_events \
         (resource_id, owner_id, session_id, event_id, event_type, slide_id, slide_index) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (resource_id, session_id, event_id) DO NOTHING",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Text, _>("")
    .bind::<Text, _>(record.session_id)
    .bind::<Text, _>(record.event_id)
    .bind::<Text, _>(record.kind.as_str())
    .bind::<Nullable<Text>, _>(resolved_slide_id.as_deref())
    .bind::<Nullable<Integer>, _>(index_i32)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    if inserted == 0 {
        return Ok(RecordOutcome::Duplicate);
    }
    let emitted = EventRecord {
        kind: record.kind,
        session_id: record.session_id,
        event_id: record.event_id,
        slide_id: resolved_slide_id.as_deref(),
        slide_index: resolved_index,
    };
    append_activity(conn, deck_id, &emitted, resolved_index);
    Ok(RecordOutcome::Recorded)
}

/// Deterministic fallback event ID so a retried open or slide-enter in the
/// same session cannot create a second row when the client omits an ID.
pub fn fallback_event_id(kind: SharedEventKind, session_id: &str, slide_index: Option<usize>) -> String {
    generate_event_id(kind.as_str(), session_id, slide_index)
}

pub fn delete_deck_analytics(conn: &mut PgConnection, deck_id: &str) {
    if let Err(error) = diesel::sql_query("DELETE FROM slides_analytics_events WHERE resource_id = $1")
        .bind::<Text, _>(deck_id)
        .execute(conn)
    {
        log::warn!("slides analytics delete failed for {deck_id}: {error}");
    }
    if let Err(error) = diesel::sql_query("DELETE FROM slides_measurement_settings WHERE resource_id = $1")
        .bind::<Text, _>(deck_id)
        .execute(conn)
    {
        log::warn!("slides measurement delete failed for {deck_id}: {error}");
    }
    if let Err(error) = diesel::sql_query(
        "DELETE FROM collab_activity WHERE resource_type = 'slides' AND resource_id = $1",
    )
    .bind::<Text, _>(deck_id)
    .execute(conn)
    {
        log::warn!("slides analytics activity delete failed for {deck_id}: {error}");
    }
}

pub fn delete_deck_analytics_for_state<D: DriveOps>(state: &SlidesState<D>, deck_id: &str) {
    if let Ok(mut conn) = state.conn.get() {
        delete_deck_analytics(&mut conn, deck_id);
    }
}

pub fn clear_deck_events(conn: &mut PgConnection, deck_id: &str) -> Result<usize, String> {
    let deleted = diesel::sql_query("DELETE FROM slides_analytics_events WHERE resource_id = $1")
        .bind::<Text, _>(deck_id)
        .execute(conn)
        .map_err(|error| error.to_string())?;
    if let Err(error) = diesel::sql_query(
        "DELETE FROM collab_activity \
         WHERE resource_type = 'slides' AND resource_id = $1 \
           AND action IN ('view', 'slide-enter')",
    )
    .bind::<Text, _>(deck_id)
    .execute(conn)
    {
        log::warn!("slides analytics activity clear failed for {deck_id}: {error}");
    }
    Ok(deleted)
}
