//! Boot-time reindex of persisted legacy-import KB rows (#4543).
//!
//! Legacy document ingestion projects cited chunks into the process-local KB
//! index and persists a `kb_documents` row. The in-memory index is empty after
//! a restart/redeploy, so this best-effort loader replays the rows of every bot
//! living in the current Drive bucket back into that index without requiring a
//! re-import.

use std::collections::HashSet;
use std::sync::Arc;

use botcore::shared::state::AppState;
use botdocs::handlers_api::kb_row_backfill::{
    reindex_kb_document_rows, PersistedKbDocument,
};
use botdocs::state::DocState;
use diesel::prelude::*;
use uuid::Uuid;

const LEGACY_IMPORT_COLLECTION: &str = "legacy-import";
const MAX_REINDEX_ROWS: i64 = 10_000;

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct BotBucketRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    branch_slug: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    org_slug: Option<String>,
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct PersistedKbRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    bot_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    file_path: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    collection_name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)]
    metadata: Option<serde_json::Value>,
}

/// Bot ids whose Drive bucket matches the server's configured bucket. This
/// keeps persisted rows of another tenant out of this process's KB index.
fn bucket_bot_ids(
    conn: &mut PgConnection,
    bucket: &str,
) -> Result<HashSet<Uuid>, diesel::result::Error> {
    let rows: Vec<BotBucketRow> = diesel::sql_query(
        "SELECT b.id, b.name, br.slug AS branch_slug, o.slug AS org_slug \
         FROM bots b \
         LEFT JOIN branches br ON br.id = b.branch_id \
         LEFT JOIN organizations o ON o.org_id = b.org_id",
    )
    .load(conn)?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            botbasic_core::utils::resolve_bot_drive_location(
                &row.name,
                row.branch_slug.as_deref(),
                row.org_slug.as_deref(),
            )
            .bucket
                == bucket
        })
        .map(|row| row.id)
        .collect())
}

fn load_persisted_rows(
    conn: &mut PgConnection,
    bot_ids: &HashSet<Uuid>,
) -> Result<Vec<PersistedKbDocument>, diesel::result::Error> {
    if bot_ids.is_empty() {
        return Ok(Vec::new());
    }
    // Uuid display strings are validated hex identifiers, never caller input.
    let mut ids: Vec<String> = bot_ids.iter().map(|id| format!("'{id}'")).collect();
    ids.sort();
    let sql = format!(
        "SELECT id::text AS id, bot_id::text AS bot_id, file_path, collection_name, metadata \
         FROM kb_documents \
         WHERE collection_name = $1 AND bot_id::text IN ({}) \
         ORDER BY updated_at ASC LIMIT {}",
        ids.join(","),
        MAX_REINDEX_ROWS
    );
    let rows: Vec<PersistedKbRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Text, _>(LEGACY_IMPORT_COLLECTION)
        .load(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| PersistedKbDocument {
            id: row.id,
            bot_id: row.bot_id,
            file_path: row.file_path,
            collection_name: row.collection_name,
            metadata: row.metadata,
        })
        .collect())
}

/// Replay persisted `kb_documents` rows into `docs`'s in-memory KB index.
/// Best effort: a database or projection failure is logged and returns 0.
pub async fn reindex_persisted_kb_documents(
    state: &Arc<AppState>,
    docs: &Arc<DocState>,
) -> usize {
    let pool = state.conn.clone();
    let bucket = state.bucket_name.clone();
    let rows = tokio::task::spawn_blocking(move || {
        let mut conn = match pool.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::warn!("document KB reindex: database pool unavailable: {error}");
                return Vec::new();
            }
        };
        let bot_ids = match bucket_bot_ids(&mut conn, &bucket) {
            Ok(ids) => ids,
            Err(error) => {
                log::warn!("document KB reindex: could not resolve bucket bots: {error}");
                return Vec::new();
            }
        };
        match load_persisted_rows(&mut conn, &bot_ids) {
            Ok(rows) => rows,
            Err(error) => {
                log::warn!("document KB reindex: could not load kb_documents rows: {error}");
                Vec::new()
            }
        }
    })
    .await
    .unwrap_or_else(|error| {
        log::warn!("document KB reindex task failed: {error}");
        Vec::new()
    });
    let indexed = reindex_kb_document_rows(docs, &rows);
    if indexed > 0 {
        log::info!(
            "botdocs: reindexed {indexed} persisted legacy-import KB document(s) from {}",
            state.bucket_name
        );
    }
    indexed
}
