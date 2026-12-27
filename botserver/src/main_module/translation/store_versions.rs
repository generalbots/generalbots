//! Approved versions of a translation draft (#3096).
//!
//! An approval snapshots every segment of the draft into a numbered version and
//! never touches the previous rows, so a version is a fact rather than a state:
//! approving twice answers with version 2 while version 1 stays exactly as it
//! was, and restoring version 1 appends a new snapshot that records where it
//! came from instead of rewriting history.

use diesel::prelude::*;
use diesel::sql_types::{Integer, Nullable, Text};
use diesel::PgConnection;
use uuid::Uuid;

use super::store::parse_uuid;
use super::types::{Segment, Version, VersionDetail};

#[derive(QueryableByName)]
struct VersionRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Integer)]
    version: i32,
    #[diesel(sql_type = Text)]
    note: String,
    #[diesel(sql_type = Integer)]
    segment_count: i32,
    #[diesel(sql_type = Nullable<Integer>)]
    restored_from: Option<i32>,
    #[diesel(sql_type = Text)]
    created_at: String,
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

/// Snapshots the draft into a new version. `restored_from` names the version a
/// restore came from, and is empty for an ordinary approval.
pub fn approve(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
    note: &str,
    restored_from: Option<i32>,
) -> Result<Version, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    conn.transaction(|tx| approve_inner(tx, owner_id, job, job_id, note, restored_from))
}

/// The approval body, run inside the caller's transaction so the ownership
/// check, the snapshot and the status update are one atomic fact.
fn approve_inner(
    conn: &mut PgConnection,
    owner_id: &str,
    job: Uuid,
    job_id: &str,
    note: &str,
    restored_from: Option<i32>,
) -> Result<Version, diesel::result::Error> {
    ensure_owner(conn, job, owner_id)?;
    let version = next_version(conn, job)?;
    let id = diesel::sql_query(
        "INSERT INTO translation_versions (job_id, version, note, created_by, restored_from) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id::text AS id",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Integer, _>(version)
    .bind::<Text, _>(note)
    .bind::<Text, _>(owner_id)
    .bind::<Nullable<Integer>, _>(restored_from)
    .get_result::<IdRow>(conn)?
    .id;
    let version_id = parse_uuid(&id)?;
    // The snapshot is a copy of the working segments, taken in one statement so
    // a half-approved draft cannot exist.
    diesel::sql_query(
        "INSERT INTO translation_version_segments \
         (version_id, position, source_text, target_text, status, glossary_hits) \
         SELECT $2, s.position, s.source_text, s.target_text, s.status, s.glossary_hits \
         FROM translation_segments s WHERE s.job_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<diesel::sql_types::Uuid, _>(version_id)
    .execute(conn)?;
    let changed = diesel::sql_query(
        "UPDATE translation_jobs SET status = 'approved', current_version = $2, \
                updated_at = NOW() WHERE id = $1 AND owner_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Integer, _>(version)
    .bind::<Text, _>(owner_id)
    .execute(conn)?;
    if changed == 0 {
        return Err(diesel::result::Error::NotFound);
    }
    load_version(conn, &id)
}

/// A draft belongs to exactly one caller; approving another owner's draft is
/// indistinguishable from a missing draft and never creates a version row.
fn ensure_owner(
    conn: &mut PgConnection,
    job: Uuid,
    owner_id: &str,
) -> Result<(), diesel::result::Error> {
    let owned = diesel::sql_query(
        "SELECT id::text AS id FROM translation_jobs WHERE id = $1 AND owner_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Text, _>(owner_id)
    .get_result::<IdRow>(conn)
    .optional()?;
    match owned {
        Some(_) => Ok(()),
        None => Err(diesel::result::Error::NotFound),
    }
}

/// Loads an earlier version back into the working draft and records the restore
/// as a new version, so the old one stays restorable in turn.
pub fn restore(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
    version: i32,
) -> Result<Version, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let source = diesel::sql_query(
        "SELECT v.id::text AS id FROM translation_versions v \
         JOIN translation_jobs j ON j.id = v.job_id \
         WHERE v.job_id = $1 AND v.version = $2 AND j.owner_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Integer, _>(version)
    .bind::<Text, _>(owner_id)
    .get_result::<IdRow>(conn)
    .optional()?;
    let Some(source) = source else {
        return Err(diesel::result::Error::NotFound);
    };
    let note = format!("restored from version {version}");
    // One transaction: a restore that failed halfway must not leave a draft
    // without its segments.
    conn.transaction(|tx| {
        ensure_owner(tx, job, owner_id)?;
        diesel::sql_query(
            "DELETE FROM translation_segments WHERE job_id = $1 AND job_id IN \
             (SELECT id FROM translation_jobs WHERE owner_id = $2)",
        )
        .bind::<diesel::sql_types::Uuid, _>(job)
        .bind::<Text, _>(owner_id)
        .execute(tx)?;
        diesel::sql_query(
            "INSERT INTO translation_segments \
             (job_id, position, source_text, target_text, status, glossary_hits) \
             SELECT $1, s.position, s.source_text, s.target_text, s.status, s.glossary_hits \
             FROM translation_version_segments s WHERE s.version_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(job)
        .bind::<diesel::sql_types::Uuid, _>(parse_uuid(&source.id)?)
        .execute(tx)?;
        approve_inner(tx, owner_id, job, job_id, &note, Some(version))
    })
}

/// Every version of one draft, newest first.
pub fn list_versions(
    conn: &mut PgConnection,
    job_id: &str,
) -> Result<Vec<Version>, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let rows = diesel::sql_query(
        "SELECT v.id::text AS id, v.version, v.note, v.restored_from, \
                v.created_at::text AS created_at, \
                (SELECT COUNT(*)::int FROM translation_version_segments s \
                  WHERE s.version_id = v.id) AS segment_count \
         FROM translation_versions v WHERE v.job_id = $1 ORDER BY v.version DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .load::<VersionRow>(conn)?;
    Ok(rows.into_iter().map(VersionRow::into_version).collect())
}

/// One version with its segments, for review.
pub fn load_version_detail(
    conn: &mut PgConnection,
    owner_id: &str,
    job_id: &str,
    version: i32,
) -> Result<Option<VersionDetail>, diesel::result::Error> {
    let job = parse_uuid(job_id)?;
    let row = diesel::sql_query(
        "SELECT v.id::text AS id, v.version, v.note, v.restored_from, \
                v.created_at::text AS created_at, \
                (SELECT COUNT(*)::int FROM translation_version_segments s \
                  WHERE s.version_id = v.id) AS segment_count \
         FROM translation_versions v JOIN translation_jobs j ON j.id = v.job_id \
         WHERE v.job_id = $1 AND v.version = $2 AND j.owner_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .bind::<Integer, _>(version)
    .bind::<Text, _>(owner_id)
    .get_result::<VersionRow>(conn)
    .optional()?;
    let Some(row) = row else {
        return Ok(None);
    };
    let segments = load_version_segments(conn, &row.id)?;
    Ok(Some(VersionDetail {
        version: VersionRow::into_version(row),
        segments,
    }))
}

/// Segments of one approved version.
pub fn load_version_segments(
    conn: &mut PgConnection,
    version_id: &str,
) -> Result<Vec<Segment>, diesel::result::Error> {
    let version = parse_uuid(version_id)?;
    let rows = diesel::sql_query(
        "SELECT id::text AS id, position, source_text AS source, target_text AS target, \
                status, glossary_hits \
         FROM translation_version_segments WHERE version_id = $1 ORDER BY position",
    )
    .bind::<diesel::sql_types::Uuid, _>(version)
    .load::<SegmentRow>(conn)?;
    Ok(rows.into_iter().map(SegmentRow::into_segment).collect())
}

fn load_version(
    conn: &mut PgConnection,
    version_id: &str,
) -> Result<Version, diesel::result::Error> {
    let version = parse_uuid(version_id)?;
    let row = diesel::sql_query(
        "SELECT id::text AS id, version, note, restored_from, created_at::text AS created_at, \
                (SELECT COUNT(*)::int FROM translation_version_segments s \
                  WHERE s.version_id = v.id) AS segment_count \
         FROM translation_versions v WHERE v.id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(version)
    .get_result::<VersionRow>(conn)?;
    Ok(VersionRow::into_version(row))
}

/// Next version number for a draft: one past the highest approved so far.
fn next_version(conn: &mut PgConnection, job: Uuid) -> Result<i32, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT COALESCE(MAX(version), 0)::int AS version FROM translation_versions \
         WHERE job_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(job)
    .get_result::<VersionCountRow>(conn)?;
    Ok(row.version.saturating_add(1).max(1))
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Text)]
    id: String,
}

#[derive(QueryableByName)]
struct VersionCountRow {
    #[diesel(sql_type = Integer)]
    version: i32,
}

impl VersionRow {
    fn into_version(self) -> Version {
        Version {
            id: self.id,
            version: self.version,
            note: self.note,
            segment_count: self.segment_count,
            restored_from: self.restored_from,
            created_at: self.created_at,
        }
    }
}

impl SegmentRow {
    fn into_segment(self) -> Segment {
        Segment {
            id: self.id,
            position: self.position,
            source: self.source,
            target: self.target,
            status: self.status,
            glossary_hits: super::store::split_stored_hits(&self.glossary_hits),
            glossary_differences: Vec::new(),
        }
    }
}
