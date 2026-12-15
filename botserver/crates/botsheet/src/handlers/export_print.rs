//! #3718 — hosted print preview for Sheets (split from export_import.rs).

use crate::auth::{resolve_user_id, resolve_user_name, SheetUser};
use crate::export::export_to_pdf_data_with;
use crate::handlers::admission::{admit, sheet_payload_bytes};
use crate::state::SheetState;
use crate::types::ExportRequest;
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::Html,
    Json,
};
use base64::Engine;
use botcore::WorkClass;
use std::sync::Arc;

/// Print preview as an HTML modal with the PDF embedded as a data URL: the
/// export endpoint streams bytes, which htmx cannot render into a modal.
pub async fn handle_print_preview(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ExportRequest>,
) -> Result<Html<String>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = crate::auth::resolve_user_name(user.as_deref())?;
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.id)
        .await
        .map_err(|error| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": error })),
            )
        })?;
    // #3197 — a print preview renders the whole workbook, so it is an export:
    // the same classification, watermark and audit rules apply.
    let sheet_id = session.sheet.read().await.id.clone();
    if let Some(error) = crate::handlers::policy::deny_export(&sheet_id, &req.format) {
        return Err(error);
    }
    // #3718 — the print preview is a hosted derived artifact, not a download.
    // It carries the label and watermark but does not create a durable copy.
    let metadata = crate::handlers::policy::artifact_metadata(
        &sheet_id,
        botsecurity_core::artifact_classification::ArtifactKind::Pdf,
    )
    .map_err(super::artifact_refusal)?;
    if crate::handlers::policy::audits_exports(&sheet_id) {
        crate::handlers::policy::record_export(&sheet_id, &user_name, &req.format)?;
        crate::handlers::policy::persist_policy(&state, &user_id, &session).await?;
    }
    let sheet = session.sheet.read().await.clone();
    // #2530 — the print preview renders a full PDF; gate it like any export.
    let permit = admit(
        WorkClass::OfficeExport,
        sheet_payload_bytes(&sheet),
        Some(&user_id),
    )
    .await?;
    log::debug!(
        "sheet print preview admitted: class={}",
        permit.class().as_str()
    );
    let landscape = req
        .orientation
        .as_deref()
        .map(|value| value.eq_ignore_ascii_case("landscape") || value == "horizontal")
        .unwrap_or(false);
    // #3807 — the dialog sends a percentage; the writer takes a fraction.
    // Never forward the percentage itself (10 would become a 200% factor).
    let scale = crate::handlers::print_scale::from_request(req.scale.as_deref())?;
    let watermark = crate::handlers::policy::export_watermark(&sheet.id);
    let pdf = export_to_pdf_data_with(&sheet, landscape, scale, watermark.as_deref()).map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&error, "botsheet::handlers::export_import", None)})),
        )
    })?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&pdf);
    Ok(Html(format!(
        r##"<div class="ss-modal" id="print-preview-modal" data-classification="{level}" data-artifact="{artifact}" style="position:fixed;inset:0;background:rgba(0,0,0,.7);z-index:1000;display:flex;align-items:center;justify-content:center;"><div style="background:#1e293b;border:1px solid #334155;border-radius:8px;width:92%;max-width:1100px;height:88vh;display:flex;flex-direction:column;"><div style="display:flex;justify-content:space-between;align-items:center;padding:12px 16px;border-bottom:1px solid #334155;"><h3 style="margin:0;color:#f8fafc;font-size:15px;">Print preview</h3><button onclick="this.closest('.ss-modal').remove()" style="background:none;border:none;color:#94a3b8;font-size:20px;cursor:pointer;">×</button></div>{banner}<iframe title="Print preview" src="data:application/pdf;base64,{encoded}" style="flex:1;width:100%;border:0;border-radius:0 0 8px 8px;"></iframe></div></div>"##,
        level = metadata.classification.as_str(),
        artifact = metadata.artifact,
        banner = artifact_banner(&metadata),
        encoded = encoded,
    )))
}

/// Visible classifier strip for the hosted print preview. Values are escaped
/// because a tenant label is user-authored metadata.
fn artifact_banner(metadata: &botsecurity_core::artifact_classification::ArtifactMetadata) -> String {
    let label = escape_html(&metadata.label);
    let watermark = metadata
        .watermark
        .as_deref()
        .map(escape_html)
        .filter(|value| !value.is_empty())
        .map(|value| format!("<span style=\"color:#fbbf24;\">{value}</span>"))
        .unwrap_or_default();
    let downgrade = if metadata.downgraded {
        "<span style=\"color:#fbbf24;\">Labelled preview; apply the full watermark on export.</span>"
    } else {
        ""
    };
    format!(
        r#"<div role="status" aria-live="polite" style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;padding:8px 16px;background:#0f172a;color:#e2e8f0;font:600 12px/1.4 sans-serif;border-bottom:1px solid #334155;"><span style="border:1px solid #475569;border-radius:999px;padding:2px 8px;text-transform:uppercase;letter-spacing:.04em;">{label}</span>{downgrade}{watermark}</div>"#
    )
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
