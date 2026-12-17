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

pub(super) fn run_failure_response(
    status: StatusCode,
    phase: &'static str,
    error: String,
) -> (StatusCode, Json<serde_json::Value>) {
    run_failure_response_with_revisions(status, phase, error, None, None)
}

pub(super) fn run_failure_response_with_revisions(
    status: StatusCode,
    phase: &'static str,
    error: String,
    serving_revision: Option<&str>,
    attempted_revision: Option<&str>,
) -> (StatusCode, Json<serde_json::Value>) {
    let safe = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
        .sanitize_message(&error);
    log::warn!(
        "Vibe Run failed at {phase} (attempted revision {}, serving revision {}): {safe}",
        attempted_revision.unwrap_or("none"),
        serving_revision.unwrap_or("none")
    );
    (
        status,
        Json(serde_json::json!({
            "success": false,
            "phase": phase,
            "error": safe,
            "serving_revision": serving_revision,
            "attempted_revision": attempted_revision,
        })),
    )
}

/// Collect workspace files only after any in-flight scaffold has released
/// its per-workspace lock. #4462 — a Run started while project creation is
/// still seeding must not snapshot or serve a half-written starter.
pub(super) async fn collect_workspace_locked(
    project: &Project,
) -> Result<Vec<serde_json::Value>, String> {
    let key = workspace_key(project);
    let slot = crate::scaffold_locks::lock_for(&key);
    let _guard = slot.lock().await;
    if project.project_type == "website" {
        // Website Run/Deploy materializes the real payload through the proxy
        // site path with the static-site budget (#4517); here only the
        // emptiness probe for the seed guard is needed.
        return crate::publish::probe_workspace_files(project);
    }
    crate::publish::collect_workspace_files(project)
}

pub(super) fn project_uses_dev_vm(project_type: &str) -> bool {
    !matches!(project_type.trim().to_ascii_lowercase().as_str(), "website" | "bot")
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
        let safe = botsecurity_core::error_sanitizer::ErrorSanitizer::production()
            .sanitize_message(&error);
        (
            status,
            Json(serde_json::json!({
                "success": false,
                "phase": "provision",
                "error": safe,
            })),
        )
    };
    if !project_uses_dev_vm(&project.project_type) {
        return Err(failure(
            StatusCode::BAD_REQUEST,
            "This project type does not provision a development VM".to_string(),
        ));
    }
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
    use crate::vm_lifecycle::check_vm_reuse;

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

    #[test]
    fn existing_mismatched_vm_is_explained_without_second_machine() {
        let branch = Uuid::new_v4();
        let existing = make_vm(branch, "medium", "node");
        check_vm_reuse(&existing, branch, Some("medium"))?;
        let error = check_vm_reuse(&existing, branch, Some("large"))
            .expect_err("tier mismatch must be refused");
        assert!(error.contains("medium VM"), "{error}");
        assert!(error.contains("large"), "{error}");
        assert!(error.contains("Update the project size"), "{error}");
        let branch_error = check_vm_reuse(&existing, Uuid::new_v4(), Some("medium"))
            .expect_err("foreign branch must be refused");
        assert!(branch_error.contains("branch"), "{branch_error}");
        Ok(())
    }

    #[derive(Default)]
    struct RecordingProvider {
        provision_calls: Vec<(String, String)>,
        reuse_calls: Vec<(String, String)>,
        instances: Vec<VmInstance>,
    }

    impl RecordingProvider {
        fn run(
            &mut self,
            project_type: &str,
            framework: &str,
            payload: &serde_json::Value,
            branch_id: Uuid,
        ) -> Result<Option<String>, String> {
            if !project_uses_dev_vm(project_type) {
                return Ok(None);
            }
            let request = development_request(payload)?;
            if let Some(existing) = self.instances.iter().find(|vm| vm.env == request.env) {
                check_vm_reuse(existing, branch_id, Some(&request.tier))?;
                let reuse_tier = existing.tier.clone();
                let reuse_id = existing.id.to_string();
                self.reuse_calls.push((framework.to_string(), reuse_tier));
                return Ok(Some(reuse_id));
            }
            let vm = make_vm(branch_id, &request.tier, framework);
            let id = vm.id.to_string();
            self.provision_calls
                .push((framework.to_string(), request.tier.clone()));
            self.instances.push(vm);
            Ok(Some(id))
        }
    }

    fn make_vm(branch_id: Uuid, tier: &str, framework: &str) -> VmInstance {
        let project_name = format!("{framework}-app");
        let now = chrono::Utc::now();
        VmInstance {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            org_id: Uuid::nil(),
            branch_id,
            env: "development".to_string(),
            tier: tier.to_string(),
            status: "running".to_string(),
            container_name: VmLifecycle::container_name(
                &project_name,
                "development",
                false,
                branch_id,
            ),
            project_name,
            runner_enabled: false,
            error: None,
            created_at: now,
            updated_at: now,
            alm_org: String::new(),
            alm_repo: String::new(),
        }
    }

    #[test]
    fn node_and_python_run_capture_tier_and_reuse_one_instance() -> Result<(), String> {
        let branch = Uuid::new_v4();
        for framework in ["node", "python"] {
            let mut provider = RecordingProvider::default();
            let payload = serde_json::json!({ "env_tier": "medium" });
            let first = provider
                .run("apps", framework, &payload, branch)?
                .expect("apps project provisions");
            let second = provider
                .run("apps", framework, &payload, branch)?
                .expect("rerun reuses");
            assert_eq!(first, second);
            assert_eq!(provider.provision_calls.len(), 1);
            assert_eq!(provider.reuse_calls.len(), 1);
            assert_eq!(provider.instances.len(), 1);
            assert_eq!(provider.provision_calls[0].1, "medium");
        }
        // Legacy payloads without a tier default to small in the provider call.
        let mut legacy = RecordingProvider::default();
        legacy.run("apps", "node", &serde_json::json!({}), branch)?;
        assert_eq!(legacy.provision_calls[0].1, "small");
        Ok(())
    }

    #[test]
    fn websites_and_bots_never_enter_vm_provisioning() -> Result<(), String> {
        let branch = Uuid::new_v4();
        let mut provider = RecordingProvider::default();
        let payload = serde_json::json!({ "env_tier": "large" });
        for project_type in ["website", "bot"] {
            assert!(!project_uses_dev_vm(project_type));
            assert_eq!(provider.run(project_type, "node", &payload, branch)?, None);
        }
        assert!(provider.provision_calls.is_empty());
        assert!(provider.instances.is_empty());
        assert!(project_uses_dev_vm("apps"));
        assert!(project_uses_dev_vm("custom"));
        let files = include_str!("workspace_files.rs");
        let website_branch = files
            .find("if project.project_type == \"website\"")
            .expect("website early return");
        let prepare_call = files
            .find("workspace_run_tier::prepare_run_vm(")
            .expect("prepare_run_vm call");
        assert!(
            website_branch < prepare_call,
            "static websites must return before VM provisioning"
        );
        Ok(())
    }
}
