//! Commercial record scope surface: list, count, search, export, bulk and
//! background job/event authorization all resolve through the shared typed
//! commercial context (#4225). Public storefront reads continue to use the
//! published offer projection, never this authenticated surface.

use super::*;

use botbilling::commercial::{
    local_installation_id, CommercialContext, CommercialOperation, CommercialRefusal,
    CommercialRefusalCode,
};
use crate::commercial_scope::{
    authorize_scoped_job_or_event, authorize_scoped_notification, bulk_archive_scoped_records,
    count_scoped_records, detail_scoped_record, export_scoped_records, list_scoped_record_ids,
    mutate_scoped_record, resolve_http_context, search_scoped_record_ids, ScopedRequest,
};
use super::saas_provider_db::{api_error, internal_error};

#[derive(Debug, Deserialize, Default)]
pub(crate) struct CommercialScopeQuery {
    pub installation_id: Option<Uuid>,
    pub provider_id: Option<Uuid>,
    pub customer_account_id: Option<Uuid>,
    pub customer_branch_id: Option<Uuid>,
    pub service_scope: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct BulkArchiveBody {
    pub record_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct JobEventBody {
    pub record_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub(crate) struct MutateRecordBody {
    pub status: String,
}

fn resolve(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    query: &CommercialScopeQuery,
    operation: CommercialOperation,
) -> Result<CommercialContext, (StatusCode, String)> {
    let request = ScopedRequest {
        installation_id: query.installation_id.unwrap_or_else(local_installation_id),
        target_provider_id: query.provider_id,
        target_customer_account_id: query.customer_account_id,
        target_customer_branch_id: query.customer_branch_id,
        target_service_scope: query.service_scope.as_deref(),
        operation,
    };
    resolve_http_context(conn, headers, &request).map_err(api_error)
}

fn require_record_type(raw: &str) -> Result<&str, (StatusCode, String)> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "subscription" | "quote" | "invoice" | "payment_mapping" | "xrm_link" => Ok(raw),
        _ => Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Unknown commercial record type.",
        ))),
    }
}

/// `GET /api/cloud/commercial/records/:record_type`
pub(crate) async fn list_commercial_records(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::List)?;
    let ids = list_scoped_record_ids(&mut conn, &ctx, record_type).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "customer_account_id": ctx.customer_account.as_ref().map(|a| a.id),
        "records": ids,
        "cache_key": ctx.cache_key("commercial_records", &format!("list:{record_type}")),
    })))
}

/// `GET /api/cloud/commercial/records/:record_type/count`
pub(crate) async fn count_commercial_records(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Count)?;
    let count = count_scoped_records(&mut conn, &ctx, record_type).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "count": count,
    })))
}

/// `GET /api/cloud/commercial/records/:record_type/search?q=...`
pub(crate) async fn search_commercial_records(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Search)?;
    let ids = search_scoped_record_ids(
        &mut conn,
        &ctx,
        record_type,
        query.q.as_deref().unwrap_or(""),
    )
    .map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "query": query.q.unwrap_or_default(),
        "records": ids,
    })))
}

/// `GET /api/cloud/commercial/records/:record_type/export`
pub(crate) async fn export_commercial_records(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Export)?;
    let rows = export_scoped_records(&mut conn, &ctx, record_type).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "customer_account_id": ctx.customer_account.as_ref().map(|a| a.id),
        "exported": rows.len(),
        "rows": rows,
    })))
}

/// `POST /api/cloud/commercial/records/:record_type/bulk-archive`
pub(crate) async fn bulk_archive_commercial_records(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
    Json(body): Json<BulkArchiveBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Bulk)?;
    let changed = bulk_archive_scoped_records(&mut conn, &ctx, record_type, &body.record_ids)
        .map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "requested": body.record_ids.len(),
        "changed": changed,
    })))
}


/// `GET /api/cloud/commercial/records/:record_type/detail/:record_id`
pub(crate) async fn get_commercial_record(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((record_type, record_id)): Path<(String, Uuid)>,
    Query(query): Query<CommercialScopeQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Detail)?;
    let record = detail_scoped_record(&mut conn, &ctx, record_type, record_id).map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "record": record,
    })))
}

/// `POST /api/cloud/commercial/records/:record_type/mutate/:record_id`
pub(crate) async fn mutate_commercial_record(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((record_type, record_id)): Path<(String, Uuid)>,
    Query(query): Query<CommercialScopeQuery>,
    Json(body): Json<MutateRecordBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?;
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Mutate)?;
    let changed = mutate_scoped_record(&mut conn, &ctx, record_type, record_id, &body.status)
        .map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "record_type": record_type,
        "record_id": record_id,
        "changed": changed,
    })))
}

/// `POST /api/cloud/commercial/records/:record_type/notifications`
pub(crate) async fn notify_commercial_record(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
    Json(body): Json<JobEventBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?.to_string();
    let ctx = resolve(&mut conn, &headers, &query, CommercialOperation::Event)?;
    let scoped = authorize_scoped_notification(&ctx, &record_type, body.record_id)
        .map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "status": "scoped",
        "channel": "notifications",
        "partition": scoped,
    })))
}

async fn job_or_event(
    service: Arc<SaasService>,
    headers: HeaderMap,
    record_type: String,
    query: CommercialScopeQuery,
    body: JobEventBody,
    operation: CommercialOperation,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    let record_type = require_record_type(&record_type)?.to_string();
    let ctx = resolve(&mut conn, &headers, &query, operation)?;
    let scoped =
        authorize_scoped_job_or_event(&ctx, operation, &record_type, body.record_id)
            .map_err(api_error)?;
    Ok(Json(serde_json::json!({
        "status": "scoped",
        "operation": operation,
        "partition": scoped,
    })))
}

/// `POST /api/cloud/commercial/records/:record_type/jobs`
pub(crate) async fn enqueue_commercial_job(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
    Json(body): Json<JobEventBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    job_or_event(
        service,
        headers,
        record_type,
        query,
        body,
        CommercialOperation::BackgroundJob,
    )
    .await
}

/// `POST /api/cloud/commercial/records/:record_type/events`
pub(crate) async fn publish_commercial_event(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(record_type): Path<String>,
    Query(query): Query<CommercialScopeQuery>,
    Json(body): Json<JobEventBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    job_or_event(
        service,
        headers,
        record_type,
        query,
        body,
        CommercialOperation::Event,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_record_type_is_rejected_before_scope_query() {
        assert!(require_record_type("invoice").is_ok());
        assert!(require_record_type("password_hash").is_err());
    }
}
