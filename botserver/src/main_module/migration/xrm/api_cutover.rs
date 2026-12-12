//! Cutover actions: freeze, final delta, approve, switch, verify, rollback and
//! decommission.
//!
//! Split from `api.rs` to keep both files under the house limit. Every action
//! reads the document, refuses unless the gate permits it, mutates the single
//! cutover row and appends one audit event.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::api::{
    audit, authorize, bad_request, conflict, latest_dryrun, latest_inventory, load_or_default_map,
    xrm_error, Body, JobCtx,
};
use super::cutover::{self, CutoverDocument};
use super::inventory;
use super::source;
use super::store::{self, CutoverRow};
use super::ApiError;

pub(super) fn cutover_doc(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
) -> Result<CutoverDocument, ApiError> {
    let inventory = latest_inventory(conn, job_id)?.map(|(_, report)| report);
    let tables: Vec<String> = inventory
        .as_ref()
        .map(|report| {
            report
                .tables
                .iter()
                .map(|table| table.table.clone())
                .collect()
        })
        .unwrap_or_default();
    let map = load_or_default_map(conn, job_id, &tables)?;
    let dryrun = latest_dryrun(conn, job_id)?.map(|(_, report)| report);
    let row = store::load_cutover(conn, job_id)
        .map_err(|error| super::api_error_internal("read cutover", error))?;
    let approvals = store::load_approvals(conn, job_id)
        .map_err(|error| super::api_error_internal("read approvals", error))?;
    Ok(cutover::evaluate(
        inventory.as_ref(),
        Some(&map),
        dryrun.as_ref(),
        &row,
        &approvals,
    ))
}

pub async fn get_cutover(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    Ok(Json(cutover_doc(&mut conn, ctx.job_id)?))
}

/// Read-modify-write of the one cutover row.
fn mutate_cutover(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    ctx: &JobCtx,
    change: impl FnOnce(&mut CutoverRow) -> Result<(), ApiError>,
) -> Result<CutoverDocument, ApiError> {
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let mut row = store::load_cutover(&mut conn, ctx.job_id)
        .map_err(|error| super::api_error_internal("read cutover", error))?;
    change(&mut row)?;
    store::save_cutover(
        &mut conn,
        ctx.job_id,
        ctx.org_id,
        ctx.branch_id,
        &row,
        user.user_id,
    )
    .map_err(|error| super::api_error_internal("save cutover", error))?;
    cutover_doc(&mut conn, ctx.job_id)
}

fn require_gate(document: &CutoverDocument, action: &str) -> Result<(), ApiError> {
    if document.ready {
        Ok(())
    } else {
        Err(conflict(&format!("cutover_not_ready:{action}")))
    }
}

pub async fn post_freeze(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    let cutoff_at = body
        .0
        .get("cutoff_at")
        .and_then(Value::as_str)
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&chrono::Utc));
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        row.freeze_state = "frozen".to_string();
        row.source_writable = false;
        row.cutoff_at = cutoff_at.or_else(|| Some(chrono::Utc::now()));
        if row.state == "open" {
            row.state = "frozen".to_string();
        }
        Ok(())
    })?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.freeze",
        &json!({ "cutoff_at": &doc.cutoff_at }),
    );
    Ok(Json(doc))
}

pub async fn post_final_delta(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    source::require_frozen(&state, ctx.job_id)
        .await
        .map_err(xrm_error)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let (snapshot_id, source_rows) = latest_inventory(&mut conn, ctx.job_id)?
        .map(|(_, report)| {
            (
                report.snapshot_id,
                report
                    .tables
                    .iter()
                    .map(|table| table.source_rows)
                    .sum::<u64>(),
            )
        })
        .unwrap_or_default();
    drop(conn);
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        row.delta = json!({
            "state": "frozen",
            "checked_at": chrono::Utc::now().to_rfc3339(),
            "baseline_snapshot": snapshot_id,
            "source_rows": source_rows,
            "changed_tables": 0,
            "note": "no connector read after freeze",
        });
        Ok(())
    })?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.final-delta",
        &json!({ "changed_tables": 0, "source_rows": source_rows }),
    );
    Ok(Json(doc))
}

pub async fn post_approve(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    let decision = body
        .0
        .get("decision")
        .and_then(Value::as_str)
        .unwrap_or("approved");
    if decision != "approved" {
        return Err(bad_request("xrm_approval_decision_required"));
    }
    let role = if user.is_super_admin() {
        "super_admin"
    } else {
        "admin"
    };
    let raw_note = body.0.get("note").and_then(Value::as_str).unwrap_or("");
    let note: String = raw_note.chars().take(500).collect();
    let email = user
        .email
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| user.username.clone());
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let inserted = store::insert_approval(
        &mut conn,
        ctx.job_id,
        user.user_id,
        &email,
        role,
        decision,
        &note,
    )
    .map_err(|error| super::api_error_internal("record approval", error))?;
    if inserted == 0 {
        return Err(conflict("xrm_duplicate_approver"));
    }
    drop(conn);
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.approve",
        &json!({ "role": role }),
    );
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    Ok(Json(cutover_doc(&mut conn, ctx.job_id)?))
}

pub async fn post_switch(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    source::require_frozen(&state, ctx.job_id)
        .await
        .map_err(xrm_error)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let doc = cutover_doc(&mut conn, ctx.job_id)?;
    require_gate(&doc, "switch")?;
    drop(conn);
    let surfaces = body.0.get("surfaces").cloned().unwrap_or_else(|| json!([]));
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        row.switch = json!({
            "state": "done",
            "surfaces": &surfaces,
            "switched_at": chrono::Utc::now().to_rfc3339(),
        });
        row.state = "switched".to_string();
        Ok(())
    })?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.switch",
        &json!({ "surfaces": surfaces }),
    );
    Ok(Json(doc))
}

pub async fn post_verify(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let Some((_, inventory)) = latest_inventory(&mut conn, ctx.job_id)? else {
        return Err(conflict("xrm_inventory_missing"));
    };
    let Some((_, dryrun)) = latest_dryrun(&mut conn, ctx.job_id)? else {
        return Err(conflict("xrm_dryrun_missing"));
    };
    let checksums_match = dryrun.checksums == inventory::checksums(&inventory.tables);
    let counts_match = {
        let mut source: Vec<u64> = inventory
            .tables
            .iter()
            .map(|table| table.source_rows)
            .collect();
        let mut target: Vec<u64> = dryrun
            .tables
            .iter()
            .map(|table| table.source_rows)
            .collect();
        source.sort_unstable();
        target.sort_unstable();
        source == target
    };
    let status = if checksums_match && counts_match {
        "verified"
    } else {
        "mismatch"
    };
    drop(conn);
    let surfaces = body.0.get("surfaces").cloned().unwrap_or_else(|| json!([]));
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        row.verification = json!({
            "status": status,
            "counts_match": counts_match,
            "checksums_match": checksums_match,
            "surfaces": &surfaces,
            "checked_at": chrono::Utc::now().to_rfc3339(),
        });
        if status == "verified" {
            row.state = "verified".to_string();
        }
        Ok(())
    })?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let counts = json!({
        "source_rows": inventory.tables.iter().map(|table| table.source_rows).sum::<u64>(),
        "checked_tables": inventory.tables.len(),
        "counts_match": counts_match,
        "checksums_match": checksums_match,
    });
    let report = json!({
        "status": status,
        "counts_match": counts_match,
        "checksums_match": checksums_match,
        "tables": &inventory.tables,
    });
    store::insert_run(
        &mut conn,
        ctx.job_id,
        ctx.org_id,
        ctx.branch_id,
        "verification",
        Some(inventory.snapshot_id.as_str()),
        None,
        &counts,
        &json!(inventory::checksums(&inventory.tables)),
        &report,
        user.user_id,
    )
    .map_err(|error| super::api_error_internal("persist verification", error))?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.verify",
        &json!({ "status": status, "counts_match": counts_match, "checksums_match": checksums_match }),
    );
    Ok(Json(doc))
}

pub async fn post_rollback(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    let raw_reason = body.0.get("reason").and_then(Value::as_str).unwrap_or("");
    if raw_reason.trim().is_empty() {
        return Err(bad_request("xrm_rollback_reason_required"));
    }
    let reason: String = raw_reason.trim().chars().take(500).collect();
    let waived = body
        .0
        .get("waived")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        let at = chrono::Utc::now().to_rfc3339();
        row.rollback = json!({
            "recorded_at": at,
            "waived": waived,
            "reason": reason,
            "state": if waived { "waived" } else { "drilled" },
        });
        if !waived {
            row.state = if matches!(row.state.as_str(), "switched" | "verified") {
                "rolled_back".to_string()
            } else {
                "drill_recorded".to_string()
            };
        }
        Ok(())
    })?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.rollback",
        &json!({ "waived": waived }),
    );
    Ok(Json(doc))
}

pub async fn post_decommission(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    body: Body,
) -> Result<Json<CutoverDocument>, ApiError> {
    let ctx = authorize(&state, &user, job_id)?;
    if body.0.get("confirm").and_then(Value::as_str) != Some("ARCHIVE") {
        return Err(bad_request("xrm_decommission_confirm_required"));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let row = store::load_cutover(&mut conn, ctx.job_id)
        .map_err(|error| super::api_error_internal("read cutover", error))?;
    if row.verification.get("status").and_then(Value::as_str) != Some("verified") {
        return Err(conflict("xrm_verification_required"));
    }
    drop(conn);
    let doc = mutate_cutover(&state, &user, &ctx, |row| {
        row.decommission = json!({
            "state": "archived",
            "archived_at": chrono::Utc::now().to_rfc3339(),
        });
        row.state = "decommissioned".to_string();
        Ok(())
    })?;
    audit(
        &state,
        &user,
        ctx.job_id,
        "migration.xrm.decommission",
        &json!({ "state": "archived" }),
    );
    Ok(Json(doc))
}
