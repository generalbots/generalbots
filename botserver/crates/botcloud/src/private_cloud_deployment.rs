//! Durable Private Cloud deployment job and typed transitions (#4236).
//!
//! A deployment separates buying terms from infrastructure execution:
//! ownership, operator, data location and billing start are recorded up front;
//! state transitions are ordered; infrastructure readiness and workspace
//! readiness are distinct flags; and a service is never reported ready before
//! health, ownership and routing validation pass.

use botbilling::private_cloud::{DeploymentMode, DeploymentOwnership};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

pub use crate::private_cloud_deployment_error::DeploymentError;
pub use crate::private_cloud_deployment_record::{build_deployment, CreateDeploymentRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentState {
    Requested,
    Approved,
    Provisioning,
    Validating,
    Ready,
    NeedsAttention,
    CleanedUp,
}

impl DeploymentState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Approved => "approved",
            Self::Provisioning => "provisioning",
            Self::Validating => "validating",
            Self::Ready => "ready",
            Self::NeedsAttention => "needs_attention",
            Self::CleanedUp => "cleaned_up",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "requested" => Some(Self::Requested),
            "approved" => Some(Self::Approved),
            "provisioning" => Some(Self::Provisioning),
            "validating" => Some(Self::Validating),
            "ready" => Some(Self::Ready),
            "needs_attention" => Some(Self::NeedsAttention),
            "cleaned_up" => Some(Self::CleanedUp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentAction {
    Approve,
    BeginProvisioning,
    BeginValidation,
    CompleteValidation,
    NeedsAttention,
    ResumeProvisioning,
    ResumeValidation,
    Cleanup,
}

impl DeploymentAction {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::BeginProvisioning => "begin_provisioning",
            Self::BeginValidation => "begin_validation",
            Self::CompleteValidation => "complete_validation",
            Self::NeedsAttention => "needs_attention",
            Self::ResumeProvisioning => "resume_provisioning",
            Self::ResumeValidation => "resume_validation",
            Self::Cleanup => "cleanup",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "approve" | "approved" => Some(Self::Approve),
            "begin_provisioning" | "start_provisioning" => Some(Self::BeginProvisioning),
            "begin_validation" | "start_validation" => Some(Self::BeginValidation),
            "complete_validation" | "validate" => Some(Self::CompleteValidation),
            "needs_attention" | "flag_attention" => Some(Self::NeedsAttention),
            "resume_provisioning" | "retry_provisioning" => Some(Self::ResumeProvisioning),
            "resume_validation" | "retry_validation" => Some(Self::ResumeValidation),
            "cleanup" | "clean_up" => Some(Self::Cleanup),
            _ => None,
        }
    }
}

/// Row stored in `private_cloud_deployments`.
#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = crate::schema_ext::private_cloud_deployments)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct PrivateCloudDeployment {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub workspace_id: Option<Uuid>,
    pub quote_request_id: Option<Uuid>,
    pub provider: String,
    pub seller: String,
    pub offer_id: String,
    pub purchase_mode: String,
    pub deployment_mode: String,
    pub ownership: String,
    pub operator: String,
    pub data_location: String,
    pub billing_start: String,
    pub status: String,
    pub sku: String,
    pub region: String,
    pub cost_cents: Option<i64>,
    pub currency: String,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub external_resource_id: Option<String>,
    pub infrastructure_ready: bool,
    pub workspace_ready: bool,
    pub validated_at: Option<DateTime<Utc>>,
    pub support_trail: Value,
    pub config: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Typed deployment state machine. States are ordered and terminal cleanup is
/// only available through an explicit, authorized transition.
pub fn transition_state(
    current: DeploymentState,
    action: DeploymentAction,
) -> Result<DeploymentState, DeploymentError> {
    match (current, action) {
        (DeploymentState::Requested, DeploymentAction::Approve) => Ok(DeploymentState::Approved),
        (DeploymentState::Approved, DeploymentAction::BeginProvisioning) => {
            Ok(DeploymentState::Provisioning)
        }
        (DeploymentState::Approved, DeploymentAction::BeginValidation) => {
            Ok(DeploymentState::Validating)
        }
        (DeploymentState::Provisioning, DeploymentAction::BeginValidation) => {
            Ok(DeploymentState::Validating)
        }
        (DeploymentState::NeedsAttention, DeploymentAction::ResumeProvisioning) => {
            Ok(DeploymentState::Provisioning)
        }
        (DeploymentState::NeedsAttention, DeploymentAction::ResumeValidation) => {
            Ok(DeploymentState::Validating)
        }
        (DeploymentState::Validating, DeploymentAction::CompleteValidation) => {
            Ok(DeploymentState::Ready)
        }
        (
            DeploymentState::Approved
            | DeploymentState::Provisioning
            | DeploymentState::Validating
            | DeploymentState::Ready,
            DeploymentAction::NeedsAttention,
        ) => Ok(DeploymentState::NeedsAttention),
        (
            DeploymentState::Requested
            | DeploymentState::Approved
            | DeploymentState::Provisioning
            | DeploymentState::Validating
            | DeploymentState::Ready
            | DeploymentState::NeedsAttention,
            DeploymentAction::Cleanup,
        ) => Ok(DeploymentState::CleanedUp),
        _ => Err(DeploymentError::InvalidTransition { current, action }),
    }
}

pub fn apply_deployment_transition(
    deployment: &mut PrivateCloudDeployment,
    action: DeploymentAction,
    actor: &str,
    note: Option<&str>,
    now: DateTime<Utc>,
) -> Result<DeploymentState, DeploymentError> {
    let current = DeploymentState::parse(&deployment.status)
        .ok_or_else(|| DeploymentError::UnknownState(deployment.status.clone()))?;
    let next = transition_state(current, action)?;
    deployment.status = next.as_str().to_string();
    deployment.updated_at = now;
    append_trail(
        &mut deployment.support_trail,
        json!({
            "at": now,
            "action": action.as_str(),
            "from": current.as_str(),
            "to": next.as_str(),
            "actor": actor,
            "note": note.unwrap_or(""),
        }),
    );
    Ok(next)
}

fn append_trail(trail: &mut Value, entry: Value) {
    match trail {
        Value::Array(items) => items.push(entry),
        _ => *trail = Value::Array(vec![entry]),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvisioningGate {
    Pending,
    ApprovedAndPaid,
}

/// Customer-managed installations never call the provisioning service; managed
/// deployments only start after the agreed payment/approval gate.
pub fn can_start_provisioning(
    mode: DeploymentMode,
    gate: ProvisioningGate,
) -> Result<(), DeploymentError> {
    match mode {
        DeploymentMode::CustomerManaged => {
            Err(DeploymentError::CustomerManagedDoesNotProvisionInfrastructure)
        }
        DeploymentMode::ProviderManaged => match gate {
            ProvisioningGate::ApprovedAndPaid => Ok(()),
            ProvisioningGate::Pending => Err(DeploymentError::PaymentOrApprovalGateRequired),
        },
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ValidationChecks {
    pub health_ok: bool,
    pub ownership_ok: bool,
    pub routing_ok: bool,
}

impl ValidationChecks {
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.health_ok && self.ownership_ok && self.routing_ok
    }

    #[must_use]
    pub fn failed_names(&self) -> Vec<String> {
        let mut failed = Vec::new();
        if !self.health_ok {
            failed.push("health".to_string());
        }
        if !self.ownership_ok {
            failed.push("ownership".to_string());
        }
        if !self.routing_ok {
            failed.push("routing".to_string());
        }
        failed
    }
}

/// Marks a deployment ready only after health, ownership and routing pass.
pub fn apply_validation_result(
    deployment: &mut PrivateCloudDeployment,
    checks: ValidationChecks,
    actor: &str,
    now: DateTime<Utc>,
) -> Result<DeploymentState, DeploymentError> {
    let current = DeploymentState::parse(&deployment.status)
        .ok_or_else(|| DeploymentError::UnknownState(deployment.status.clone()))?;
    if current != DeploymentState::Validating {
        return Err(DeploymentError::InvalidTransition {
            current,
            action: DeploymentAction::CompleteValidation,
        });
    }
    if checks.all_passed() {
        let next = apply_deployment_transition(
            deployment,
            DeploymentAction::CompleteValidation,
            actor,
            Some("health, ownership and routing validated"),
            now,
        )?;
        deployment.infrastructure_ready = true;
        deployment.workspace_ready = true;
        deployment.validated_at = Some(now);
        Ok(next)
    } else {
        let failed = checks.failed_names();
        let note = format!("validation failed: {}", failed.join(", "));
        apply_deployment_transition(
            deployment,
            DeploymentAction::NeedsAttention,
            actor,
            Some(&note),
            now,
        )?;
        deployment.workspace_ready = false;
        deployment.validated_at = None;
        Err(DeploymentError::ValidationFailed(failed))
    }
}

/// Only provider-owned, unused resources with explicit approval may be cleaned
/// up; customer-managed infrastructure is never deleted by the provider.
pub fn cleanup_authorized(
    ownership: DeploymentOwnership,
    owned_by_seller: bool,
    unused: bool,
    approval_granted: bool,
) -> Result<(), DeploymentError> {
    if ownership == DeploymentOwnership::CustomerInfrastructure {
        return Err(DeploymentError::CleanupRefused(
            "customer-managed infrastructure is never cleaned up by the provider".to_string(),
        ));
    }
    if !owned_by_seller {
        return Err(DeploymentError::CleanupRefused(
            "resource is not owned by the seller".to_string(),
        ));
    }
    if !unused {
        return Err(DeploymentError::CleanupRefused(
            "resource is still in use".to_string(),
        ));
    }
    if !approval_granted {
        return Err(DeploymentError::CleanupRefused(
            "explicit cleanup approval is required".to_string(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExternalResourceResolution {
    Reuse(String),
    CreateNew,
}

/// Reconciles an external resource id before retry. A stored id is never
/// forgotten or replaced by a fresh resource: a timeout after creation must
/// resume against the same resource.
pub fn reconcile_external_resource(
    stored: Option<&str>,
    observed: Option<&str>,
) -> Result<ExternalResourceResolution, DeploymentError> {
    let stored = stored.map(str::trim).filter(|value| !value.is_empty());
    let observed = observed.map(str::trim).filter(|value| !value.is_empty());
    match (stored, observed) {
        (Some(stored), Some(observed)) if stored == observed => {
            Ok(ExternalResourceResolution::Reuse(stored.to_string()))
        }
        (Some(stored), Some(observed)) => Err(DeploymentError::ExternalResourceMismatch {
            stored: stored.to_string(),
            observed: observed.to_string(),
        }),
        (Some(stored), None) => Err(DeploymentError::ExternalResourceMissing(stored.to_string())),
        (None, Some(observed)) => Ok(ExternalResourceResolution::Reuse(observed.to_string())),
        (None, None) => Ok(ExternalResourceResolution::CreateNew),
    }
}

#[cfg(test)]
#[path = "private_cloud_deployment_tests.rs"]
mod tests;
