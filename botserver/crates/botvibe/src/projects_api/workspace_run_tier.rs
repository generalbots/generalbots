use super::*;
use crate::metering::MeterKind;
use crate::vm_lifecycle::{CreateVmRequest, VmInstance};

fn development_request(payload: &serde_json::Value) -> Result<CreateVmRequest, String> {
    let tier = match payload.get("env_tier") {
        None => "small",
        Some(value) => value
            .as_str()
            .ok_or_else(|| "The project VM size must be small, medium or large".to_string())?,
    };
    let mut request = CreateVmRequest {
        env: "development".to_string(),
        tier: tier.to_string(),
        runner_enabled: false,
    };
    let (_, tier) = VmLifecycle::validate(&request)?;
    request.tier = tier;
    Ok(request)
}

pub(super) fn prepare_run_vm(
    project: &Project,
    branch_id: Uuid,
    user_id: Uuid,
    rbac: &ProjectRbac,
    metering: &VMetering,
    lifecycle: &VmLifecycle,
) -> Result<VmInstance, (StatusCode, Json<serde_json::Value>)> {
    let failure = |status, error: String| {
        (status, Json(serde_json::json!({ "success": false, "error": error })))
    };
    let request = development_request(&project.payload)
        .map_err(|error| failure(StatusCode::BAD_REQUEST, error))?;
    // Keep existing small-project Run access. Larger allocations use the same
    // project role as the dedicated VM provisioning endpoint.
    if request.tier != "small" {
        rbac.require_role(user_id, project.id, ProjectRole::Admin)
            .map_err(|error| failure(StatusCode::FORBIDDEN, error))?;
    }
    metering.enforce_for_project(project.id, MeterKind::VmHours)
        .map_err(|error| failure(StatusCode::FORBIDDEN, error))?;
    lifecycle.create_project_vm_at_tier(project.id, branch_id, &project.name, &request)
        .map_err(|error| failure(StatusCode::BAD_REQUEST, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_uses_configured_tier_and_only_defaults_for_legacy_payloads() -> Result<(), String> {
        for tier in ["small", "medium", "large"] {
            let request = development_request(&serde_json::json!({ "env_tier": tier }))?;
            assert_eq!(request.tier, tier);
            assert_eq!(request.env, "development");
            assert!(!request.runner_enabled);
        }
        assert_eq!(development_request(&serde_json::json!({}))?.tier, "small");
        for invalid in [serde_json::json!("giant"), serde_json::json!(null), serde_json::json!(4)] {
            assert!(development_request(&serde_json::json!({ "env_tier": invalid })).is_err());
        }
        Ok(())
    }
}
