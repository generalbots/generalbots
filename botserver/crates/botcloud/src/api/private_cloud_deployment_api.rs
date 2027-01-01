use super::*;

use crate::private_cloud_deployment::{
    apply_deployment_transition, apply_validation_result, cleanup_authorized,
    DeploymentAction, DeploymentError, DeploymentState, ValidationChecks,
};
use crate::private_cloud_deployment_store::{
    get_deployment as load_deployment, insert_deployment,
    list_deployments as load_deployments, provision_after_gate, update_deployment,
};
use botbilling::private_cloud::{DeploymentMode, DeploymentOwnership};

#[derive(Debug, Deserialize)]
pub(crate) struct DeploymentTransitionBody {
    pub action: String,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub payment_received: Option<bool>,
    #[serde(default)]
    pub approved_by: Option<Uuid>,
    #[serde(default)]
    pub validation: Option<ValidationChecks>,
    #[serde(default)]
    pub owned_by_seller: Option<bool>,
    #[serde(default)]
    pub unused: Option<bool>,
    #[serde(default)]
    pub approval_granted: Option<bool>,
}

#[derive(diesel::QueryableByName)]
struct OrgBranchRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn org_branch_id(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
) -> Result<Uuid, (StatusCode, String)> {
    diesel::sql_query("SELECT id FROM branches WHERE org_id = $1 ORDER BY created_at ASC LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .get_result::<OrgBranchRow>(conn)
        .map(|row| row.id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Branch lookup: {e}")))
}

pub(crate) fn map_deployment_error(err: DeploymentError) -> (StatusCode, String) {
    let status = match &err {
        DeploymentError::Validation(_)
        | DeploymentError::UnknownState(_)
        | DeploymentError::UnknownAction(_)
        | DeploymentError::CustomerManagedDoesNotProvisionInfrastructure => {
            StatusCode::BAD_REQUEST
        }
        DeploymentError::InvalidTransition { .. }
        | DeploymentError::CleanupRefused(_)
        | DeploymentError::ExternalResourceMismatch { .. }
        | DeploymentError::ExternalResourceMissing(_) => StatusCode::CONFLICT,
        DeploymentError::PaymentOrApprovalGateRequired => StatusCode::PAYMENT_REQUIRED,
        DeploymentError::ValidationFailed(_) => StatusCode::UNPROCESSABLE_ENTITY,
        DeploymentError::ProvisioningFailed(_) => StatusCode::BAD_GATEWAY,
        DeploymentError::NotFound => StatusCode::NOT_FOUND,
        DeploymentError::Db(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, err.to_string())
}

/// `POST /api/cloud/organizations/{org_id}/private-cloud/deployments`
pub(crate) async fn create_deployment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(org_id): Path<Uuid>,
    Json(body): Json<crate::private_cloud_deployment::CreateDeploymentRequest>,
) -> Result<(StatusCode, Json<crate::private_cloud_deployment::PrivateCloudDeployment>), (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    let branch_id = org_branch_id(&mut conn, org_id)?;

    if let Some(workspace_id) = body.workspace_id {
        use crate::schema_ext::cloud_workspaces::dsl as cw;
        let owned: i64 = cw::cloud_workspaces
            .filter(cw::id.eq(workspace_id))
            .filter(cw::branch_id.eq(branch_id))
            .count()
            .get_result(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Workspace lookup: {e}")))?;
        if owned == 0 {
            return Err((
                StatusCode::BAD_REQUEST,
                "Workspace does not belong to this organization".to_string(),
            ));
        }
    }
    drop(conn);

    if let Some(quote_request_id) = body.quote_request_id {
        let quote = crate::quote_request::get_quote_request(service.pool(), org_id, quote_request_id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    "Quote request does not belong to this organization".to_string(),
                )
            })?;
        let status = crate::quote_request::QuoteRequestStatus::parse(&quote.status).ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Unknown quote request status `{}`", quote.status),
            )
        })?;
        if status.is_terminal() {
            return Err((
                StatusCode::CONFLICT,
                "A closed or withdrawn quote request cannot become a deployment".to_string(),
            ));
        }
        if quote.branch_id != branch_id
            || !quote
                .offer_id
                .trim()
                .eq_ignore_ascii_case(body.offer_id.trim())
            || !quote.deployment_mode.eq_ignore_ascii_case(body.deployment_mode.as_str())
        {
            return Err((
                StatusCode::CONFLICT,
                "Quote request does not match this deployment's organization, offer or deployment mode"
                    .to_string(),
            ));
        }
    }

    let catalog = botbilling::private_cloud::default_private_cloud_catalog();
    let authorized = vec![
        "customer".to_string(),
        org_id.to_string(),
        branch_id.to_string(),
    ];
    let validated = catalog
        .validate_configured_order(&body.to_order_request(), &authorized)
        .map_err(|e| map_deployment_error(DeploymentError::Validation(e)))?;
    let deployment = crate::private_cloud_deployment::build_deployment(
        Uuid::new_v4(),
        org_id,
        branch_id,
        &body,
        validated,
        chrono::Utc::now(),
    );
    insert_deployment(service.pool(), &deployment).map_err(map_deployment_error)?;
    Ok((StatusCode::CREATED, Json(deployment)))
}

/// `GET /api/cloud/organizations/{org_id}/private-cloud/deployments`
pub(crate) async fn list_deployments(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    drop(conn);
    let rows = load_deployments(service.pool(), org_id).map_err(map_deployment_error)?;
    Ok(Json(serde_json::json!({ "deployments": rows })))
}

/// `GET /api/cloud/organizations/{org_id}/private-cloud/deployments/{deployment_id}`
pub(crate) async fn get_deployment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, deployment_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<crate::private_cloud_deployment::PrivateCloudDeployment>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    drop(conn);
    load_deployment(service.pool(), org_id, deployment_id)
        .map_err(map_deployment_error)?
        .map(Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Deployment not found".to_string()))
}

/// `POST /api/cloud/organizations/{org_id}/private-cloud/deployments/{deployment_id}/transition`
pub(crate) async fn transition_deployment(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, deployment_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<DeploymentTransitionBody>,
) -> Result<Json<crate::private_cloud_deployment::PrivateCloudDeployment>, (StatusCode, String)> {
    let action = DeploymentAction::parse(&body.action).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Unknown deployment action `{}`", body.action),
        )
    })?;
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    drop(conn);

    let mut deployment = load_deployment(service.pool(), org_id, deployment_id)
        .map_err(map_deployment_error)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Deployment not found".to_string()))?;
    let authenticated_actor = super::saas_provider_db::actor_email(&headers);
    let actor = if authenticated_actor == "unknown" {
        body.actor
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("org-admin")
    } else {
        authenticated_actor.as_str()
    };
    let authenticated_subject = crate::branch_scope::subject_from_headers(&headers);
    let now = chrono::Utc::now();

    match action {
        DeploymentAction::Approve => {
            apply_deployment_transition(
                &mut deployment,
                action,
                actor,
                body.note.as_deref(),
                now,
            )
            .map_err(map_deployment_error)?;
            deployment.approved_at = Some(now);
            deployment.approved_by = authenticated_subject
                .or(body.approved_by)
                .or_else(|| Uuid::parse_str(actor).ok());
            update_deployment(service.pool(), &deployment).map_err(map_deployment_error)?;
        }
        DeploymentAction::BeginProvisioning | DeploymentAction::ResumeProvisioning => {
            let mode = DeploymentMode::parse(&deployment.deployment_mode).ok_or_else(|| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Unknown deployment mode `{}`", deployment.deployment_mode),
                )
            })?;
            let gate = if body.payment_received.unwrap_or(false) {
                crate::private_cloud_deployment::ProvisioningGate::ApprovedAndPaid
            } else {
                crate::private_cloud_deployment::ProvisioningGate::Pending
            };
            crate::private_cloud_deployment::can_start_provisioning(mode, gate)
                .map_err(map_deployment_error)?;
            apply_deployment_transition(
                &mut deployment,
                action,
                actor,
                body.note.as_deref(),
                now,
            )
            .map_err(map_deployment_error)?;
            update_deployment(service.pool(), &deployment).map_err(map_deployment_error)?;
            provision_after_gate(service.pool(), &mut deployment, gate)
                .await
                .map_err(map_deployment_error)?;
        }
        DeploymentAction::CompleteValidation => {
            let checks = body.validation.ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    "validation checks (health_ok, ownership_ok, routing_ok) are required".to_string(),
                )
            })?;
            let result = apply_validation_result(&mut deployment, checks, actor, now);
            update_deployment(service.pool(), &deployment).map_err(map_deployment_error)?;
            result.map_err(map_deployment_error)?;
        }
        DeploymentAction::Cleanup => {
            let ownership = DeploymentOwnership::parse(&deployment.ownership).ok_or_else(|| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Unknown ownership `{}`", deployment.ownership),
                )
            })?;
            cleanup_authorized(
                ownership,
                body.owned_by_seller.unwrap_or(false),
                body.unused.unwrap_or(false),
                body.approval_granted.unwrap_or(false),
            )
            .map_err(map_deployment_error)?;
            apply_deployment_transition(
                &mut deployment,
                action,
                actor,
                body.note.as_deref(),
                now,
            )
            .map_err(map_deployment_error)?;
            update_deployment(service.pool(), &deployment).map_err(map_deployment_error)?;
        }
        DeploymentAction::BeginValidation
        | DeploymentAction::ResumeValidation
        | DeploymentAction::NeedsAttention => {
            apply_deployment_transition(
                &mut deployment,
                action,
                actor,
                body.note.as_deref(),
                now,
            )
            .map_err(map_deployment_error)?;
            update_deployment(service.pool(), &deployment).map_err(map_deployment_error)?;
        }
    }

    let current_state = DeploymentState::parse(&deployment.status);
    if current_state == Some(DeploymentState::Ready) && !deployment.workspace_ready {
        return Err((
            StatusCode::CONFLICT,
            "Deployment cannot be ready before workspace validation".to_string(),
        ));
    }
    Ok(Json(deployment))
}
