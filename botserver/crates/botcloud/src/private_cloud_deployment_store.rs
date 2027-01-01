//! Persistence and gated provisioning for Private Cloud deployment jobs (#4236).

use botbilling::private_cloud::DeploymentMode;
use chrono::Utc;
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::private_cloud_deployment::{
    apply_deployment_transition, can_start_provisioning, reconcile_external_resource,
    DeploymentAction, DeploymentError, DeploymentState, ExternalResourceResolution,
    PrivateCloudDeployment, ProvisioningGate,
};
use crate::schema_ext::private_cloud_deployments::dsl as d;

pub fn insert_deployment(
    pool: &crate::DbPool,
    deployment: &PrivateCloudDeployment,
) -> Result<(), DeploymentError> {
    let mut conn = pool
        .get()
        .map_err(|e| DeploymentError::Db(format!("DB: {e}")))?;
    diesel::insert_into(d::private_cloud_deployments)
        .values(deployment)
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|e| DeploymentError::Db(format!("Insert error: {e}")))
}

pub fn list_deployments(
    pool: &crate::DbPool,
    org_id: Uuid,
) -> Result<Vec<PrivateCloudDeployment>, DeploymentError> {
    let mut conn = pool
        .get()
        .map_err(|e| DeploymentError::Db(format!("DB: {e}")))?;
    d::private_cloud_deployments
        .filter(d::org_id.eq(org_id))
        .order(d::created_at.desc())
        .load::<PrivateCloudDeployment>(&mut conn)
        .map_err(|e| DeploymentError::Db(format!("Query error: {e}")))
}

pub fn get_deployment(
    pool: &crate::DbPool,
    org_id: Uuid,
    id: Uuid,
) -> Result<Option<PrivateCloudDeployment>, DeploymentError> {
    let mut conn = pool
        .get()
        .map_err(|e| DeploymentError::Db(format!("DB: {e}")))?;
    d::private_cloud_deployments
        .filter(d::org_id.eq(org_id))
        .filter(d::id.eq(id))
        .first::<PrivateCloudDeployment>(&mut conn)
        .optional()
        .map_err(|e| DeploymentError::Db(format!("Query error: {e}")))
}

pub fn update_deployment(
    pool: &crate::DbPool,
    deployment: &PrivateCloudDeployment,
) -> Result<(), DeploymentError> {
    let mut conn = pool
        .get()
        .map_err(|e| DeploymentError::Db(format!("DB: {e}")))?;
    let affected = diesel::update(
        d::private_cloud_deployments
            .filter(d::org_id.eq(deployment.org_id))
            .filter(d::id.eq(deployment.id)),
    )
    .set((
        d::status.eq(deployment.status.clone()),
        d::approved_by.eq(deployment.approved_by),
        d::approved_at.eq(deployment.approved_at),
        d::external_resource_id.eq(deployment.external_resource_id.clone()),
        d::infrastructure_ready.eq(deployment.infrastructure_ready),
        d::workspace_ready.eq(deployment.workspace_ready),
        d::validated_at.eq(deployment.validated_at),
        d::support_trail.eq(deployment.support_trail.clone()),
        d::config.eq(deployment.config.clone()),
        d::updated_at.eq(deployment.updated_at),
    ))
    .execute(&mut conn)
    .map_err(|e| DeploymentError::Db(format!("Update error: {e}")))?;
    if affected == 0 {
        return Err(DeploymentError::NotFound);
    }
    Ok(())
}

pub fn transition_deployment(
    pool: &crate::DbPool,
    org_id: Uuid,
    id: Uuid,
    action: DeploymentAction,
    actor: &str,
    note: Option<&str>,
) -> Result<PrivateCloudDeployment, DeploymentError> {
    let mut deployment = get_deployment(pool, org_id, id)?.ok_or(DeploymentError::NotFound)?;
    apply_deployment_transition(&mut deployment, action, actor, note, Utc::now())?;
    update_deployment(pool, &deployment)?;
    Ok(deployment)
}

/// Starts managed provisioning only after the payment/approval gate. Customer
/// managed deployments are refused before any external call.
pub async fn provision_after_gate(
    pool: &crate::DbPool,
    deployment: &mut PrivateCloudDeployment,
    gate: ProvisioningGate,
) -> Result<(), DeploymentError> {
    let mode = DeploymentMode::parse(&deployment.deployment_mode)
        .ok_or_else(|| DeploymentError::UnknownState(deployment.deployment_mode.clone()))?;
    can_start_provisioning(mode, gate)?;
    let current = DeploymentState::parse(&deployment.status)
        .ok_or_else(|| DeploymentError::UnknownState(deployment.status.clone()))?;
    if current != DeploymentState::Provisioning {
        return Err(DeploymentError::InvalidTransition {
            current,
            action: DeploymentAction::BeginProvisioning,
        });
    }
    if let Err(error) = crate::integration::record_provisioning_event(
        pool,
        deployment,
        crate::integration::CommercialEventKind::ProvisioningStarted,
        deployment.id,
    ) {
        tracing::warn!("Commercial provisioning event skipped: {error}");
    }
    let existing_resource = deployment
        .external_resource_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if let Some(stored) = existing_resource {
        // Resume against the same external resource instead of creating a
        // duplicate after a timeout; validation still has to confirm health,
        // ownership and routing before Ready.
        let now = Utc::now();
        match reconcile_external_resource(Some(stored.as_str()), Some(stored.as_str()))? {
            ExternalResourceResolution::Reuse(id) => {
                deployment.infrastructure_ready = true;
                deployment.workspace_ready = false;
                deployment.validated_at = None;
                deployment.status = DeploymentState::Validating.as_str().to_string();
                deployment.updated_at = now;
                append_trail(
                    deployment,
                    json!({
                        "at": now,
                        "action": "reconciled_existing_resource",
                        "from": current.as_str(),
                        "to": "validating",
                        "actor": "system",
                        "note": format!("resumed against external resource {id}"),
                    }),
                );
                update_deployment(pool, deployment)?;
                return Ok(());
            }
            ExternalResourceResolution::CreateNew => {}
        }
    }
    let sku = match crate::compute_provisioning::sku_for(&deployment.sku) {
        Some(sku) => sku,
        None => {
            let message = format!("unknown SKU `{}`", deployment.sku);
            mark_provisioning_failed(pool, deployment, &message)?;
            return Err(DeploymentError::ProvisioningFailed(message));
        }
    };
    let settings = match crate::compute_provisioning::load_settings(pool, deployment.org_id) {
        Ok(settings) => settings,
        Err(message) => {
            mark_provisioning_failed(pool, deployment, &message)?;
            return Err(DeploymentError::Db(message));
        }
    };
    let constraints = crate::compute_provisioning::ProvisioningConstraints {
        approved_region: deployment.region.clone(),
        approved_machine: None,
        allowed_provider_names: Vec::new(),
        approved_monthly_cents: deployment.cost_cents,
        commercial_seller: Some(deployment.seller.clone()),
    };
    let outcome = crate::compute_provisioning::provision_with_constraints(
        &sku,
        &deployment.region,
        &settings,
        &constraints,
    )
    .await;
    let now = Utc::now();
    match outcome {
        Ok(outcome) => {
            deployment.external_resource_id = Some(outcome.result.instance_id.clone());
            deployment.infrastructure_ready = true;
            deployment.workspace_ready = false;
            deployment.validated_at = None;
            deployment.status = DeploymentState::Validating.as_str().to_string();
            deployment.updated_at = now;
            append_trail(
                deployment,
                json!({
                    "at": now,
                    "action": "provisioned",
                    "from": "provisioning",
                    "to": "validating",
                    "actor": "system",
                    "note": format!(
                        "provider={} region={} instance={}",
                        outcome.provider_name, outcome.result.region, outcome.result.instance_id
                    ),
                }),
            );
            update_deployment(pool, deployment)?;
            Ok(())
        }
        Err(message) => {
            mark_provisioning_failed(pool, deployment, &message)?;
            Err(DeploymentError::ProvisioningFailed(message))
        }
    }
}

fn mark_provisioning_failed(
    pool: &crate::DbPool,
    deployment: &mut PrivateCloudDeployment,
    message: &str,
) -> Result<(), DeploymentError> {
    let now = Utc::now();
    let attempt = deployment
        .support_trail
        .as_array()
        .map_or(0, |items| items.len()) as u32;
    let source_id = Uuid::new_v5(
        &deployment.id,
        format!("provisioning_failed:{attempt}").as_bytes(),
    );
    let from = deployment.status.clone();
    deployment.status = DeploymentState::NeedsAttention.as_str().to_string();
    deployment.updated_at = now;
    append_trail(
        deployment,
        json!({
            "at": now,
            "action": "provisioning_failed",
            "from": from,
            "to": "needs_attention",
            "actor": "system",
            "note": message,
        }),
    );
    update_deployment(pool, deployment)?;
    if let Err(error) = crate::integration::record_provisioning_event(
        pool,
        deployment,
        crate::integration::CommercialEventKind::ProvisioningFailed,
        source_id,
    ) {
        tracing::warn!("Commercial provisioning failure event skipped: {error}");
    }
    Ok(())
}

fn append_trail(deployment: &mut PrivateCloudDeployment, entry: serde_json::Value) {
    match &mut deployment.support_trail {
        serde_json::Value::Array(items) => items.push(entry),
        other => *other = serde_json::Value::Array(vec![entry]),
    }
}
