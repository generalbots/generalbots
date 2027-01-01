//! Cloud API for workspace migration planning, rehearsal, cutover, rollback
//! and audit export. All routes are org-scoped and verify workspace ownership.

use super::engine::WorkspaceMigrationJob;
use super::model::*;
use super::store;
use crate::api::authorize_org_scope;
use crate::SaasService;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botsecurity::botsecurity_core::canonical_identity::canonical_user_id;
use botsecurity::botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use uuid::Uuid;

pub(super) type ApiError = (StatusCode, Json<Value>);

fn error_response(status: StatusCode, code: &str, detail: &str) -> ApiError {
    (status, Json(json!({ "code": code, "error": code, "detail": detail })))
}

fn auth_error((status, detail): (StatusCode, String)) -> ApiError {
    let code = match status {
        StatusCode::FORBIDDEN => "forbidden",
        StatusCode::UNAUTHORIZED => "unauthorized",
        StatusCode::NOT_FOUND => "not_found",
        _ => "internal_error",
    };
    error_response(status, code, &detail)
}

fn internal(context: &str, detail: String) -> ApiError {
    tracing::error!("workspace migration {context}: {detail}");
    error_response(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", context)
}

fn refusal_response(refusal: MigrationRefusal) -> ApiError {
    let status = match &refusal {
        MigrationRefusal::Unauthorized | MigrationRefusal::DecommissionNotAuthorized => {
            StatusCode::FORBIDDEN
        }
        MigrationRefusal::NotFound => StatusCode::NOT_FOUND,
        MigrationRefusal::Malformed { .. }
        | MigrationRefusal::WindowInvalid { .. }
        | MigrationRefusal::StepInputChanged { .. } => StatusCode::BAD_REQUEST,
        _ => StatusCode::CONFLICT,
    };
    let code = refusal.code();
    let body = match serde_json::to_value(&refusal) {
        Ok(value) => value,
        Err(_) => json!({ "code": code }),
    };
    (status, Json(body))
}

struct VerifiedIdentity {
    actor: Uuid,
    email: Option<String>,
    roles: Vec<String>,
}

fn unauthorized() -> ApiError {
    error_response(StatusCode::UNAUTHORIZED, "unauthorized", "")
}

/// Only a signature-verified JWT subject may name the actor.
fn verified_identity(headers: &HeaderMap) -> Result<VerifiedIdentity, ApiError> {
    let token = bearer_token(headers).ok_or_else(unauthorized)?;
    let verified = verify_saas_jwt(token).map_err(|_| unauthorized())?;
    let actor = canonical_user_id(&verified.sub).ok_or_else(unauthorized)?;
    if actor.is_nil() {
        return Err(unauthorized());
    }
    Ok(VerifiedIdentity {
        actor,
        email: verified.email,
        roles: verified.roles,
    })
}

fn role_string(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
    org_id: Uuid,
    identity: &VerifiedIdentity,
    customer_owner_id: Option<Uuid>,
) -> String {
    let mut roles = identity.roles.clone();
    if customer_owner_id == Some(identity.actor) {
        roles.push("customer_owner".to_string());
    }
    let Ok(mut conn) = service.pool().get() else {
        return roles.join(",");
    };
    if crate::api::is_super_admin(headers, &mut conn).unwrap_or(false) {
        roles.push("platform_admin".to_string());
    }
    if let Ok(Some(role)) = store::membership_role(&mut conn, identity.actor, org_id) {
        roles.push(role);
    }
    roles.sort();
    roles.dedup();
    roles.join(",")
}

fn effective_role(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
    org_id: Uuid,
    identity: &VerifiedIdentity,
    job: &WorkspaceMigrationJob,
) -> String {
    role_string(
        service,
        headers,
        org_id,
        identity,
        Some(job.customer.customer_owner_id),
    )
}

fn authorize_workspace(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
    org_id: Uuid,
    workspace_id: Uuid,
) -> Result<Uuid, ApiError> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|error| internal("pool", format!("DB: {error}")))?;
    authorize_org_scope(headers, &mut conn, org_id).map_err(auth_error)?;
    store::workspace_branch_for_org(&mut conn, org_id, workspace_id)
        .map_err(|error| internal("workspace lookup", format!("{error}")))?
        .ok_or_else(|| error_response(StatusCode::NOT_FOUND, "workspace_not_found", ""))
}

#[derive(Debug, Deserialize)]
pub struct PlanMigrationBody {
    pub id: Option<Uuid>,
    pub source_seller_id: Uuid,
    pub destination: DestinationTarget,
    #[serde(default)]
    pub customer_owner_id: Option<Uuid>,
    pub options: ReviewOptions,
    pub window: Option<MigrationWindow>,
}

/// `POST /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations`
///
/// The inventory, exclusions and unsupported-data list are collected from the
/// real workspace tables on the server. Any caller-supplied inventory fields are
/// ignored by serde and can never be used to smuggle or omit workspace data.
pub async fn plan_migration(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<PlanMigrationBody>,
) -> Result<Json<Value>, ApiError> {
    let branch_id = authorize_workspace(&service, &headers, org_id, workspace_id)?;
    let identity = verified_identity(&headers)?;
    let caller_roles = role_string(&service, &headers, org_id, &identity, None);
    if !super::roles::is_elevated_role(&caller_roles) {
        return Err(error_response(StatusCode::FORBIDDEN, "forbidden", ""));
    }
    let source = SourceScope {
        org_id,
        branch_id,
        workspace_id,
        seller_id: body.source_seller_id,
    };
    let now = Utc::now();
    let collected = {
        let mut conn = service
            .pool()
            .get()
            .map_err(|error| internal("pool", format!("DB: {error}")))?;
        super::collector::collect_inventory(&mut conn, &source, now)
            .map_err(|error| internal("collect workspace inventory", error.to_string()))?
    };
    let customer_owner_id = body.customer_owner_id.unwrap_or(identity.actor);
    let customer = CustomerAuthorization {
        customer_owner_id,
        source_org_id: org_id,
        authorized: identity.actor == customer_owner_id,
    };
    let job = WorkspaceMigrationJob::plan_from_inventory(
        body.id.unwrap_or_else(Uuid::new_v4),
        source,
        body.destination,
        customer,
        body.options,
        body.window,
        collected.items,
        collected.exclusions,
        collected.unsupported,
        now,
    )
    .map_err(refusal_response)?;
    if !store::save_job(service.pool(), &job, None).map_err(|error| internal("save plan", error))? {
        return Err(error_response(StatusCode::CONFLICT, "migration_exists", "Reload the migration."));
    }
    Ok(Json(json!({ "job": &job, "review": &job.review })))
}

/// `GET /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations`
pub async fn list_migrations(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    let jobs = list_migration_jobs_for_request(&service, &headers, org_id, workspace_id)?;
    Ok(Json(json!({ "migrations": jobs })))
}

/// `GET /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id`
pub async fn get_migration(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id, job_id)): Path<(Uuid, Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    let branch_id = authorize_workspace(&service, &headers, org_id, workspace_id)?;
    let job = store::load_job(service.pool(), org_id, branch_id, workspace_id, job_id)
        .map_err(|error| internal("load job", error))?
        .ok_or_else(|| refusal_response(MigrationRefusal::NotFound))?;
    Ok(Json(json!({ "job": job })))
}

/// `GET /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/audit`
pub async fn migration_audit(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id, job_id)): Path<(Uuid, Uuid, Uuid)>,
) -> Result<Json<Value>, ApiError> {
    let branch_id = authorize_workspace(&service, &headers, org_id, workspace_id)?;
    let job = store::load_job(service.pool(), org_id, branch_id, workspace_id, job_id)
        .map_err(|error| internal("load job", error))?
        .ok_or_else(|| refusal_response(MigrationRefusal::NotFound))?;
    let mut events = store::load_audit_events(service.pool(), job_id)
        .map_err(|error| internal("load audit", error))?;
    if events.is_empty() {
        events = job.audit.clone();
    }
    Ok(Json(json!({
        "job_id": job_id,
        "generated_at": Utc::now(),
        "plan_revision": job.review.plan_revision,
        "manifest_sha256": job.manifest.sha256,
        "events": events,
    })))
}

#[derive(Debug, Deserialize)]
pub struct MigrationActionBody {
    pub action: String,
    #[serde(default)]
    pub approver_role: Option<String>,
    #[serde(default)]
    pub approval_kind: Option<ApprovalKind>,
    #[serde(default)]
    pub target_revision: Option<String>,
    #[serde(default)]
    pub decision: Option<ApprovalDecision>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub now: Option<DateTime<Utc>>,
    #[serde(default)]
    pub window: Option<MigrationWindow>,
    #[serde(default)]
    pub backup: Option<BackupRef>,
    #[serde(default)]
    pub restored_manifest_sha: Option<String>,
    #[serde(default)]
    pub destination_hashes: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub checks: Option<CutoverChecks>,
    #[serde(default)]
    pub routing_probe_ok: Option<bool>,
    #[serde(default)]
    pub write: Option<DestinationWrite>,
    #[serde(default)]
    pub comparison: Option<RollbackComparison>,
    #[serde(default)]
    pub access_verified: Option<bool>,
    #[serde(default)]
    pub authorized: Option<bool>,
    #[serde(default)]
    pub manifest: Option<InventoryManifest>,
}

fn action_result(
    result: Result<(), MigrationRefusal>,
) -> Result<(bool, Option<MigrationRefusal>), ApiError> {
    match result {
        Ok(()) => Ok((true, None)),
        Err(refusal @ MigrationRefusal::PlanChanged { .. }) => Ok((false, Some(refusal))),
        Err(refusal) => Err(refusal_response(refusal)),
    }
}

/// `POST /api/cloud/organizations/:org_id/workspaces/:ws_id/migrations/:job_id/action`
pub async fn migration_action(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, workspace_id, job_id)): Path<(Uuid, Uuid, Uuid)>,
    Json(body): Json<MigrationActionBody>,
) -> Result<Json<Value>, ApiError> {
    apply_migration_action(&service, &headers, org_id, workspace_id, job_id, body).map(Json)
}

pub(super) fn apply_migration_action(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
    org_id: Uuid,
    workspace_id: Uuid,
    job_id: Uuid,
    body: MigrationActionBody,
) -> Result<Value, ApiError> {
    let branch_id = authorize_workspace(service, headers, org_id, workspace_id)?;
    let mut job = store::load_job(service.pool(), org_id, branch_id, workspace_id, job_id)
        .map_err(|error| internal("load job", error))?
        .ok_or_else(|| refusal_response(MigrationRefusal::NotFound))?;
    let identity = verified_identity(headers)?;
    let before = serde_json::to_value(&job).map_err(|e| internal("encode job", e.to_string()))?;
    let actor = identity.actor;
    let role = effective_role(service, headers, org_id, &identity, &job);
    let now = Utc::now();
    let action = body.action.as_str();

    let result: Result<(), MigrationRefusal> = match action {
        "approve" => {
            let kind = body.approval_kind.unwrap_or(ApprovalKind::CustomerOwner);
            let revision = body.target_revision.clone().unwrap_or_else(|| match kind {
                ApprovalKind::Rollback | ApprovalKind::Decommission => job
                    .cutover_revision
                    .clone()
                    .unwrap_or_else(|| job.plan_revision().to_string()),
                _ => job.plan_revision().to_string(),
            });
            let decision = body.decision.unwrap_or(ApprovalDecision::Approved);
            let note = body.note.clone().unwrap_or_default();
            job.approve(kind, actor, &role, &revision, decision, &note, now)
        }
        "window" => match body.window.clone() {
            Some(window) => job.set_window(window, actor, now).map(|_| ()),
            None => Err(MigrationRefusal::WindowInvalid {
                reason: "window payload is required".to_string(),
            }),
        },
        "backup" => {
            let backup = super::transfer::create_server_backup(service.pool(), &job, now)
                .map_err(|error| {
                    if error.starts_with("snapshot_drift") {
                        refusal_response(MigrationRefusal::SnapshotDrift {
                            expected: job.manifest.sha256.clone(),
                            actual: "source changed since plan approval".to_string(),
                        })
                    } else {
                        internal("create server backup", error)
                    }
                })?;
            job.set_backup(backup, actor, now)
        }
        "rehearse" => {
            let restored = super::transfer::restore_backup_manifest_sha(service.pool(), &job)
                .map_err(|error| internal("restore backup manifest", error))?;
            match restored {
                Some(sha) => job.rehearse_restore(&sha, actor, now),
                None => Err(MigrationRefusal::InvalidState {
                    phase: job.phase,
                    action: "rehearse".to_string(),
                    reason: "no durable backup is available; run backup first".to_string(),
                }),
            }
        }
        "copy_snapshot" | "copy_delta" => {
            let step = if action == "copy_snapshot" {
                MigrationStep::CopySnapshot
            } else {
                MigrationStep::CopyDelta
            };
            if job.paused {
                Err(MigrationRefusal::Paused)
            } else if !matches!(
                job.phase,
                MigrationPhase::Rehearsed | MigrationPhase::ReadyForCutover
            ) {
                Err(MigrationRefusal::InvalidState {
                    phase: job.phase,
                    action: "copy".to_string(),
                    reason: "copy requires a successful restore rehearsal".to_string(),
                })
            } else {
                let (before, _plan) =
                    super::transfer::copy_manifest_to_destination(service.pool(), &job, now)
                        .map_err(|error| internal("copy to destination", error))?;
                job.apply_copy_step(step, &before, actor, now).map(|_| ())
            }
        }
        "verify" => match body.checks.clone() {
            Some(mut checks) => {
                checks.critical_counts = job.manifest.counts.clone();
                checks.content_hashes =
                    super::transfer::destination_hashes(service.pool(), &job)
                        .map_err(|error| internal("load destination copies", error))?;
                job.verify_final(checks, actor, now).map(|_| ())
            }
            None => Err(MigrationRefusal::Malformed {
                field: "checks".to_string(),
            }),
        },
        "freeze" => job.freeze_source(actor, now),
        "cutover" | "switch" => {
            job.switch_cutover(actor, body.target_revision.as_deref(), now)
        }
        "pause" => job.pause(actor, now),
        "resume" => job.resume(actor, now),
        "record_write" => match body.write.clone() {
            Some(write) => job.record_destination_write(write, actor, now),
            None => Err(MigrationRefusal::Malformed {
                field: "write".to_string(),
            }),
        },
        "rollback_before_writes" => {
            let probe = body.routing_probe_ok.unwrap_or(false);
            job.rollback_before_writes(actor, probe, now).map(|_| ())
        }
        "rollback_after_writes" => {
            let mut dispositions = BTreeMap::new();
            if let Some(comparison) = body.comparison.as_ref() {
                for conflict in &comparison.conflicts {
                    if let Some(disposition) = conflict.disposition {
                        dispositions.insert(conflict.key.clone(), disposition);
                    }
                }
            }
            let comparison = super::transfer::comparison_from_ledgers(
                service.pool(),
                &job,
                &dispositions,
                now,
            )
            .map_err(|error| internal("compare rollback ledgers", error))?;
            match super::transfer::verify_backup_matches(service.pool(), &job) {
                Ok(()) => job.rollback_after_writes(comparison, actor, now).map(|_| ()),
                Err(reason) => Err(MigrationRefusal::InvalidState {
                    phase: job.phase,
                    action: "rollback_after_writes".to_string(),
                    reason,
                }),
            }
        }
        "accept" => {
            let verified = body.access_verified.unwrap_or(false);
            job.accept_cutover(actor, &role, verified, now).map(|_| ())
        }
        "decommission" => {
            let authorized = body.authorized.unwrap_or(false);
            job.decommission_source(actor, &role, authorized, now)
        }
        "revise_manifest" => {
            let collected = {
                let mut conn = service
                    .pool()
                    .get()
                    .map_err(|error| internal("pool", format!("DB: {error}")))?;
                super::collector::collect_inventory(&mut conn, &job.source, now)
                    .map_err(|error| internal("collect source inventory", error.to_string()))?
            };
            let manifest = super::inventory::build_manifest(
                job.source.clone(),
                job.destination.org_id,
                job.destination.branch_id,
                job.destination.workspace_id,
                collected.items,
                collected.exclusions,
                collected.unsupported,
                now,
            )
            .map_err(refusal_response)?;
            job.revise_manifest(manifest, actor, now)
        }
        _ => {
            return Err(error_response(
                StatusCode::BAD_REQUEST,
                "unknown_action",
                action,
            ))
        }
    };
    if !store::save_job(service.pool(), &job, Some(&before))
        .map_err(|error| internal("save job", error))?
    {
        return Err(error_response(StatusCode::CONFLICT, "migration_changed", "Reload the migration."));
    }
    let (ok, deferred_refusal) = action_result(result)?;
    let email = identity.email.as_deref();
    if let Some(email) = email {
        tracing::info!("workspace migration {action} by {email} on job {job_id} ok={ok}");
    }
    if let Some(refusal) = deferred_refusal {
        return Ok(json!({
            "ok": false,
            "refusal": refusal,
            "job": job,
        }));
    }
    Ok(json!({ "ok": ok, "job": job }))
}

/// Loads a migration job after the same org/workspace authorization used by the
/// JSON API. The HTMX status fragment uses this shared entry point.
pub(super) fn load_migration_for_request(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
    org_id: Uuid,
    workspace_id: Uuid,
    job_id: Uuid,
) -> Result<WorkspaceMigrationJob, ApiError> {
    let branch_id = authorize_workspace(service, headers, org_id, workspace_id)?;
    store::load_job(service.pool(), org_id, branch_id, workspace_id, job_id)
        .map_err(|error| internal("load job", error))?
        .ok_or_else(|| refusal_response(MigrationRefusal::NotFound))
}

pub(super) fn list_migration_jobs_for_request(
    service: &Arc<SaasService>,
    headers: &HeaderMap,
    org_id: Uuid,
    workspace_id: Uuid,
) -> Result<Vec<Value>, ApiError> {
    let branch_id = authorize_workspace(service, headers, org_id, workspace_id)?;
    let ids = store::list_job_ids(service.pool(), org_id, branch_id, workspace_id)
        .map_err(|error| internal("list jobs", error))?;
    let mut jobs = Vec::new();
    for id in ids {
        if let Some(job) = store::load_job(service.pool(), org_id, branch_id, workspace_id, id)
            .map_err(|error| internal("load job", error))?
        {
            jobs.push(json!({
                "id": job.id,
                "phase": job.phase,
                "paused": job.paused,
                "plan_revision": job.review.plan_revision,
                "manifest_sha256": job.manifest.sha256,
                "active_writer": job.active_writer,
                "progress": job.progress(),
                "review": job.review,
            }));
        }
    }
    Ok(jobs)
}
