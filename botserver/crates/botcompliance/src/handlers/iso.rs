//! ISO readiness endpoints: internal audits, management reviews, corrective
//! actions, role competence and handover checks.
//!
//! These routes are mounted under the existing `/api/compliance` family, so the
//! same authentication and branch scoping apply. Mutations are restricted to an
//! administrator (or the named auditor/chair) because an audit record is
//! evidence, not a user-editable note.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Extension, Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::iso::{
    self, assess_readiness, evaluate_competence, evaluate_handover, AuditStatus, InternalAudit,
    ManagementReview, ReviewInputs,
};
use crate::{ComplianceError, DbPool};
use botsecurity_auth::auth_api::types::AuthenticatedUser;

fn require_admin(user: &AuthenticatedUser) -> Result<(), ComplianceError> {
    if user.is_admin() || user.is_super_admin() {
        Ok(())
    } else {
        Err(ComplianceError::Forbidden(
            "Only an administrator may change ISO audit records".to_string(),
        ))
    }
}

fn require_actor_or_admin(user: &AuthenticatedUser, actor: Uuid) -> Result<(), ComplianceError> {
    if user.is_admin() || user.is_super_admin() || user.user_id == actor {
        Ok(())
    } else {
        Err(ComplianceError::Forbidden(
            "Only the named person or an administrator may complete this record".to_string(),
        ))
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateAuditRequest {
    pub title: String,
    pub scope: String,
    pub auditor_id: Uuid,
    pub auditee_owner_id: Uuid,
    pub planned_date: NaiveDate,
}

#[derive(Debug, Deserialize)]
pub struct CompleteAuditRequest {
    pub conclusion: String,
    pub performed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct CreateReviewRequest {
    pub planned_date: NaiveDate,
    pub chair_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct CompleteReviewRequest {
    pub inputs: ReviewInputs,
    pub decisions: Vec<String>,
    pub held_at: Option<DateTime<Utc>>,
}

pub async fn handle_list_audits(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Vec<InternalAudit>>, ComplianceError> {
    require_admin(&user)?;
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        iso::db::load_audits(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_create_audit(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateAuditRequest>,
) -> Result<Json<InternalAudit>, ComplianceError> {
    require_admin(&user)?;
    if request.title.trim().is_empty() || request.scope.trim().is_empty() {
        return Err(ComplianceError::Validation(
            "An internal audit needs a title and a scope".to_string(),
        ));
    }
    if request.auditor_id == request.auditee_owner_id {
        return Err(ComplianceError::Validation(
            "The auditor must not own the audited area".to_string(),
        ));
    }

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        let audit = InternalAudit::new(
            request.title,
            request.scope,
            request.auditor_id,
            request.auditee_owner_id,
            request.planned_date,
        );
        iso::db::store_audit(&mut conn, branch_id, &audit)?;
        Ok::<_, ComplianceError>(audit)
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_complete_audit(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Path(audit_id): Path<Uuid>,
    Json(request): Json<CompleteAuditRequest>,
) -> Result<Json<InternalAudit>, ComplianceError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);

        let audits = iso::db::load_audits(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let mut audit = audits
            .into_iter()
            .find(|audit| audit.id == audit_id)
            .ok_or_else(|| ComplianceError::NotFound("Internal audit not found".to_string()))?;

        require_actor_or_admin(&user, audit.auditor_id)?;
        if audit.status != AuditStatus::Planned && audit.status != AuditStatus::InProgress {
            return Err(ComplianceError::Validation(
                "Only a planned audit can be completed".to_string(),
            ));
        }

        let performed_at = request.performed_at.unwrap_or_else(Utc::now);
        audit
            .complete(performed_at, &request.conclusion)
            .map_err(|blockers| {
                ComplianceError::Validation(
                    blockers
                        .iter()
                        .map(|blocker| blocker.message())
                        .collect::<Vec<_>>()
                        .join("; "),
                )
            })?;

        iso::db::update_audit(&mut conn, branch_id, &audit)?;
        Ok::<_, ComplianceError>(audit)
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_list_reviews(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Vec<ManagementReview>>, ComplianceError> {
    require_admin(&user)?;
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        iso::db::load_reviews(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_create_review(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateReviewRequest>,
) -> Result<Json<ManagementReview>, ComplianceError> {
    require_admin(&user)?;

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);
        let review = ManagementReview::new(request.planned_date, Some(request.chair_id));
        iso::db::store_review(&mut conn, branch_id, &review)?;
        Ok::<_, ComplianceError>(review)
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_complete_review(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Path(review_id): Path<Uuid>,
    Json(request): Json<CompleteReviewRequest>,
) -> Result<Json<ManagementReview>, ComplianceError> {
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);

        let reviews = iso::db::load_reviews(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let mut review = reviews
            .into_iter()
            .find(|review| review.id == review_id)
            .ok_or_else(|| ComplianceError::NotFound("Management review not found".to_string()))?;

        if let Some(chair_id) = review.chair_id {
            require_actor_or_admin(&user, chair_id)?;
        } else {
            require_admin(&user)?;
        }

        let held_at = request.held_at.unwrap_or_else(Utc::now);
        review
            .complete(held_at, request.inputs, request.decisions)
            .map_err(|blockers| {
                ComplianceError::Validation(
                    blockers
                        .iter()
                        .map(|blocker| blocker.message())
                        .collect::<Vec<_>>()
                        .join("; "),
                )
            })?;

        iso::db::update_review(&mut conn, branch_id, &review)?;
        Ok::<_, ComplianceError>(review)
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_iso_readiness(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<iso::ReadinessReport>, ComplianceError> {
    require_admin(&user)?;
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);

        let audits = iso::db::load_audits(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let reviews = iso::db::load_reviews(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let actions = iso::db::load_actions(&mut conn, branch_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;

        Ok::<_, ComplianceError>(assess_readiness(
            &audits,
            &reviews,
            &actions,
            Utc::now().date_naive(),
        ))
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_user_competence(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Path(user_id): Path<Uuid>,
) -> Result<Json<iso::CompetenceReport>, ComplianceError> {
    if user.user_id != user_id && !user.is_admin() && !user.is_super_admin() {
        return Err(ComplianceError::Forbidden(
            "A user may only read their own competence record".to_string(),
        ));
    }

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);

        let roles = iso::db::load_user_roles(&mut conn, user_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let records = iso::db::load_training_records(&mut conn, branch_id, user_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;

        Ok::<_, ComplianceError>(evaluate_competence(user_id, &roles, &records, Utc::now()))
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}

pub async fn handle_handover_check(
    State(pool): State<Arc<DbPool>>,
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<iso::HandoverRequest>,
) -> Result<Json<iso::HandoverDecision>, ComplianceError> {
    let involved = user.user_id == request.from_user_id || user.user_id == request.to_user_id;
    if !involved && !user.is_admin() && !user.is_super_admin() {
        return Err(ComplianceError::Forbidden(
            "Only the two people involved or an administrator may check a handover".to_string(),
        ));
    }

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let branch_id = crate::branch_scope::resolve_branch(&headers, &pool);

        let registry = iso::db::load_role_registry(&mut conn)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;

        let outgoing_roles = iso::db::load_user_roles(&mut conn, request.from_user_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let outgoing_records =
            iso::db::load_training_records(&mut conn, branch_id, request.from_user_id)
                .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let outgoing = evaluate_competence(
            request.from_user_id,
            &outgoing_roles,
            &outgoing_records,
            Utc::now(),
        );

        let incoming_roles = iso::db::load_user_roles(&mut conn, request.to_user_id)
            .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let incoming_records =
            iso::db::load_training_records(&mut conn, branch_id, request.to_user_id)
                .map_err(|error| ComplianceError::Database(error.to_string()))?;
        let incoming = evaluate_competence(
            request.to_user_id,
            &incoming_roles,
            &incoming_records,
            Utc::now(),
        );

        Ok::<_, ComplianceError>(evaluate_handover(
            &registry,
            &request,
            &outgoing,
            &incoming,
        ))
    })
    .await
    .map_err(|error| ComplianceError::Internal(error.to_string()))??;

    Ok(Json(result))
}
