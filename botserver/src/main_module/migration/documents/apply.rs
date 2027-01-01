//! Idempotent, version-aware apply of a stored legacy document dry-run plan.

use std::sync::Arc;

use botcore::shared::state::AppState;
use botdocs::ingest::{DocumentPlanItem, IngestManifest, IndexEntry};
use chrono::{SecondsFormat, Utc};
use serde_json::json;

use super::super::scope::TenantScope;
use super::super::{api_error, api_error_internal, ApiError};
use super::artifacts;
use super::model::{DocumentApplyCounts, DocumentApplyItem, DocumentApplyVerification};
use super::store;

pub(super) async fn apply_report(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Result<serde_json::Value, ApiError> {
    let report = store::read_dry_run(state, scope, import_id)
        .await
        .map_err(|_| {
            api_error(
                &botcore::i18n::Locale::default(),
                axum::http::StatusCode::NOT_FOUND,
                "error-http-404",
            )
        })?;
    let mut manifest = store::load_manifest(state, scope)
        .await
        .unwrap_or_else(|_| IngestManifest::empty());
    let mut counts = DocumentApplyCounts {
        files: report.items.len(),
        applied: 0,
        updated: 0,
        skipped_unchanged: 0,
        skipped_duplicate: 0,
        blocked: 0,
        failed: 0,
        total_changes: 0,
        qa_entries: 0,
    };
    let mut items = Vec::with_capacity(report.items.len());
    let mut citations = Vec::new();

    for item in &report.items {
        let outcome = apply_item(state, scope, import_id, item, &mut manifest).await;
        let (status, version, reason, citation) = match outcome {
            Ok(result) => result,
            Err(reason) => {
                log::warn!(
                    "document apply failed for {}: {reason}",
                    item.metadata.source_path
                );
                ("failed".to_string(), item.version, Some(reason), String::new())
            }
        };
        if item.blocked_from_shared && status != "failed" {
            counts.blocked += 1;
        }
        match status.as_str() {
            "applied" => counts.applied += 1,
            "updated" => counts.updated += 1,
            "skipped_unchanged" => counts.skipped_unchanged += 1,
            "skipped_duplicate" => counts.skipped_duplicate += 1,
            "failed" => counts.failed += 1,
            _ => {}
        }
        if !citation.is_empty() {
            citations.push(citation.clone());
        }
        items.push(DocumentApplyItem {
            path: item.metadata.source_path.clone(),
            document_id: item.document_id.clone(),
            destination: item.destination.key().to_string(),
            status,
            version,
            blocked_from_shared: item.blocked_from_shared,
            citation,
            reason,
        });
    }
    counts.total_changes = counts.applied + counts.updated;
    counts.qa_entries = report
        .items
        .iter()
        .filter(|item| item.status != "skipped_unchanged")
        .map(|item| item.qa.len())
        .sum();

    if let Err(error) = store::save_manifest(state, scope, &manifest).await {
        log::warn!("document manifest save failed: {error}");
    }
    let verification = DocumentApplyVerification { counts, items };
    let verification_value = serde_json::to_value(&verification)
        .map_err(|error| api_error_internal("document verification json", error))?;
    let report_value = json!({
        "format": "gb-document-ingestion-report",
        "version": 1,
        "import_id": import_id,
        "phase": "verification",
        "generated_at": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        "source": &report.source,
        "prefix": &report.prefix,
        "counts_by_destination": &report.counts_by_destination,
        "counts": &report.counts,
        "redaction_audit": &report.audit,
        "dry_run": &report,
        "verification": verification_value,
        "citations": citations,
    });
    let report_key = store::save_report(state, scope, import_id, &report_value)
        .await
        .map_err(|error| api_error_internal("document report save", error))?;
    let audit_key = store::put_json(
        state,
        scope,
        &format!("reports/{import_id}-audit.json"),
        &json!({
            "import_id": import_id,
            "verified_at": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            "verification": &verification,
            "redaction_audit": &report.audit,
        }),
    )
    .await
    .map_err(|error| api_error_internal("document audit save", error))?;
    Ok(json!({
        "import_id": import_id,
        "phase": "verification",
        "verification": verification,
        "report_key": report_key,
        "audit_key": audit_key,
    }))
}

type ItemOutcome = (String, u64, Option<String>, String);

async fn apply_item(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    item: &DocumentPlanItem,
    manifest: &mut IngestManifest,
) -> Result<ItemOutcome, String> {
    let path = &item.metadata.source_path;
    if item.duplicate_of.is_some() || item.status == "duplicate" {
        if let Some(duplicate) = &item.duplicate_of {
            return Ok((
                "skipped_duplicate".to_string(),
                item.version,
                Some(format!("duplicate-of:{duplicate}")),
                format!("{} · v{}", path, item.version),
            ));
        }
    }
    if let Some(existing) = manifest.entries.get(path) {
        if existing.sha256 == item.metadata.sha256 {
            return Ok((
                "skipped_unchanged".to_string(),
                existing.version,
                None,
                artifacts::item_citation(item, existing.version),
            ));
        }
    }
    let (status, version) = match manifest.entries.get(path) {
        Some(existing) => ("updated".to_string(), existing.version.saturating_add(1)),
        None => ("applied".to_string(), 1),
    };
    artifacts::write_artifact(state, scope, item, version).await?;
    if item.blocked_from_shared {
        artifacts::block_kb_document(state, scope, item).await;
    } else {
        artifacts::index_kb(state, scope, import_id, item, &version.to_string()).await?;
    }
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    manifest.entries.insert(
        path.clone(),
        IndexEntry {
            source_path: path.clone(),
            sha256: item.metadata.sha256.clone(),
            version,
            destination: item.destination,
            document_id: item.document_id.clone(),
            import_id: import_id.to_string(),
            applied_at: now,
        },
    );
    store::save_manifest(state, scope, manifest).await?;
    Ok((status, version, None, artifacts::item_citation(item, version)))
}
