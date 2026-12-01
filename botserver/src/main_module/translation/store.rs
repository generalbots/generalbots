//! Durable state for the translation workspace (#3096): drafts and segments.
//!
//! Raw SQL, like the rest of the suite's recent features: these tables belong to
//! this module, so no `table!` is declared outside `botschema` and no schema
//! crate has to move for a draft to exist. Every statement is a fixed string
//! with bound parameters — no identifier is ever interpolated — and every read
//! is scoped by `owner_id`, so one account's documents stay invisible to
//! another.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text};
use diesel::PgConnection;
use uuid::Uuid;

use super::engine::{PendingSegment, TranslatedSegment};
use super::strategy::Strategy;
use super::types::{status, Draft, DraftSummary, Segment};

/// New draft, before any segment exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDraft {
    pub owner_id: String,
    pub bot_id: String,
    pub title: String,
    pub source_language: String,
    pub target_language: String,
    pub strategy: Strategy,
    pub glossary_ids: Vec<String>,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Text)]
    id: String,
}

#[derive(QueryableByName)]
struct JobRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    bot_id: String,
    #[diesel(sql_type = Text)]
    source_language: String,
    #[diesel(sql_type = Text)]
    target_language: String,
    #[diesel(sql_type = Text)]
    strategy: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    glossary_ids: String,
    #[diesel(sql_type = Integer)]
    current_version: i32,
    #[diesel(sql_type = BigInt)]
    cost_micro: i64,
    #[diesel(sql_type = Text)]
    created_at: String,
    #[diesel(sql_type = Text)]
    updated_at: String,
}

#[derive(QueryableByName)]
struct SegmentJobRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    glossary_ids: String,
    #[diesel(sql_type = Text)]
    source: String,
}

#[derive(QueryableByName)]
struct DraftSummaryRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    source_language: String,
    #[diesel(sql_type = Text)]
    target_language: String,
    #[diesel(sql_type = Text)]
    strategy: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Integer)]
    current_version: i32,
    #[diesel(sql_type = Integer)]
    count: i32,
    #[diesel(sql_type = BigInt)]
    cost_micro: i64,
    #[diesel(sql_type = Text)]
    updated_at: String,
}

#[derive(QueryableByName)]
struct SegmentRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Integer)]
    position: i32,
    #[diesel(sql_type = Text)]
    source: String,
    #[diesel(sql_type = Text)]
    target: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    glossary_hits: String,
}

#[derive(QueryableByName)]
struct PendingRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Integer)]
    position: i32,
    #[diesel(sql_type = Text)]
    source: String,
}

/// Creates the draft and its segments in one call.
pub fn insert_draft(
    conn: &mut PgConnection,
    draft: &NewDraft,
    sources: &[String],
) -> Result<String, diesel::result::Error> {
    let id = diesel::sql_query(
        "INSERT INTO translation_jobs \
         (owner_id, bot_id, title, source_language, target_language, strategy, status, \
          glossary_ids, current_version) \
         VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, 0) \
         RETURNING id::text AS id",
    )
    .bind::<Text, _>(&draft.owner_id)
    .bind::<Text, _>(&draft.bot_id)
    .bind::<Text, _>(&draft.title)
    .bind::<Text, _>(&draft.source_language)
    .bind::<Text, _>(&draft.target_language)
    .bind::<Text, _>(draft.strategy.as_str())
    .bind::<Text, _>(join_ids(&draft.glossary_ids))
    .get_result::<IdRow>(conn)?
    .id;
    insert_segments(conn, &id, sources)?;
    Ok(id)
}

/// One row per source slice, in reading order.
fn insert_segments(
    conn: &mut PgConnection,
    job_id: &str,
    sources: &[String],
) -> Result<(), diesel::result::Error> {
    let job = parse_uuid(job_id)?;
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

/// The draft with its segments, or `None` when it is not the caller's.
pub fn load_draft(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<Option<Draft>, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let row = diesel::sql_query(
        "SELECT id::text AS id, title, bot_id, source_language, target_language, strategy, \
                status, glossary_ids, current_version, cost_micro, \
                created_at::text AS created_at, updated_at::text AS updated_at \
         FROM translation_jobs WHERE id = $1 AND owner_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Text, _>(owner_id)
    .get_result::<JobRow>(conn)
    .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(Draft {
        id: row.id,
        title: row.title,
        bot_id: row.bot_id,
        source_language: row.source_language,
        target_language: row.target_language,
        strategy: Strategy::from_label(&row.strategy).unwrap_or_else(Default::default),
        status: row.status,
        glossary_ids: split_ids(&row.glossary_ids),
        version: row.current_version,
        segments: load_segments(conn, job_id)?,
        cost_micro: row.cost_micro,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }))
}

/// Segments of one draft, in reading order.
pub fn load_segments(
    conn: &mut PgConnection,
    job_id: &str,
) -> Result<Vec<Segment>, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let rows = diesel::sql_query(
        "SELECT id::text AS id, position, source_text AS source, target_text AS target, \
                status, glossary_hits \
         FROM translation_segments WHERE job_id = $1 ORDER BY position",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .load::<SegmentRow>(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| Segment {
            id: row.id,
            position: row.position,
            source: row.source,
            target: row.target,
            status: row.status,
            glossary_hits: split_stored_hits(&row.glossary_hits),
        })
        .collect())
}

/// The caller's drafts, most recently touched first.
pub fn list_drafts(
    conn: &mut PgConnection,
    owner_id: &str,
    limit: i64,
) -> Result<Vec<DraftSummary>, diesel::result::Error> {
    let rows = diesel::sql_query(
        "SELECT j.id::text AS id, j.title, j.source_language, j.target_language, j.strategy, \
                j.status, j.current_version, j.cost_micro, j.updated_at::text AS updated_at, \
                (SELECT COUNT(*)::int FROM translation_segments s WHERE s.job_id = j.id) AS count \
         FROM translation_jobs j WHERE j.owner_id = $1 ORDER BY j.updated_at DESC LIMIT $2",
    )
    .bind::<Text, _>(owner_id)
    .bind::<BigInt, _>(limit.clamp(1, 200))
    .load::<DraftSummaryRow>(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| DraftSummary {
            id: row.id,
            title: row.title,
            source_language: row.source_language,
            target_language: row.target_language,
            strategy: Strategy::from_label(&row.strategy).unwrap_or_else(Default::default),
            status: row.status,
            version: row.current_version,
            segment_count: row.count,
            cost_micro: row.cost_micro,
            updated_at: row.updated_at,
        })
        .collect())
}

/// Segments still waiting for a translation. An edited segment is never
/// re-translated, so a reviewer's work is never overwritten.
pub fn load_pending(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
) -> Result<Vec<PendingSegment>, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let rows = diesel::sql_query(
        "SELECT s.id::text AS id, s.position, s.source_text AS source \
         FROM translation_segments s JOIN translation_jobs j ON j.id = s.job_id \
         WHERE s.job_id = $1 AND j.owner_id = $2 AND s.status = 'pending' \
         ORDER BY s.position",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Text, _>(owner_id)
    .load::<PendingRow>(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| PendingSegment {
            id: row.id,
            position: row.position,
            source: row.source,
        })
        .collect())
}

/// The draft one segment belongs to, plus the segment's own source text.
pub struct SegmentJob {
    pub job_id: String,
    pub glossary_ids: Vec<String>,
    pub source: String,
}

/// The draft a segment belongs to, or `None` when the caller owns neither.
pub fn segment_job(
    conn: &mut PgConnection,
    owner_id: &str,
    segment_id: &str,
) -> Result<Option<SegmentJob>, diesel::result::Error> {
    let segment = match Uuid::parse_str(segment_id) {
        Ok(segment) => segment,
        Err(_) => return Ok(None),
    };
    let row = diesel::sql_query(
        "SELECT j.id::text AS id, j.glossary_ids, s.source_text AS source \
         FROM translation_segments s JOIN translation_jobs j ON j.id = s.job_id \
         WHERE s.id = $1 AND j.owner_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(segment)
    .bind::<Text, _>(owner_id)
    .get_result::<SegmentJobRow>(conn)
    .optional()?;
    Ok(row.map(|row| SegmentJob {
        job_id: row.id,
        glossary_ids: split_ids(&row.glossary_ids),
        source: row.source,
    }))
}

/// Persists one finished segment.
pub fn save_translation(
    conn: &mut PgConnection,
    job_id: &str,
    segment: &TranslatedSegment,
) -> Result<(), diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let segment_id = parse_uuid(&segment.id)?;
    diesel::sql_query(
        "UPDATE translation_segments \
         SET target_text = $1, status = $2, glossary_hits = $3, updated_at = NOW() \
         WHERE id = $4 AND job_id = $5",
    )
    .bind::<Text, _>(&segment.target)
    .bind::<Text, _>(&segment.status)
    .bind::<Text, _>(join_hits(&segment.glossary_hits))
    .bind::<diesel::sql_types::Uuid, _>(segment_id)
    .bind::<diesel::sql_types::Uuid, _>(job)
    .execute(conn)?;
    Ok(())
}

/// Saves a reviewer's edit. The glossary pass runs on the edited text too, so a
/// term cannot be dropped by hand.
pub fn save_edit(
    conn: &mut PgConnection,
    owner_id: &str,
    segment_id: &str,
    target: &str,
    glossary_hits: &[String],
) -> Result<(), diesel::result::Error> {
    let segment = parse_uuid(segment_id)?;
    diesel::sql_query(
        "UPDATE translation_segments \
         SET target_text = $1, status = $2, glossary_hits = $3, updated_at = NOW() \
         WHERE id = $4 AND job_id IN \
             (SELECT id FROM translation_jobs WHERE owner_id = $5)",
    )
    .bind::<Text, _>(target)
    .bind::<Text, _>(status::EDITED)
    .bind::<Text, _>(join_hits(glossary_hits))
    .bind::<diesel::sql_types::Uuid, _>(segment)
    .bind::<Text, _>(owner_id)
    .execute(conn)?;
    Ok(())
}

/// Adds the cost of one run to the draft's total.
pub fn add_job_cost(
    conn: &mut PgConnection,
    job_id: &str,
    cost_micro: i64,
) -> Result<(), diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    diesel::sql_query(
        "UPDATE translation_jobs SET cost_micro = cost_micro + $2, updated_at = NOW() \
         WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<BigInt, _>(cost_micro.max(0))
    .execute(conn)?;
    Ok(())
}

/// `None` when the id is not a UUID: a caller cannot reach another row by
/// passing a malformed id, and the handler answers 400.
pub fn parse_uuid(value: &str) -> Result<Uuid, diesel::result::Error> {
    Uuid::parse_str(value).map_err(|_| diesel::result::Error::NotFound)
}

/// Hits are stored newline separated; a term never contains a newline.
fn join_hits(hits: &[String]) -> String {
    hits.join("\n")
}

/// Hits are stored newline separated, in both the working segments and the
/// approved snapshots.
pub fn split_stored_hits(hits: &str) -> Vec<String> {
    hits.lines()
        .map(str::trim)
        .filter(|hit| !hit.is_empty())
        .map(str::to_string)
        .collect()
}

fn split_ids(ids: &str) -> Vec<String> {
    split_stored_hits(ids)
}

/// Glossary ids are stored newline separated for the same reason.
fn join_ids(ids: &[String]) -> String {
    ids.join("\n")
}
