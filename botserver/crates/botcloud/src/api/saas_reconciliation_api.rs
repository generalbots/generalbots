//! Admin reconciliation report, review queue and per-installation feature
//! switch for #4225. Every route is platform-admin only.

use super::*;

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use crate::saas_ownership_admin::{
    load_ownership_summary, load_review_queue, redacted_report, resolve_review_item,
    set_feature_switch, upsert_legacy_owner_mapping,
};
use crate::saas_reconciliation::{LegacyOwnerMapping, MappingConfidence, ReconciliationCursor};
use crate::saas_reconciliation_store::run_reconciliation;
use super::saas_provider_db::{api_error, internal_error, record_provider_audit, require_platform_admin};

#[derive(Debug, Deserialize, Default)]
pub(crate) struct ReviewQueueQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct OwnerMappingInput {
    pub source_table: String,
    pub source_id: Uuid,
    pub approved_provider_id: Uuid,
    pub approved_customer_account_id: Uuid,
    pub reason: String,
    pub confidence: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct ReconciliationBody {
    pub dry_run: Option<bool>,
    pub limit: Option<i64>,
    pub after_source_table: Option<String>,
    pub after_source_id: Option<Uuid>,
    #[serde(default)]
    pub mappings: Vec<OwnerMappingInput>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ResolveQuarantineBody {
    pub status: String,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct FeatureSwitchBody {
    pub enabled: bool,
    pub expected_revision: i64,
    pub reason: String,
}

fn approved_mappings(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    installation_id: Uuid,
    inputs: &[OwnerMappingInput],
) -> Result<(), (StatusCode, String)> {
    let approved_by = crate::branch_scope::subject_from_headers(headers).ok_or_else(|| {
        api_error(CommercialRefusal::new(
            CommercialRefusalCode::Unauthenticated,
            "A verified superadmin subject is required to approve legacy mappings.",
        ))
    })?;
    for input in inputs {
        let confidence = match input.confidence.as_deref() {
            Some(raw) => MappingConfidence::parse(raw).ok_or_else(|| {
                api_error(CommercialRefusal::new(
                    CommercialRefusalCode::InvalidInput,
                    "Unknown owner mapping confidence.",
                ))
            })?,
            None => MappingConfidence::Verified,
        };
        let mapping = LegacyOwnerMapping {
            installation_id,
            source_table: input.source_table.trim().to_string(),
            source_id: input.source_id,
            approved_provider_id: input.approved_provider_id,
            approved_customer_account_id: input.approved_customer_account_id,
            approved_by,
            reason: input.reason.trim().to_string(),
            confidence,
            status: "approved".to_string(),
        };
        upsert_legacy_owner_mapping(conn, &mapping).map_err(api_error)?;
    }
    Ok(())
}

fn cursor_from_body(body: &ReconciliationBody) -> Option<ReconciliationCursor> {
    match (body.after_source_table.as_deref(), body.after_source_id) {
        (Some(table), Some(id)) if !table.trim().is_empty() => Some(ReconciliationCursor {
            last_source_table: table.trim().to_string(),
            last_source_id: id,
        }),
        _ => None,
    }
}

async fn run_with_body(
    service: Arc<SaasService>,
    headers: HeaderMap,
    installation_id: Uuid,
    body: ReconciliationBody,
    force_dry_run: bool,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    if !body.mappings.is_empty() {
        approved_mappings(&mut conn, &headers, installation_id, &body.mappings)?;
    }
    let dry_run = force_dry_run || body.dry_run.unwrap_or(true);
    let started_by = crate::branch_scope::subject_from_headers(&headers);
    let limit = body.limit.map(|value| value.clamp(1, 500) as usize);
    let cursor = cursor_from_body(&body);
    let (run_id, report) = run_reconciliation(
        &mut conn,
        installation_id,
        dry_run,
        started_by,
        cursor.as_ref(),
        limit,
    )
    .map_err(api_error)?;
    let mut payload = redacted_report(&report);
    if let Some(object) = payload.as_object_mut() {
        object.insert("run_id".to_string(), serde_json::json!(run_id));
    }
    if !dry_run {
        let details = serde_json::json!({
            "installation_id": installation_id,
            "run_id": run_id,
            "counts": report.counts,
            "done": report.done,
        });
        record_provider_audit(
            &service,
            &headers,
            None,
            "saas_reconciliation.apply",
            None,
            &details.to_string(),
        );
    }
    Ok(Json(payload))
}

/// `GET /api/cloud/admin/installations/:installation_id/ownership-summary`
pub(crate) async fn get_ownership_summary(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(installation_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let summary = load_ownership_summary(&mut conn, installation_id).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "read_only": true,
        "redacted": true,
        "summary": summary,
    })))
}

/// `POST /api/cloud/admin/installations/:installation_id/reconciliation/dry-run`
pub(crate) async fn reconciliation_dry_run(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(installation_id): Path<Uuid>,
    Json(body): Json<ReconciliationBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    run_with_body(service, headers, installation_id, body, true).await
}

/// `POST /api/cloud/admin/installations/:installation_id/reconciliation/apply`
pub(crate) async fn reconciliation_apply(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(installation_id): Path<Uuid>,
    Json(body): Json<ReconciliationBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut body = body;
    body.dry_run = Some(false);
    run_with_body(service, headers, installation_id, body, false).await
}

/// `GET /api/cloud/admin/installations/:installation_id/review-queue`
pub(crate) async fn get_review_queue(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(installation_id): Path<Uuid>,
    Query(query): Query<ReviewQueueQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let items = load_review_queue(&mut conn, installation_id, query.limit.unwrap_or(50))
        .map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "installation_id": installation_id,
        "permission": "platform_admin",
        "items": items,
    })))
}

/// `POST /api/cloud/admin/installations/:installation_id/reconciliation/quarantine/:quarantine_id/resolve`
pub(crate) async fn resolve_quarantine_item(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((installation_id, quarantine_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<ResolveQuarantineBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    resolve_review_item(
        &mut conn,
        installation_id,
        quarantine_id,
        &body.status,
        &body.reason,
    )
    .map_err(api_error)?;
    record_provider_audit(
        &service,
        &headers,
        None,
        "saas_reconciliation.quarantine_resolve",
        Some(quarantine_id),
        &serde_json::json!({ "status": body.status, "reason": body.reason }).to_string(),
    );
    let summary = load_ownership_summary(&mut conn, installation_id).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "status": "updated",
        "quarantine_id": quarantine_id,
        "summary": summary,
    })))
}

/// `GET /api/cloud/admin/installations/:installation_id/feature-switch`
pub(crate) async fn get_feature_switch(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(installation_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let summary = load_ownership_summary(&mut conn, installation_id).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "installation_id": installation_id,
        "multi_seller_enabled": summary.multi_seller_enabled,
        "revision": summary.revision,
        "summary": summary,
    })))
}

/// `PUT /api/cloud/admin/installations/:installation_id/feature-switch`
pub(crate) async fn put_feature_switch(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(installation_id): Path<Uuid>,
    Json(body): Json<FeatureSwitchBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let decision = set_feature_switch(
        &mut conn,
        installation_id,
        body.enabled,
        body.expected_revision,
        &body.reason,
    )
    .map_err(api_error)?;
    record_provider_audit(
        &service,
        &headers,
        None,
        if body.enabled {
            "saas_installation.multi_seller_enable"
        } else {
            "saas_installation.multi_seller_rollback"
        },
        None,
        &serde_json::json!({
            "installation_id": installation_id,
            "enabled": decision.enabled,
            "revision": decision.revision,
            "reason": body.reason,
        })
        .to_string(),
    );
    let summary = load_ownership_summary(&mut conn, installation_id).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "status": "updated",
        "decision": decision,
        "summary": summary,
    })))
}
