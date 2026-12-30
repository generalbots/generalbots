//! Product API for cleaning up imported KB rows (#4543).
//!
//! `/api/database/*` targets each bot's own application database, so
//! `kb_documents` (a platform table in the main database) cannot be deleted
//! through the Database app. This endpoint is the supported product cleanup
//! path: administrator-only, tenant/bot-scoped, CSRF-protected by the shared
//! middleware stack, and it also evicts the rows from the in-memory KB index
//! and removes their manifest entries so a later re-import is not skipped.

use std::collections::HashSet;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botcore::shared::state::AppState;
use botdocs::ingest::{IndexEntry, IngestManifest};
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::super::scope::TenantScope;
use super::super::{api_error, api_error_internal, handlers::requested_bot};
use super::store;

const LEGACY_IMPORT_COLLECTION: &str = "legacy-import";
const MAX_KB_ROWS: i64 = 10_000;

#[derive(Debug, Default, Deserialize)]
pub(super) struct KbCleanupRequest {
    #[serde(default)]
    pub bot_id: Option<String>,
    /// Relative source-path prefix (e.g. `UAT4543W-W1/`).
    #[serde(default)]
    pub prefix: Option<String>,
    /// Exact deterministic document ids (`ingest-…`) or row UUIDs.
    #[serde(default)]
    pub document_ids: Vec<String>,
    /// Import run id recorded on the row metadata.
    #[serde(default)]
    pub import_id: Option<String>,
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct KbRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    file_path: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)]
    metadata: Option<Value>,
}

fn metadata_document_id(metadata: Option<&Value>, file_path: &str) -> String {
    metadata
        .and_then(|value| value.get("document_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| botdocs::ingest::document_id_for_path(file_path))
}

/// True when a manifest entry matches the same cleanup filter as the KB rows.
/// `matched_paths` covers rows addressed by row UUID or legacy metadata;
/// `prefix`, `import_id` and `document_ids` also drop manifest-only entries
/// (for example blocked/archive destinations that never got a KB row) so a
/// later re-import is not skipped.
fn manifest_entry_matches(
    path: &str,
    entry: &IndexEntry,
    prefix: Option<&str>,
    import_id: Option<&str>,
    document_ids: &HashSet<String>,
    matched_paths: &HashSet<String>,
) -> bool {
    if matched_paths.contains(path) {
        return true;
    }
    let prefix_ok = prefix.is_none_or(|prefix| path.starts_with(prefix));
    let import_ok = import_id.is_none_or(|import_id| entry.import_id.as_str() == import_id);
    let ids_ok = document_ids.is_empty()
        || document_ids.contains(&entry.document_id)
        || document_ids.contains(&entry.source_path)
        || document_ids.contains(path);
    prefix_ok && import_ok && ids_ok
}

/// `POST /api/migration/documents/kb/cleanup`
///
/// Deletes imported `kb_documents` rows matching the supplied filter, evicts
/// their chunks from the Docs KB index, and drops matching manifest entries.
/// Requires at least one filter (`prefix`, `document_ids` or `import_id`).
pub(super) async fn cleanup_kb(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<KbCleanupRequest>,
) -> Response {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(request.bot_id.as_ref()))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    if crate::security::user_role::resolve_user_role(&state.conn, scope.user_id)
        != crate::security::user_role::ROLE_ADMIN
    {
        return api_error(
            &locale,
            StatusCode::FORBIDDEN,
            "error-permission-denied",
        )
        .into_response();
    }

    let prefix = match request
        .prefix
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => match store::sanitize_prefix(raw) {
            Ok(cleaned) => Some(cleaned),
            Err(_) => {
                return api_error(&locale, StatusCode::BAD_REQUEST, "error-http-400")
                    .into_response();
            }
        },
        None => None,
    };
    let import_id = request
        .import_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if import_id.as_deref().is_some_and(|value| value.len() > 128) {
        return api_error(&locale, StatusCode::BAD_REQUEST, "error-http-400").into_response();
    }
    let document_ids: HashSet<String> = request
        .document_ids
        .iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && value.len() <= 512)
        .collect();
    if request.document_ids.len() > 500 {
        return api_error(&locale, StatusCode::BAD_REQUEST, "error-http-400").into_response();
    }
    if prefix.is_none() && import_id.is_none() && document_ids.is_empty() {
        return api_error(&locale, StatusCode::BAD_REQUEST, "error-http-400").into_response();
    }

    let matched = {
        let mut conn = match state.conn.get() {
            Ok(conn) => conn,
            Err(error) => {
                return api_error_internal("kb cleanup pool", error).into_response();
            }
        };
        let rows: Vec<KbRow> = match diesel::sql_query(format!(
            "SELECT id, file_path, metadata FROM kb_documents \
             WHERE bot_id = $1 AND collection_name = $2 \
             ORDER BY updated_at ASC LIMIT {MAX_KB_ROWS}"
        ))
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Text, _>(LEGACY_IMPORT_COLLECTION)
        .load(&mut conn)
        {
            Ok(rows) => rows,
            Err(error) => {
                return api_error_internal("kb cleanup load", error).into_response();
            }
        };
        let matched: Vec<KbRow> = rows
            .into_iter()
            .filter(|row| {
                if let Some(prefix) = &prefix {
                    if !row.file_path.starts_with(prefix.as_str()) {
                        return false;
                    }
                }
                if let Some(import_id) = &import_id {
                    let matches_import = row
                        .metadata
                        .as_ref()
                        .and_then(|metadata| metadata.get("import_id"))
                        .and_then(Value::as_str)
                        == Some(import_id.as_str());
                    if !matches_import {
                        return false;
                    }
                }
                if !document_ids.is_empty() {
                    let document_id =
                        metadata_document_id(row.metadata.as_ref(), &row.file_path);
                    let row_id = row.id.to_string();
                    if !document_ids.contains(&document_id)
                        && !document_ids.contains(&row_id)
                        && !document_ids.contains(&row.file_path)
                    {
                        return false;
                    }
                }
                true
            })
            .collect();

        for row in &matched {
            if let Err(error) = diesel::sql_query(
                "DELETE FROM kb_documents WHERE id = $1 AND bot_id = $2",
            )
            .bind::<diesel::sql_types::Uuid, _>(row.id)
            .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
            .execute(&mut conn)
            {
                return api_error_internal("kb cleanup delete", error).into_response();
            }
        }
        matched
    };

    let docs_state = state
        .extensions
        .get::<Arc<botdocs::state::DocState>>()
        .await
        .map(|stored| (*stored).clone());
    let mut deleted_ids = Vec::with_capacity(matched.len());
    let mut matched_paths = HashSet::with_capacity(matched.len());
    for row in &matched {
        let document_id = metadata_document_id(row.metadata.as_ref(), &row.file_path);
        if let Some(docs_state) = &docs_state {
            docs_state.remove_ingested_document(&document_id, &row.file_path);
        }
        matched_paths.insert(row.file_path.clone());
        deleted_ids.push(document_id);
    }

    let mut manifest = store::load_manifest(&state, &scope)
        .await
        .unwrap_or_else(|_| IngestManifest::empty());
    let before = manifest.entries.len();
    manifest.entries.retain(|path, entry| {
        !manifest_entry_matches(
            path,
            entry,
            prefix.as_deref(),
            import_id.as_deref(),
            &document_ids,
            &matched_paths,
        )
    });
    let manifest_removed = before.saturating_sub(manifest.entries.len());
    if manifest_removed > 0 {
        if let Err(error) = store::save_manifest(&state, &scope, &manifest).await {
            log::warn!("document KB cleanup could not save manifest: {error}");
        }
    }

    let deleted = deleted_ids.len();
    Json(json!({
        "success": true,
        "deleted": deleted,
        "document_ids": deleted_ids,
        "files": matched.iter().map(|row| row.file_path.clone()).collect::<Vec<_>>(),
        "manifest_entries_removed": manifest_removed,
        "message": format!("{deleted} KB row(s) deleted"),
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use botdocs::ingest::Destination;

    fn entry(
        document_id: &str,
        source_path: &str,
        import_id: &str,
        destination: Destination,
    ) -> IndexEntry {
        IndexEntry {
            source_path: source_path.to_string(),
            sha256: "sha".to_string(),
            version: 1,
            destination,
            document_id: document_id.to_string(),
            import_id: import_id.to_string(),
            applied_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn cleanup_document_id_prefers_metadata_and_falls_back_to_path() {
        let metadata = json!({"document_id": "ingest-faq"});
        assert_eq!(
            metadata_document_id(Some(&metadata), "legacy/FAQ.xlsx"),
            "ingest-faq"
        );
        assert_eq!(
            metadata_document_id(None, "legacy/FAQ.xlsx"),
            botdocs::ingest::document_id_for_path("legacy/FAQ.xlsx")
        );
    }

    #[test]
    fn cleanup_manifest_drops_non_kb_entries_under_prefix_and_keeps_siblings() {
        let kb = entry(
            "ingest-faq",
            "UAT4543V-N1/FAQ.xlsx",
            "run-1",
            Destination::Kb,
        );
        let blocked = entry(
            "ingest-secret",
            "UAT4543V-N1/credentials-uat4543V.md",
            "run-1",
            Destination::Vault,
        );
        let sibling = entry(
            "ingest-sibling",
            "UAT4543V-N10/FAQ.xlsx",
            "run-2",
            Destination::Kb,
        );
        let matched_paths = HashSet::from(["UAT4543V-N1/FAQ.xlsx".to_string()]);
        let empty_ids = HashSet::new();
        assert!(manifest_entry_matches(
            "UAT4543V-N1/FAQ.xlsx",
            &kb,
            Some("UAT4543V-N1/"),
            None,
            &empty_ids,
            &matched_paths,
        ));
        assert!(manifest_entry_matches(
            "UAT4543V-N1/credentials-uat4543V.md",
            &blocked,
            Some("UAT4543V-N1/"),
            None,
            &empty_ids,
            &matched_paths,
        ));
        assert!(!manifest_entry_matches(
            "UAT4543V-N10/FAQ.xlsx",
            &sibling,
            Some("UAT4543V-N1/"),
            None,
            &empty_ids,
            &matched_paths,
        ));
    }

    #[test]
    fn cleanup_manifest_matches_import_id_and_document_ids() {
        let archive = entry(
            "ingest-secret",
            "UAT4543V-N1/handbook-secret-uat4543V.docx",
            "run-secret",
            Destination::Archive,
        );
        let guide = entry(
            "ingest-guide",
            "UAT4543V-N1/guide.md",
            "run-guide",
            Destination::Kb,
        );
        let no_paths = HashSet::new();
        let empty_ids = HashSet::new();
        assert!(manifest_entry_matches(
            "UAT4543V-N1/handbook-secret-uat4543V.docx",
            &archive,
            None,
            Some("run-secret"),
            &empty_ids,
            &no_paths,
        ));
        assert!(!manifest_entry_matches(
            "UAT4543V-N1/guide.md",
            &guide,
            None,
            Some("run-secret"),
            &empty_ids,
            &no_paths,
        ));
        let ids = HashSet::from(["ingest-guide".to_string()]);
        assert!(manifest_entry_matches(
            "UAT4543V-N1/guide.md",
            &guide,
            None,
            None,
            &ids,
            &no_paths,
        ));
        assert!(!manifest_entry_matches(
            "UAT4543V-N1/handbook-secret-uat4543V.docx",
            &archive,
            None,
            None,
            &ids,
            &no_paths,
        ));
    }
}
