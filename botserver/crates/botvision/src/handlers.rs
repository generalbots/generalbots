use axum::extract::{Path, Json};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use rust_decimal::Decimal;
use std::collections::HashMap;
use uuid::Uuid;

use crate::db;
use crate::evidence::{self, ImageEvidence};
use crate::layout::{self, LayoutOcrEngine};
use crate::storage::ensure_schema_sync;

/// Verified JWTs and opaque desktop sessions must use the same workspace
/// for upload, history and layout polling. Never share an anonymous queue.
pub(super) fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    use botsecurity_core::tenant;
    let denied = || (StatusCode::FORBIDDEN, "Workspace required".to_owned());
    if let Some(branch) = tenant::branch_from_claims(headers) {
        return if branch.is_nil() { Err(denied()) } else { Ok(branch) };
    }
    if tenant::org_from_request(headers).is_none() {
        return Err(denied());
    }
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|_| {
        (StatusCode::SERVICE_UNAVAILABLE, "Workspace unavailable".to_owned())
    })?;
    tenant::branch_from_request(headers, &mut conn)
        .filter(|id| !id.is_nil())
        .ok_or_else(denied)
}

#[derive(serde::Deserialize)]
pub struct AnalysisRequest {
    pub image_url: String,
    pub kind: String,
    pub parameters: Option<HashMap<String, String>>,
}

/// What the request recorded. `labels` and `confidence` stay in the wire shape
/// for old callers, but this endpoint never fills them with a fabricated answer:
/// `evidence` carries the facts that can be verified.
#[derive(serde::Serialize)]
pub struct AnalysisResult {
    pub id: Uuid,
    pub image_url: String,
    pub kind: String,
    pub status: String,
    pub labels: Vec<String>,
    pub confidence: String,
    pub parameters: Option<HashMap<String, String>>,
    pub evidence: Option<ImageEvidence>,
    /// Recognition engine that answered; `none` when the tab is not wired.
    pub engine: String,
    /// Machine code the UI maps to a localized explanation.
    pub capability: String,
    /// OCR text when the BotModels OCR engine completed this run.
    pub text: Option<String>,
    /// Word-level review units (#4000); empty when the engine returned none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<layout::ReviewWord>,
    pub created_at: chrono::DateTime<Utc>,
}

/// Accepted analysis modes. Object/damage/plate runs are recorded with an
/// explicit unsupported outcome; rejecting unknown kinds keeps the history
/// from filling with meaningless records.
fn normalize_kind(kind: &str) -> Option<&'static str> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "ocr" => Some("ocr"),
        "objects" => Some("objects"),
        "damage" => Some("damage"),
        "plates" => Some("plates"),
        "barcodes" => Some("barcodes"),
        "describe" => Some("describe"),
        "general" => Some("general"),
        _ => None,
    }
}

/// Maps the measured evidence to the recorded status and capability.
///
/// A readable image proves nothing about recognition, so it is recorded as
/// `unsupported`. A payload whose magic bytes are not an image is `rejected`.
fn outcome(evidence: &ImageEvidence) -> (&'static str, &'static str) {
    if evidence.is_image() {
        ("unsupported", "not_implemented")
    } else {
        ("rejected", "invalid_image")
    }
}

fn capability_for(status: &str) -> &'static str {
    match status {
        "unsupported" => "not_implemented",
        "rejected" => "invalid_image",
        "unavailable" => "service_unavailable",
        "failed" => "analysis_failed",
        "completed" => "recorded",
        _ => "none",
    }
}

pub async fn analyze_image(
    headers: HeaderMap,
    Json(req): Json<AnalysisRequest>,
) -> Result<Json<AnalysisResult>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let kind = normalize_kind(&req.kind).ok_or_else(|| {
        (StatusCode::BAD_REQUEST, "Unsupported analysis kind".to_string())
    })?;
    let (declared_mime, bytes) = evidence::decode_data_url(&req.image_url).map_err(|error| {
        log::warn!("vision analyze: upload refused: {error:?}");
        (StatusCode::BAD_REQUEST, error.message().to_string())
    })?;
    let evidence = evidence::inspect(&bytes, declared_mime.clone());
    let (initial_status, initial_capability) = outcome(&evidence);
    let mut status = initial_status;
    let mut capability = initial_capability;
    let mut engine_name = "none";
    let mut ocr_text = None;
    let mut ocr_words: Vec<layout::ReviewWord> = Vec::new();
    if kind == "ocr" && evidence.is_image() {
        let filename = req
            .parameters
            .as_ref()
            .and_then(|parameters| parameters.get("filename"))
            .cloned()
            .unwrap_or_else(|| "image".to_string());
        let language = req
            .parameters
            .as_ref()
            .and_then(|parameters| parameters.get("lang"))
            .cloned();
        let mime_type = evidence
            .detected_mime
            .clone()
            .or(declared_mime)
            .unwrap_or_else(|| "image/png".to_string());
        let source = layout::LayoutSource::new(bytes.clone(), filename, mime_type);
        let options = layout::ParseOptions {
            ocr: true,
            language,
            max_pages: 1,
            tables: false,
            formulas: false,
        };
        match layout::ReqwestOcrEngine::from_stack() {
            Some(engine) if engine.is_configured() => {
                match layout::parse_document(&source, &options, &engine, None).await {
                    Ok(document) if !document.searchable_text.trim().is_empty() => {
                        ocr_text = Some(document.searchable_text);
                        ocr_words = document
                            .pages
                            .iter()
                            .flat_map(|page| page.words.iter().cloned())
                            .collect();
                        status = "completed";
                        capability = "recorded";
                        engine_name = "botmodels";
                    }
                    Ok(_) => {
                        status = "unavailable";
                        capability = "service_unavailable";
                    }
                    Err(error) => {
                        log::warn!("vision OCR: layout parse failed: {error}");
                        status = "failed";
                        capability = "analysis_failed";
                    }
                }
            }
            _ => {
                status = "unavailable";
                capability = "service_unavailable";
            }
        }
    }
    let mut evidence_json = serde_json::to_value(&evidence).unwrap_or_else(|error| {
        log::warn!("vision analyze: evidence could not be serialized: {error}");
        serde_json::Value::Null
    });
    if let (Some(text), Some(object)) = (ocr_text.as_ref(), evidence_json.as_object_mut()) {
        object.insert("ocr_text".to_string(), serde_json::Value::String(text.clone()));
    }
    // #4000 — persist the word boxes/scores with the evidence so reopening the
    // run restores the review queue; the reviewer's edits stay on the client.
    if let Some(object) = evidence_json.as_object_mut() {
        if !ocr_words.is_empty() {
            if let Ok(words) = serde_json::to_value(&ocr_words) {
                object.insert("ocr_words".to_string(), words);
            }
        }
    }

    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
            &error,
            "botvision::analysis::pool",
            StatusCode::INTERNAL_SERVER_ERROR,
        )
    })?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    let params_json = req
        .parameters
        .as_ref()
        .map(|p| {
            serde_json::to_value(p).unwrap_or_else(|e| {
                log::warn!("failed to serialize analysis parameters: {e}");
                serde_json::Value::Null
            })
        })
        .unwrap_or(serde_json::Value::Null);
    let labels = serde_json::json!([]);
    // No image-recognition model is wired into this endpoint, so the honest
    // confidence is zero; the evidence above is what a reviewer can check.
    let confidence = Decimal::new(0, 2);
    diesel::sql_query(
        "INSERT INTO vision_analysis (id, image_url, kind, status, labels, confidence, parameters, evidence, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&req.image_url)
    .bind::<diesel::sql_types::Text, _>(kind)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Jsonb, _>(labels)
    .bind::<diesel::sql_types::Numeric, _>(confidence)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Jsonb>, _>(params_json)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Jsonb>, _>(evidence_json)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(AnalysisResult {
        id,
        image_url: req.image_url,
        kind: kind.to_string(),
        status: status.to_string(),
        labels: Vec::new(),
        confidence: confidence.to_string(),
        parameters: req.parameters,
        evidence: Some(evidence),
        engine: engine_name.to_string(),
        capability: capability.to_string(),
        text: ocr_text,
        words: ocr_words,
        created_at: now,
    }))
}

pub async fn list_history(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
            &error,
            "botvision::history::pool",
            StatusCode::INTERNAL_SERVER_ERROR,
        )
    })?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        labels: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Numeric)]
        confidence: Decimal,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)]
        parameters: Option<serde_json::Value>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)]
        evidence: Option<serde_json::Value>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, kind, status, labels, confidence, parameters, evidence, created_at
         FROM vision_analysis WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            let text = r
                .evidence
                .as_ref()
                .and_then(|evidence| evidence.get("ocr_text"))
                .and_then(|text| text.as_str());
            serde_json::json!({
                "id": r.id, "kind": r.kind, "status": r.status,
                "labels": r.labels, "confidence": r.confidence.to_string(),
                "parameters": r.parameters, "evidence": r.evidence,
                "engine": if text.is_some() { "botmodels" } else { "none" },
                "capability": capability_for(&r.status), "text": text,
                "words": r.evidence.as_ref().and_then(|evidence| evidence.get("ocr_words")),
                "created_at": r.created_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({"items": items})))
}

/// Returns the original only after a reviewer explicitly opens one history
/// row. The list endpoint deliberately stays metadata-only so old scans do
/// not transfer their data URLs on every mount or refresh.
pub async fn get_history_item(
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
            &error,
            "botvision::history_detail::pool",
            StatusCode::INTERNAL_SERVER_ERROR,
        )
    })?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] image_url: String,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)] labels: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Numeric)] confidence: Decimal,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)] parameters: Option<serde_json::Value>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)] evidence: Option<serde_json::Value>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let row: Row = diesel::sql_query(
        "SELECT id, image_url, kind, status, labels, confidence, parameters, evidence, created_at
         FROM vision_analysis WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .map_err(|error| {
        if let diesel::result::Error::NotFound = error {
            (StatusCode::NOT_FOUND, "Vision run not found".to_string())
        } else {
            db::map_diesel_err(error)
        }
    })?;
    let text = row.evidence.as_ref().and_then(|value| value.get("ocr_text")).and_then(|value| value.as_str());
    Ok(Json(serde_json::json!({
        "id": row.id, "image_url": row.image_url, "kind": row.kind, "status": row.status,
        "labels": row.labels, "confidence": row.confidence.to_string(), "parameters": row.parameters,
        "evidence": row.evidence, "engine": if text.is_some() { "botmodels" } else { "none" },
        "capability": capability_for(&row.status), "text": text,
        "words": row.evidence.as_ref().and_then(|evidence| evidence.get("ocr_words")),
        "created_at": row.created_at,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymous_callers_cannot_share_a_nil_branch() {
        assert!(matches!(resolve_branch(&HeaderMap::new()), Err((StatusCode::FORBIDDEN, _))));
    }

    #[test]
    fn analysis_request_deserializes_with_and_without_parameters() {
        let minimal: AnalysisRequest = serde_json::from_str(
            r#"{"image_url":"data:image/png;base64,iVBORw0KGgo=","kind":"general"}"#,
        )
        .expect("minimal request");
        assert!(minimal.parameters.is_none());

        let full: AnalysisRequest = serde_json::from_str(
            r#"{"image_url":"data:image/png;base64,iVBORw0KGgo=","kind":"ocr","parameters":{"lang":"pt"}}"#,
        )
        .expect("full request");
        assert_eq!(full.parameters.expect("parameters")["lang"], "pt");
    }

    #[test]
    fn a_readable_image_is_unsupported_never_completed() {
        let evidence = crate::evidence::inspect(
            &[
                0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D',
                b'R', 0, 0, 0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0, 0, 0, 0, 0,
            ],
            Some("image/png".to_string()),
        );
        assert_eq!(outcome(&evidence), ("unsupported", "not_implemented"));
    }

    #[test]
    fn a_payload_without_image_magic_is_rejected() {
        let evidence = crate::evidence::inspect(b"plain text", Some("image/png".to_string()));
        assert_eq!(outcome(&evidence), ("rejected", "invalid_image"));
    }

    #[test]
    fn history_capabilities_follow_the_recorded_status() {
        assert_eq!(capability_for("unsupported"), "not_implemented");
        assert_eq!(capability_for("rejected"), "invalid_image");
        assert_eq!(capability_for("unavailable"), "service_unavailable");
    }

    #[test]
    fn analysis_kinds_are_validated_and_normalized() {
        assert_eq!(normalize_kind(" OCR "), Some("ocr"));
        assert_eq!(normalize_kind("objects"), Some("objects"));
        assert_eq!(normalize_kind("damage"), Some("damage"));
        assert_eq!(normalize_kind("plates"), Some("plates"));
        assert_eq!(normalize_kind("unknown"), None);
        assert_eq!(normalize_kind(""), None);
    }

    #[test]
    fn the_router_exposes_the_vision_surface() {
        let _router: axum::Router<()> = crate::routes::configure();
    }
}
