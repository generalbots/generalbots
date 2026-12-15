//! Read the independent source and destination rollback ledgers. The source
//! credential here is for a ledger replica, separate from the frozen XRM DB.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, Utc};
use diesel::{prelude::*, sql_types::{BigInt, Bool, Nullable, Text, Timestamptz, Uuid as DbUuid}};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::{api::JobCtx, cutover::RollbackImpact, source::{VAULT_PATH, XrmError, with_read}};

const MAX_ROWS: usize = 100_000;
static READERS: Semaphore = Semaphore::const_new(2);

#[derive(QueryableByName)]
struct Header {
    #[diesel(sql_type = DbUuid)]
    observation_id: Uuid,
    #[diesel(sql_type = Text)]
    surface: String,
    #[diesel(sql_type = Timestamptz)]
    observed_at: DateTime<Utc>,
    #[diesel(sql_type = BigInt)]
    expected_rows: i64,
    #[diesel(sql_type = Bool)]
    complete: bool,
}

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = Text)]
    surface: String,
    #[diesel(sql_type = Text)]
    record_key: String,
    #[diesel(sql_type = Nullable<Text>)]
    baseline_digest: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    current_digest: Option<String>,
}

type Rows = BTreeMap<String, BTreeMap<String, (Option<String>, Option<String>)>>;

struct Snapshot {
    id: Uuid,
    at: DateTime<Utc>,
    rows: Rows,
}

async fn credentials() -> Option<(String, String)> {
    let manager = botcoresecrets::SecretsManager::get_clone().ok()?;
    let values = manager.get_secret(VAULT_PATH).await.ok()?;
    let source = values.get("rollback_source_dsn")?.trim();
    let destination = values.get("rollback_destination_dsn")?.trim();
    if source.is_empty() || destination.is_empty() || source == destination
        || values.get("dsn").is_some_and(|primary| primary.trim() == source)
        || std::env::var(super::source::ENV_DSN).is_ok_and(|primary| primary.trim() == source)
    {
        return None;
    }
    Some((source.to_owned(), destination.to_owned()))
}

pub(super) async fn refresh(ctx: &JobCtx, impact: &RollbackImpact) -> Option<Value> {
    let permit = READERS.try_acquire().ok()?;
    let (source, destination) = credentials().await?;
    let cutover_at = DateTime::parse_from_rfc3339(&impact.cutover_at).ok()?.with_timezone(&Utc);
    let revision = impact.ledger_revision.clone();
    let surfaces: BTreeSet<String> = impact.surfaces.iter().cloned().collect();
    if surfaces.is_empty() { return None; }
    let (job, org, branch) = (ctx.job_id, ctx.org_id, ctx.branch_id);
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let source = with_read(&source, |conn| read(conn, job, org, branch, cutover_at, &revision, &surfaces)).ok()?;
        let destination = with_read(&destination, |conn| read(
            conn, job, org, branch, cutover_at, &revision, &surfaces,
        )).ok()?;
        assemble(source, destination, &revision)
    }).await.ok().flatten()
}

fn read(
    conn: &mut PgConnection, job: Uuid, org: Uuid, branch: Uuid,
    cutover_at: DateTime<Utc>, revision: &str, surfaces: &BTreeSet<String>,
) -> Result<Snapshot, XrmError> {
    let headers = diesel::sql_query(
        "WITH selected AS (
            SELECT observation_id FROM public.gb_migration_rollback_snapshots
            WHERE job_id=$1 AND org_id=$2 AND branch_id=$3 AND cutover_at=$4
              AND cutover_revision=$5
            ORDER BY observed_at DESC, observation_id DESC LIMIT 1
         )
         SELECT h.observation_id,h.surface,h.observed_at,h.expected_rows,h.complete
         FROM public.gb_migration_rollback_snapshots h JOIN selected s USING(observation_id)
         WHERE h.job_id=$1 AND h.org_id=$2 AND h.branch_id=$3 AND h.cutover_at=$4
           AND h.cutover_revision=$5 LIMIT 9",
    )
    .bind::<DbUuid, _>(job).bind::<DbUuid, _>(org).bind::<DbUuid, _>(branch)
    .bind::<Timestamptz, _>(cutover_at).bind::<Text, _>(revision)
    .load::<Header>(conn)?;
    let head = headers.first().ok_or(XrmError::QueryFailed)?;
    let (id, at) = (head.observation_id, head.observed_at);
    let now = Utc::now();
    if id.is_nil() || at < cutover_at || at > now || now - at > Duration::minutes(5) {
        return Err(XrmError::QueryFailed);
    }
    let mut expected = BTreeMap::new();
    let mut total = 0usize;
    for header in headers {
        let count = usize::try_from(header.expected_rows).map_err(|_| XrmError::QueryFailed)?;
        total = total.saturating_add(count);
        if header.observation_id != id || header.observed_at != at || !header.complete
            || expected.insert(header.surface, count).is_some() || total > MAX_ROWS
        {
            return Err(XrmError::QueryFailed);
        }
    }
    if expected.keys().ne(surfaces.iter()) {
        return Err(XrmError::QueryFailed);
    }
    let mut rows: Rows = expected.keys().map(|surface| (surface.clone(), BTreeMap::new())).collect();
    for row in diesel::sql_query(
        "SELECT surface,record_key,baseline_digest,current_digest
         FROM public.gb_migration_rollback_versions
         WHERE job_id=$1 AND org_id=$2 AND branch_id=$3 AND cutover_at=$4
           AND cutover_revision=$5 AND observation_id=$6 LIMIT $7",
    )
    .bind::<DbUuid, _>(job).bind::<DbUuid, _>(org).bind::<DbUuid, _>(branch)
    .bind::<Timestamptz, _>(cutover_at).bind::<Text, _>(revision)
    .bind::<DbUuid, _>(id).bind::<BigInt, _>((total + 1) as i64)
    .load::<Row>(conn)?
    {
        let valid = |value: &str| value.len() == 64 && value.bytes().all(|part| part.is_ascii_hexdigit() && !part.is_ascii_uppercase());
        if !valid(&row.record_key)
            || row.baseline_digest.as_deref().is_some_and(|digest| !valid(digest))
            || row.current_digest.as_deref().is_some_and(|digest| !valid(digest))
            || (row.baseline_digest.is_none() && row.current_digest.is_none())
        {
            return Err(XrmError::QueryFailed);
        }
        let records = rows.get_mut(&row.surface).ok_or(XrmError::QueryFailed)?;
        if records.insert(row.record_key, (row.baseline_digest, row.current_digest)).is_some() {
            return Err(XrmError::QueryFailed);
        }
    }
    if rows.iter().any(|(surface, records)| expected.get(surface) != Some(&records.len())) {
        return Err(XrmError::QueryFailed);
    }
    Ok(Snapshot { id, at, rows })
}

fn assemble(source: Snapshot, destination: Snapshot, revision: &str) -> Option<Value> {
    if source.id != destination.id || source.at != destination.at {
        return None;
    }
    fn version(digest: Option<&String>) -> Value {
        match digest {
            Some(digest) => json!({"state":"present","digest":digest}),
            None => json!({"state":"absent"}),
        }
    }
    fn side(value: Option<&(Option<String>, Option<String>)>) -> Value {
        json!({
            "baseline": version(value.and_then(|v| v.0.as_ref())),
            "current": version(value.and_then(|v| v.1.as_ref())),
        })
    }
    let mut total = 0;
    let mut surfaces = Vec::new();
    for (id, left) in &source.rows {
        let right = destination.rows.get(id)?;
        let keys: BTreeSet<_> = left.keys().chain(right.keys()).collect();
        total += keys.len();
        if total > MAX_ROWS { return None; }
        let rows: Vec<_> = keys.into_iter().map(|key| json!({
            "key":key, "source":side(left.get(key)), "destination":side(right.get(key))
        })).collect();
        surfaces.push(json!({
            "id": id, "source_complete":true, "destination_complete":true,
            "expected_rows":rows.len(), "rows":rows,
        }));
    }
    Some(json!({"cutover_revision":revision,"observed_at":source.at,"observation_id":source.id,"surfaces":surfaces}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(id: Uuid, at: DateTime<Utc>, records: BTreeMap<String, (Option<String>, Option<String>)>) -> Snapshot {
        Snapshot { id, at, rows: BTreeMap::from([("contacts".into(), records)]) }
    }

    #[test]
    fn report_counts_divergence_without_exposing_records() {
        let at = Utc::now();
        let id = Uuid::new_v4();
        let before = "a".repeat(64);
        let mut left = BTreeMap::new();
        let mut right = BTreeMap::new();
        for item in 1..=7 {
            let key = format!("{item:064x}");
            let source = if item <= 3 { "b".repeat(64) } else { before.clone() };
            let destination = if item <= 3 { "c".repeat(64) } else { before.clone() };
            left.insert(key.clone(), (Some(before.clone()), Some(source)));
            right.insert(key, (Some(before.clone()), Some(destination)));
        }
        for item in 8..=9 {
            right.insert(format!("{item:064x}"), (None, Some(before.clone())));
        }
        let report = assemble(snapshot(id, at, left), snapshot(id, at, right), "cutover").unwrap();
        let mut impact = RollbackImpact {
            cutover_at: (at - Duration::seconds(1)).to_rfc3339(),
            assessed_at: String::new(),
            cutover_revision: "decision".into(),
            ledger_revision: "cutover".into(),
            coverage: "unknown".into(),
            observation_id: None,
            surfaces: vec!["contacts".into()],
            counts: None,
        };
        super::super::rollback_ledger::enrich(&mut impact, report);
        assert_eq!(impact.coverage, "complete");
        assert_eq!(impact.observation_id, Some(id));
        let public = serde_json::to_value(&impact).unwrap();
        assert_eq!(public["counts"], json!({
            "destination_only": 2, "source_only": 0, "conflicts": 3, "unchanged": 4
        }));
        assert!(!public.to_string().contains(&before));
    }

    #[test]
    fn newer_destination_observation_invalidates_source_snapshot() {
        let at = Utc::now();
        let source = snapshot(Uuid::new_v4(), at, BTreeMap::new());
        let destination = snapshot(Uuid::new_v4(), at, BTreeMap::new());
        assert!(assemble(source, destination, "cutover").is_none());
    }
}
