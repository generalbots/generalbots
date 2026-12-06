//! Postgres-backed roster frames (#3089), kept in the existing run log.
//!
//! No new table: a roster change is one `run_events` row on the person's own
//! thread, exactly like the chat run frames. Reads filter by thread **and**
//! owner, so a query can never return another person's roster even if a thread
//! id were guessed. Writes derive the event id from `(owner, seq)`, which makes
//! a retried append a duplicate the unique constraint drops.

use diesel::prelude::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use uuid::Uuid;

use botlib::db_pool::DbPool;
use botschema::run_events;

use super::error::RosterError;
use super::frames::{frame_id, thread_id, RosterFrame, RosterLog, ROSTER_FRAME};
use super::store::RosterRepo;

/// One stored frame: only the columns the fold needs.
#[derive(Debug, QueryableByName)]
struct StoredFrame {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    seq: i64,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    payload: serde_json::Value,
}

/// Roster frames in `run_events`.
pub struct PgRosterRepo {
    pool: DbPool,
}

impl PgRosterRepo {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

fn storage(detail: String) -> RosterError {
    tracing::error!("roster storage: {detail}");
    RosterError::Storage {
        detail: "roster storage unavailable".to_string(),
    }
}

impl RosterRepo for PgRosterRepo {
    fn load(&self, owner: Uuid) -> Result<RosterLog, RosterError> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| storage(format!("roster pool: {error}")))?;
        let rows: Vec<StoredFrame> = diesel::sql_query(
            "SELECT seq, payload FROM run_events \
             WHERE thread_id = $1 AND user_id = $2 AND event_type = $3 \
             ORDER BY seq ASC",
        )
        .bind::<Text, _>(thread_id(owner))
        .bind::<SqlUuid, _>(owner)
        .bind::<Text, _>(ROSTER_FRAME)
        .load(&mut conn)
        .map_err(|error| storage(format!("roster load: {error}")))?;
        let mut frames = Vec::with_capacity(rows.len());
        for row in rows {
            let Ok(seq) = u64::try_from(row.seq) else {
                tracing::warn!("roster frame with negative seq {} skipped", row.seq);
                continue;
            };
            match serde_json::from_value::<RosterFrame>(row.payload) {
                Ok(mut frame) => {
                    frame.seq = seq;
                    frames.push(frame);
                }
                Err(error) => {
                    tracing::warn!("unreadable roster frame {seq} skipped: {error}");
                }
            }
        }
        Ok(RosterLog::from_frames(frames))
    }

    fn append(&self, owner: Uuid, frame: RosterFrame) -> Result<(), RosterError> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| storage(format!("roster pool: {error}")))?;
        let thread = thread_id(owner);
        let mut seq = frame.seq.max(1);
        // A concurrent writer may take the computed sequence first; both unique
        // constraints (`thread, seq` and `event_id`) then drop our insert, so
        // the next number is tried.
        for _ in 0..3 {
            let Ok(stored) = i64::try_from(seq) else {
                return Err(storage("roster seq does not fit i64".to_string()));
            };
            let mut payload = serde_json::to_value(&frame)
                .map_err(|error| storage(format!("roster frame encode: {error}")))?;
            if let Some(object) = payload.as_object_mut() {
                object.insert("seq".to_string(), serde_json::json!(seq));
            }
            let inserted = diesel::insert_into(run_events::table)
                .values((
                    run_events::id.eq(Uuid::new_v4()),
                    run_events::v.eq(1i16),
                    run_events::thread_id.eq(&thread),
                    run_events::run_id.eq(&thread),
                    run_events::parent_run_id.eq(None::<String>),
                    run_events::seq.eq(stored),
                    run_events::event_type.eq(ROSTER_FRAME),
                    run_events::event_id.eq(frame_id(owner, seq)),
                    run_events::source.eq("agent"),
                    run_events::ts.eq(chrono::Utc::now()),
                    run_events::payload.eq(&payload),
                    run_events::bot_id.eq(Uuid::nil()),
                    run_events::user_id.eq(Some(owner)),
                    run_events::org_id.eq(None::<Uuid>),
                    run_events::created_at.eq(chrono::Utc::now()),
                ))
                .on_conflict(run_events::event_id)
                .do_nothing()
                .execute(&mut conn);
            match inserted {
                Ok(inserted) if inserted > 0 => return Ok(()),
                Ok(_) => seq = seq.saturating_add(1),
                Err(error) => {
                    let text = error.to_string();
                    if !text.contains("duplicate key") {
                        return Err(storage(format!("roster append: {error}")));
                    }
                    seq = seq.saturating_add(1);
                }
            }
        }
        Err(storage(format!(
            "roster append for {owner} lost the sequence race"
        )))
    }
}
