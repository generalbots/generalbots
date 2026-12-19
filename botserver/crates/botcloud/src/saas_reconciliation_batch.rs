//! Bounded reconciliation batches with resume checkpoints (#4225).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::saas_reconciliation::{LegacyCommercialRow, ReconciliationCursor};


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciliationBatch {
    pub installation_id: Uuid,
    pub dry_run: bool,
    pub rows: Vec<LegacyCommercialRow>,
    pub next_cursor: Option<ReconciliationCursor>,
    pub done: bool,
}

/// Returns one bounded, stable page of source rows after an optional cursor.
pub fn next_reconciliation_batch(
    installation_id: Uuid,
    mut rows: Vec<LegacyCommercialRow>,
    after: Option<&ReconciliationCursor>,
    limit: usize,
) -> ReconciliationBatch {
    rows.sort_by(|a, b| {
        a.source_table
            .cmp(&b.source_table)
            .then_with(|| a.source_id.cmp(&b.source_id))
    });
    let start = match after {
        Some(cursor) => rows
            .iter()
            .position(|r| {
                (r.source_table.as_str(), r.source_id)
                    > (cursor.last_source_table.as_str(), cursor.last_source_id)
            })
            .unwrap_or(rows.len()),
        None => 0,
    };
    let bounded = limit.max(1);
    let total_rows = rows.len();
    let page: Vec<LegacyCommercialRow> = rows
        .into_iter()
        .skip(start)
        .take(bounded)
        .collect();
    let done = start + page.len() >= total_rows;
    let next_cursor = if done {
        None
    } else {
        page.last().map(|row| ReconciliationCursor {
            last_source_table: row.source_table.clone(),
            last_source_id: row.source_id,
        })
    };
    ReconciliationBatch {
        installation_id,
        dry_run: true,
        rows: page,
        next_cursor,
        done,
    }
}
