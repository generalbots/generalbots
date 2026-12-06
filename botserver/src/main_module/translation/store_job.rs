//! Run rows for the translation workspace (#3096): start, transitions and the
//! report a client polls.
//!
//! The job row is the single place a run's lifecycle is persisted, so a status
//! request after a restart still names the state the engine reached. Every
//! transition is a conditional `UPDATE` — the state it requires is part of the
//! statement, not a value read a moment earlier — so two requests cannot both
//! believe they moved the same row.
//!
//! Raw SQL for the same reason as `store`: these tables belong to this module,
//! no `table!` is declared outside `botschema` (#1497), and every read is
//! scoped by `owner_id`.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use diesel::PgConnection;

use super::job::{self, JobMode};
use super::store;
use super::strategy::Strategy;
use super::types::{status, JobFailure, JobRun};

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Text)]
    id: String,
}

/// Everything one start request persists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRun {
    pub owner_id: String,
    pub bot_id: String,
    pub title: String,
    pub source_language: String,
    pub target_language: String,
    pub mode: JobMode,
    pub strategy: Strategy,
    pub glossary_ids: Vec<String>,
    /// Fingerprint of the request; the row is unique on owner plus this key.
    pub idempotency_key: String,
}

/// What a start request created: the job id and whether it is new.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartOutcome {
    pub job_id: String,
    /// `false` when an identical request already had a job, which is answered
    /// with that job instead of a second translation (and a second charge).
    pub created: bool,
}

/// Creates the job and its segments, or answers the job an identical request
/// already started.
///
/// One transaction: a segment insert that fails cannot leave a half-built job
/// behind, which would answer the next identical request with a job that has
/// nothing to translate.
pub fn start(
    conn: &mut PgConnection,
    run: &NewRun,
    sources: &[String],
) -> Result<StartOutcome, diesel::result::Error> {
    conn.transaction(|conn| start_inner(conn, run, sources))
}

/// The insert itself, run inside the start transaction.
fn start_inner(
    conn: &mut PgConnection,
    run: &NewRun,
    sources: &[String],
) -> Result<StartOutcome, diesel::result::Error> {
    let inserted = diesel::sql_query(
        "INSERT INTO translation_jobs \
         (owner_id, bot_id, title, source_language, target_language, strategy, status, \
          glossary_ids, current_version, state, mode, idempotency_key) \
         VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, 0, 'queued', $8, $9) \
         ON CONFLICT (owner_id, idempotency_key) WHERE idempotency_key <> '' \
         DO NOTHING RETURNING id::text AS id",
    )
    .bind::<Text, _>(&run.owner_id)
    .bind::<Text, _>(&run.bot_id)
    .bind::<Text, _>(&run.title)
    .bind::<Text, _>(&run.source_language)
    .bind::<Text, _>(&run.target_language)
    .bind::<Text, _>(run.strategy.as_str())
    .bind::<Text, _>(join_ids(&run.glossary_ids))
    .bind::<Text, _>(run.mode.as_str())
    .bind::<Text, _>(&run.idempotency_key)
    .get_result::<IdRow>(conn)
    .optional()?;
    if let Some(row) = inserted {
        insert_segments(conn, &row.id, sources)?;
        return Ok(StartOutcome {
            job_id: row.id,
            created: true,
        });
    }
    let existing = diesel::sql_query(
        "SELECT id::text AS id FROM translation_jobs \
         WHERE owner_id = $1 AND idempotency_key = $2",
    )
    .bind::<Text, _>(&run.owner_id)
    .bind::<Text, _>(&run.idempotency_key)
    .get_result::<IdRow>(conn)
    .optional()?;
    match existing {
        Some(row) => Ok(StartOutcome {
            job_id: row.id,
            created: false,
        }),
        // The conflict index saw a row this owner cannot read back: the request
        // is answered as a failure instead of inventing an id.
        None => Err(diesel::result::Error::NotFound),
    }
}

/// One row per source slice, in reading order.
fn insert_segments(
    conn: &mut PgConnection,
    job_id: &str,
    sources: &[String],
) -> Result<(), diesel::result::Error> {
    let job = store::parse_uuid(job_id)?;
    for (position, source) in sources.iter().enumerate() {
        let position = i32::try_from(position).unwrap_or(i32::MAX);
        diesel::sql_query(
            "INSERT INTO translation_segments (job_id, position, source_text) VALUES ($1, $2, $3)",
        )
        .bind::<diesel::sql_types::Uuid, _>(job)
        .bind::<Integer, _>(position)
        .bind::<Text, _>(source)
        .execute(conn)?;
    }
    Ok(())
}

/// Moves a job into `running`. False means the job was already finished or
/// cancelled, and the caller has to read the state it really reached.
pub fn mark_running(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<bool, diesel::result::Error> {
    transition(
        conn,
        "UPDATE translation_jobs \
         SET state = 'running', started_at = COALESCE(started_at, NOW()), updated_at = NOW() \
         WHERE id = $1 AND owner_id = $2 AND state IN ('queued', 'running')",
        owner_id,
        job_id,
    )
}

/// Moves a running job into `done`, clearing any reason a previous attempt
/// recorded.
pub fn mark_done(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<bool, diesel::result::Error> {
    transition(
        conn,
        "UPDATE translation_jobs \
         SET state = 'done', failure_code = '', failure_message = '', \
             finished_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND owner_id = $2 AND state = 'running'",
        owner_id,
        job_id,
    )
}

/// Moves a waiting or running job into `failed`, recording the typed reason.
pub fn mark_failed(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
    reason: &str,
    message: &str,
) -> Result<bool, diesel::result::Error> {
    let job = store::parse_uuid(job_id)?;
    let changed = diesel::sql_query(
        "UPDATE translation_jobs \
         SET state = 'failed', failure_code = $3, failure_message = $4, \
             finished_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND owner_id = $2 AND state IN ('queued', 'running')",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Text, _>(owner_id)
    .bind::<Text, _>(reason)
    .bind::<Text, _>(truncate(message))
    .execute(conn)?;
    Ok(changed == 1)
}

/// Moves a waiting or running job into `cancelled`. A cancel that arrives while
/// the model is answering wins: the run stops and writes no result back.
pub fn mark_cancelled(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<bool, diesel::result::Error> {
    let job = store::parse_uuid(job_id)?;
    let changed = diesel::sql_query(
        "UPDATE translation_jobs \
         SET state = 'cancelled', failure_code = $3, failure_message = $4, \
             finished_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND owner_id = $2 AND state IN ('queued', 'running')",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Text, _>(owner_id)
    .bind::<Text, _>(job::reason::CANCELLED)
    .bind::<Text, _>("The translation was cancelled before it finished")
    .execute(conn)?;
    Ok(changed == 1)
}

/// The state of one job, without loading its segments: the cheap read a run
/// makes to notice that a cancel landed while it was translating.
pub fn load_state(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<Option<String>, diesel::result::Error> {
    let job = store::parse_uuid(job_id)?;
    diesel::sql_query("SELECT state FROM translation_jobs WHERE id = $1 AND owner_id = $2")
        .bind::<diesel::sql_types::Uuid, _>(job)
        .bind::<Text, _>(owner_id)
        .get_result::<StateRow>(conn)
        .optional()
        .map(|row| row.map(|row| row.state))
}

/// The job as the status endpoint reports it, or `None` when it is not the
/// caller's.
pub fn load_run(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<Option<JobRun>, diesel::result::Error> {
    let job = store::parse_uuid(job_id)?;
    let row = diesel::sql_query(
        "SELECT id::text AS id, state, mode, source_language, target_language, \
                failure_code, failure_message, cost_micro, \
                created_at::text AS created_at, updated_at::text AS updated_at, \
                started_at::text AS started_at, finished_at::text AS finished_at \
         FROM translation_jobs WHERE id = $1 AND owner_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Text, _>(owner_id)
    .get_result::<RunRow>(conn)
    .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    let segments = store::load_segments(conn, &row.id)?;
    let segment_count = i32::try_from(segments.len()).unwrap_or(i32::MAX);
    let translated_count = segments
        .iter()
        .filter(|segment| segment.status != status::PENDING)
        .count();
    let glossary_applied = job::glossary_applied(&segments);
    Ok(Some(JobRun {
        id: row.id,
        state: row.state,
        mode: JobMode::from_label(&row.mode).unwrap_or_default(),
        source_language: row.source_language,
        target_language: row.target_language,
        failure: failure_of(&row.failure_code, &row.failure_message),
        cost_micro: row.cost_micro,
        segment_count,
        translated_count: i32::try_from(translated_count).unwrap_or(i32::MAX),
        glossary_applied,
        created_at: row.created_at,
        started_at: row.started_at,
        finished_at: row.finished_at,
        updated_at: row.updated_at,
    }))
}

#[derive(QueryableByName)]
struct StateRow {
    #[diesel(sql_type = Text)]
    state: String,
}

#[derive(QueryableByName)]
struct RunRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Text)]
    mode: String,
    #[diesel(sql_type = Text)]
    source_language: String,
    #[diesel(sql_type = Text)]
    target_language: String,
    #[diesel(sql_type = Text)]
    failure_code: String,
    #[diesel(sql_type = Text)]
    failure_message: String,
    #[diesel(sql_type = BigInt)]
    cost_micro: i64,
    #[diesel(sql_type = Text)]
    created_at: String,
    #[diesel(sql_type = Text)]
    updated_at: String,
    #[diesel(sql_type = Nullable<Text>)]
    started_at: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    finished_at: Option<String>,
}

/// A finished-with-reason run reports its reason; a healthy one reports none.
fn failure_of(code: &str, message: &str) -> Option<JobFailure> {
    if code.trim().is_empty() {
        return None;
    }
    Some(JobFailure {
        reason: code.to_string(),
        message: message.to_string(),
    })
}

/// Runs the conditional update and answers whether it moved the row.
fn transition(
    conn: &mut PgConnection,
    statement: &str,
    owner_id: &str,
    job_id: &str,
) -> Result<bool, diesel::result::Error> {
    let job = store::parse_uuid(job_id)?;
    let changed = diesel::sql_query(statement)
        .bind::<diesel::sql_types::Uuid, _>(job)
        .bind::<Text, _>(owner_id)
        .execute(conn)?;
    Ok(changed == 1)
}

/// Failure messages are the workspace's own text, but they still have a bound.
fn truncate(message: &str) -> String {
    message.chars().take(500).collect()
}

/// Glossary ids are stored newline separated, like the store does.
fn join_ids(ids: &[String]) -> String {
    ids.join("\n")
}
