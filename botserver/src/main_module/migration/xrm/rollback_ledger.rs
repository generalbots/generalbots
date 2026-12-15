//! Compare opaque record versions supplied by the migration engine. Partial or
//! obsolete snapshots are never presented as a complete impact assessment.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::cutover::RollbackImpact;

const MAX_ROWS: usize = 100_000;
pub(super) const RUN_KIND: &str = "rollback-ledger";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    cutover_revision: String,
    observed_at: DateTime<Utc>,
    #[serde(default)]
    observation_id: Option<uuid::Uuid>,
    surfaces: Vec<SurfaceLedger>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SurfaceLedger {
    id: String,
    source_complete: bool,
    destination_complete: bool,
    expected_rows: usize,
    rows: Vec<Record>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    // An opaque, stable identity. This is never returned to the browser.
    key: String,
    source: Side,
    destination: Side,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    baseline: Version,
    current: Version,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum Version {
    Absent,
    Present { digest: String },
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(super) struct Counts {
    destination_only: usize,
    source_only: usize,
    conflicts: usize,
    unchanged: usize,
}

pub(super) fn enrich(impact: &mut RollbackImpact, report: serde_json::Value) {
    let Ok(ledger) = serde_json::from_value::<Ledger>(report) else { return; };
    let Ok(cutover) = DateTime::parse_from_rfc3339(&impact.cutover_at) else { return; };
    if ledger.cutover_revision != impact.cutover_revision
        || ledger.observed_at < cutover.with_timezone(&Utc)
        || ledger.observed_at > Utc::now()
        || Utc::now() - ledger.observed_at > chrono::Duration::minutes(5)
        || impact.surfaces.is_empty()
    {
        return;
    }
    let expected: BTreeSet<_> = impact.surfaces.iter().map(String::as_str).collect();
    let mut covered = BTreeSet::new();
    let mut total = 0usize;
    let mut counts = Counts::default();
    for surface in &ledger.surfaces {
        total = total.saturating_add(surface.rows.len());
        if !expected.contains(surface.id.as_str()) || !covered.insert(surface.id.as_str())
            || !surface.source_complete || !surface.destination_complete
            || surface.rows.len() != surface.expected_rows || total > MAX_ROWS
        {
            return;
        }
        let mut seen = BTreeSet::new();
        for row in &surface.rows {
            if row.key.is_empty() || row.key.len() > 256 || !seen.insert(row.key.as_str()) {
                return;
            }
            match (
                row.source.baseline != row.source.current,
                row.destination.baseline != row.destination.current,
            ) {
                (false, false) => counts.unchanged += 1,
                (true, false) => counts.source_only += 1,
                (false, true) => counts.destination_only += 1,
                (true, true) => counts.conflicts += 1,
            }
        }
    }
    if covered != expected { return; }
    impact.coverage = "complete".into();
    impact.observation_id = ledger.observation_id;
    impact.assessed_at = ledger.observed_at.to_rfc3339();
    impact.counts = Some(counts);
}
