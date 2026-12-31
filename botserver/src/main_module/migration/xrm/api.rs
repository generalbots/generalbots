//! The `/api/migrations/:job_id/...` XRM surface.
//!
//! Every handler first authorizes the caller as an administrator of the job's
//! organization, then reads/writes through [`super::store`]. The handlers keep
//! no DSN and no row value: responses are counts, checksums, table names and
//! short reasons.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::dryrun::{self, DryRunReport};
use super::inventory::{self, InventoryReport};
use super::map::{MapEntry, MigrationMap};
use super::source::{XrmConnector, XrmError};
use super::store::{self, RunRecord};
use super::{api_error_internal, ApiError};
use crate::main_module::migration::TenantScope;

pub(super) type Body = Json<Value>;

#[derive(Debug, Default, serde::Deserialize)]
pub(super) struct XrmQuery {
    /// Deterministic 3-table fixture for UAT without a legacy database.
    fixture: Option<bool>,
}

fn connector_for<'a>(
    state: &'a Arc<AppState>,
    job_id: uuid::Uuid,
    query: &'a XrmQuery,
) -> impl std::future::Future<Output = Result<XrmConnector, XrmError>> + 'a {
    async move {
        if query.fixture.unwrap_or(false) {
            return Ok(XrmConnector::fixture());
        }
        XrmConnector::for_job(state, job_id).await
    }
}

fn denied() -> ApiError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "code": "error-permission-denied", "error": "error-permission-denied" })),
    )
}

pub(super) fn not_found() -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "code": "error-http-404", "error": "error-http-404" })),
    )
}

pub(super) fn conflict(code: &str) -> ApiError {
    (
        StatusCode::CONFLICT,
        Json(json!({ "code": code, "error": code })),
    )
}

pub(super) fn bad_request(code: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "code": code, "error": code })),
    )
}

pub(super) fn xrm_error(error: XrmError) -> ApiError {
    let status = match error {
        XrmError::JobNotFound => StatusCode::NOT_FOUND,
        XrmError::NoDsn | XrmError::Unavailable | XrmError::QueryFailed => {
            StatusCode::SERVICE_UNAVAILABLE
        }
        XrmError::SourceFrozen | XrmError::SourceNotFrozen => StatusCode::CONFLICT,
        XrmError::InvalidIdentifier => StatusCode::BAD_REQUEST,
    };
    (
        status,
        Json(json!({ "code": error.code(), "error": error.code() })),
    )
}

/// The tenant of a job, authorized for an administrator of that organization.
pub(super) struct JobCtx {
    pub(super) job_id: Uuid,
    pub(super) org_id: Uuid,
    pub(super) branch_id: Uuid,
}

pub(super) fn authorize(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    job_id: Uuid,
) -> Result<JobCtx, ApiError> {
    let denied = || {
        (
            StatusCode::FORBIDDEN,
            Json(json!({ "code": "error-permission-denied", "error": "error-permission-denied" })),
        )
    };
    let db_admin = crate::security::user_role::resolve_user_role(&state.conn, user.user_id)
        == crate::security::user_role::ROLE_ADMIN;
    let is_admin = user.is_admin() || user.is_super_admin() || db_admin;
    if user.user_id.is_nil() || !is_admin {
        return Err(denied());
    }
    let (org_id, branch_id, bot_id) = {
        let mut conn = state
            .conn
            .get()
            .map_err(|error| api_error_internal("migration xrm pool", error))?;
        store::job_scope(&mut conn, job_id)
            .map_err(|error| api_error_internal("migration xrm job", error))?
            .ok_or_else(not_found)?
    };
    // Mirror engine_routes::scope: the resolved bot proves tenant/scope
    // authority through TenantScope::resolve, and the job must belong to that
    // same org and branch. An admin's login organization may be the platform
    // org rather than the selected bot's org, so it must not reject a valid
    // scoped admin. Cross-tenant jobs still fail the org/branch comparison.
    let resolved = TenantScope::resolve(state, headers, bot_id)?;
    if resolved.user_id != user.user_id
        || resolved.org_id.is_nil()
        || resolved.branch_id.is_nil()
        || resolved.org_id != org_id
        || resolved.branch_id != branch_id
    {
        return Err(denied());
    }
    Ok(JobCtx {
        job_id,
        org_id,
        branch_id,
    })
}

pub(super) fn run_doc(run: &RunRecord) -> Value {
    json!({
        "run_id": run.id,
        "kind": &run.kind,
        "created_at": run.created_at,
        "snapshot_id": &run.snapshot_id,
        "map_version": run.map_version,
        "counts": &run.counts,
        "checksums": &run.checksums,
        "report": &run.report,
        "report_sha256": &run.report_sha256,
    })
}

pub(super) fn latest_inventory(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
) -> Result<Option<(RunRecord, InventoryReport)>, ApiError> {
    let Some(run) = store::latest_run(conn, job_id, "inventory")
        .map_err(|error| api_error_internal("read inventory run", error))?
    else {
        return Ok(None);
    };
    let report = serde_json::from_value::<InventoryReport>(run.report.clone())
        .map_err(|error| api_error_internal("decode inventory report", error))?;
    Ok(Some((run, report)))
}

pub(super) fn latest_dryrun(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
) -> Result<Option<(RunRecord, DryRunReport)>, ApiError> {
    let Some(run) = store::latest_run(conn, job_id, "dry-run")
        .map_err(|error| api_error_internal("read dry-run", error))?
    else {
        return Ok(None);
    };
    let report = serde_json::from_value::<DryRunReport>(run.report.clone())
        .map_err(|error| api_error_internal("decode dry-run report", error))?;
    Ok(Some((run, report)))
}

fn persist_run(
    state: &Arc<AppState>,
    ctx: &JobCtx,
    user: &AuthenticatedUser,
    kind: &str,
    snapshot_id: Option<&str>,
    map_version: Option<i32>,
    counts: &Value,
    checksums: &Value,
    report: &Value,
) -> Result<RunRecord, ApiError> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("migration run pool", error))?;
    store::insert_run(
        &mut conn,
        ctx.job_id,
        ctx.org_id,
        ctx.branch_id,
        kind,
        snapshot_id,
        map_version,
        counts,
        checksums,
        report,
        user.user_id,
    )
    .map_err(|error| api_error_internal("persist migration run", error))
}

pub(super) fn audit(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    job_id: Uuid,
    action: &str,
    details: &Value,
) {
    botsettings::audit_log::record_audit_event(botsettings::audit_log::AuditEvent {
        state,
        event_type: "migration.xrm",
        actor_id: user.user_id,
        action,
        target_type: Some("migration_job"),
        target_id: Some(job_id),
        success: true,
        details: Some(&details.to_string()),
    });
}

pub async fn get_inventory(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("xrm pool", error))?;
    match latest_inventory(&mut conn, ctx.job_id)? {
        Some((run, report)) => {
            let mut doc = run_doc(&run);
            doc["tables"] = json!(&report.tables);
            doc["totals"] = json!(&report.totals);
            Ok(Json(doc))
        }
        None => Ok(Json(json!({
            "run_id": null,
            "snapshot_id": null,
            "tables": [],
            "totals": null,
            "report": null,
            "report_sha256": null,
        }))),
    }
}

pub(super) async fn post_inventory(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<XrmQuery>,
    headers: HeaderMap,
    _body: Body,
) -> Result<Json<Value>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let connector = connector_for(&state, ctx.job_id, &query)
        .await
        .map_err(xrm_error)?;
    let report = inventory::build(&connector).await.map_err(xrm_error)?;
    let report_json = inventory::to_json(&report);
    let checksums = json!(inventory::checksums(&report.tables));
    let counts = json!(&report.totals);
    let run = persist_run(
        &state,
        &ctx,
        &user,
        "inventory",
        Some(report.snapshot_id.as_str()),
        None,
        &counts,
        &checksums,
        &report_json,
    )?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("xrm pool", error))?;
    store::save_inventory_items(&mut conn, ctx.job_id, &report.tables)
        .map_err(|error| api_error_internal("save inventory items", error))?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.inventory",
        &json!({ "snapshot_id": report.snapshot_id, "tables": report.totals.tables, "fixture": connector.is_fixture() }),
    );
    let mut doc = run_doc(&run);
    doc["tables"] = json!(&report.tables);
    doc["totals"] = json!(&report.totals);
    Ok(Json(doc))
}

pub(super) fn load_or_default_map(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
    tables: &[String],
) -> Result<MigrationMap, ApiError> {
    match store::load_map(conn, job_id)
        .map_err(|error| api_error_internal("read migration map", error))?
    {
        Some(map) => Ok(map),
        None => Ok(MigrationMap::default_for_tables(tables)),
    }
}

pub async fn get_map(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("xrm pool", error))?;
    let tables = latest_inventory(&mut conn, ctx.job_id)?
        .map(|(_, report)| {
            report
                .tables
                .into_iter()
                .map(|table| table.table)
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    let map = load_or_default_map(&mut conn, ctx.job_id, &tables)?;
    let unmatched = map.unmatched();
    Ok(Json(json!({
        "version": map.version,
        "saved_at": &map.saved_at,
        "entries": &map.entries,
        "unmatched": unmatched,
    })))
}

pub async fn put_map(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Value>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("xrm pool", error))?;
    let tables: Vec<String> = latest_inventory(&mut conn, ctx.job_id)?
        .map(|(_, report)| report.tables.into_iter().map(|table| table.table).collect())
        .unwrap_or_default();
    let mut map = load_or_default_map(&mut conn, ctx.job_id, &tables)?;

    if let Some(entries) = body.0.get("entries").and_then(Value::as_array) {
        for value in entries {
            let entry = serde_json::from_value::<MapEntry>(value.clone())
                .map_err(|_| bad_request("xrm_map_entry_invalid"))?;
            if !tables.is_empty() && !tables.iter().any(|table| *table == entry.table) {
                return Err(bad_request("xrm_map_unknown_table"));
            }
            validate_target(&entry.target)?;
            if let Some(existing) = map.entries.iter_mut().find(|row| row.table == entry.table) {
                *existing = entry;
            } else {
                map.entries.push(entry);
            }
        }
    }
    // The saved map always covers the current inventory; tables the operator
    // did not name keep their reviewed default (archived when unreviewed).
    for table in &tables {
        if map.entry(table).is_none() {
            map.entries.push(MapEntry::default_for(table));
        }
    }
    map.entries.sort_by(|a, b| a.table.cmp(&b.table));
    let saved = store::save_map(&mut conn, ctx.job_id, &map)
        .map_err(|error| api_error_internal("save migration map", error))?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.map",
        &json!({ "version": saved.version, "tables": saved.entries.len(), "unmatched": saved.unmatched() }),
    );
    let unmatched = saved.unmatched();
    Ok(Json(json!({
        "version": saved.version,
        "saved_at": &saved.saved_at,
        "entries": &saved.entries,
        "unmatched": unmatched,
    })))
}

fn validate_target(target: &str) -> Result<(), ApiError> {
    if target.is_empty() {
        return Ok(());
    }
    if target.len() > 128
        || target.contains("--")
        || target.chars().any(|c| matches!(c, ';' | '\'' | '"' | '\\'))
    {
        return Err(bad_request("xrm_target_invalid"));
    }
    Ok(())
}

pub(super) async fn post_dry_run(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<XrmQuery>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Value>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let connector = connector_for(&state, ctx.job_id, &query)
        .await
        .map_err(xrm_error)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("xrm pool", error))?;
    let Some((inv_run, inventory)) = latest_inventory(&mut conn, ctx.job_id)? else {
        return Err(conflict("xrm_inventory_missing"));
    };
    let tables: Vec<String> = inventory
        .tables
        .iter()
        .map(|table| table.table.clone())
        .collect();
    let map = load_or_default_map(&mut conn, ctx.job_id, &tables)?;
    let _requested_snapshot = body.0.get("snapshot_id").and_then(Value::as_str);
    let report = dryrun::build(&connector, &inventory, &map)
        .await
        .map_err(xrm_error)?;
    let report_json = dryrun::to_json(&report);
    let snapshot_id = inv_run
        .snapshot_id
        .clone()
        .unwrap_or_else(|| inventory.snapshot_id.clone());
    let run = persist_run(
        &state,
        &ctx,
        &user,
        "dry-run",
        Some(snapshot_id.as_str()),
        Some(map.version),
        &dryrun::counts_json(&report),
        &json!(&report.checksums),
        &report_json,
    )?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.dry-run",
        &json!({ "go": report.go, "rows": report.counts.rows, "rejects": report.counts.rejects }),
    );
    let mut doc = run_doc(&run);
    doc["status"] = json!(if report.go { "ready" } else { "blocked" });
    doc["go"] = json!(report.go);
    doc["tables"] = json!(&report.tables);
    doc["counts"] = json!(&report.counts);
    Ok(Json(doc))
}

pub async fn get_report(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(params): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let kind = params.get("kind").map(String::as_str).unwrap_or("dry-run");
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_internal("xrm pool", error))?;
    let run = store::latest_run(&mut conn, ctx.job_id, kind)
        .map_err(|error| api_error_internal("read migration report", error))?;
    if let Some(run) = run {
        return Ok(Json(run_doc(&run)));
    }
    // Compatibility: the pre-#3325 console asked for the job's single stored
    // report without a kind. Serve it instead of a 404 when it exists.
    if let Ok(Some(report)) =
        crate::main_module::migration::engine_store::MigrationStore::get_report(
            &mut conn,
            ctx.org_id,
            ctx.branch_id,
            ctx.job_id,
        )
    {
        return Ok(Json(json!({ "report": report })));
    }
    Err(not_found())
}
