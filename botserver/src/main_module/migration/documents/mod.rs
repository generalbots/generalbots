//! `#4543` — legacy document ingestion HTTP surface (dry-run, apply, resume,
//! report and Drive-prefix inventory) plus the shared mapping to KB/Docs/apps.

mod apply;
mod artifacts;
mod kb_cleanup;
mod model;
mod reindex;
mod routes;
mod store;

use std::sync::Arc;

use botcore::shared::state::AppState;
use serde_json::Value;

use super::scope::TenantScope;
use super::ApiError;

pub use model::{DocumentDryRunRequest, DocumentFileInput};
pub use reindex::reindex_persisted_kb_documents;
pub use routes::{import_single_document, is_legacy_document_path, router};

/// True when the import id belongs to a legacy document dry run, so the shared
/// `/api/migration/import/{id}/apply` and `/report` endpoints route to it.
pub async fn has_document_dry_run(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> bool {
    store::read_dry_run(state, scope, import_id).await.is_ok()
}

/// Apply a stored legacy document dry run through the existing import surface.
pub async fn apply_document_import(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Result<Value, ApiError> {
    apply::apply_report(state, scope, import_id).await
}

/// Verification report (or dry-run fallback) for the shared report endpoint.
pub async fn read_document_report(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Result<String, String> {
    if let Ok(value) = store::read_report(state, scope, import_id).await {
        return serde_json::to_string_pretty(&value).map_err(|error| error.to_string());
    }
    let report = store::read_dry_run(state, scope, import_id).await?;
    let value = serde_json::to_value(&report).map_err(|error| error.to_string())?;
    serde_json::to_string_pretty(&value).map_err(|error| error.to_string())
}
