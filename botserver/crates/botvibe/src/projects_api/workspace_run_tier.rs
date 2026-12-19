use super::*;
use super::workspace_run_tier_plan::{
    self as plan, DevVmProvisioner, RunVmFailureKind, RunVmSpec,
};
use crate::metering::MeterKind;
use crate::vm_lifecycle::{CreateVmRequest, VmInstance};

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

struct LifecycleRunProvisioner<'a> {
    lifecycle: &'a VmLifecycle,
    project_id: Uuid,
    branch_id: Uuid,
}

impl DevVmProvisioner for LifecycleRunProvisioner<'_> {
    type Vm = VmInstance;

    fn ensure_dev_vm(
        &mut self,
        project_name: &str,
        request: &RunVmSpec,
    ) -> Result<Self::Vm, String> {
        let create = CreateVmRequest {
            env: request.env.clone(),
            tier: request.tier.clone(),
            runner_enabled: request.runner_enabled,
        };
        self.lifecycle.create_project_vm_at_tier(
            self.project_id,
            self.branch_id,
            project_name,
            &create,
        )
    }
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
    let mut provisioner = LifecycleRunProvisioner {
        lifecycle,
        project_id: project.id,
        branch_id,
    };
    plan::prepare_run_vm(
        &mut provisioner,
        &project.project_type,
        &project.payload,
        &project.name,
        || {
            rbac.require_role(user_id, project.id, ProjectRole::Admin)
                .map(|_| ())
        },
        || {
            metering
                .enforce_for_project(project.id, MeterKind::VmHours)
                .map(|_| ())
        },
    )
    .map_err(|failure_kind| {
        let status = match failure_kind.kind {
            RunVmFailureKind::Forbidden => StatusCode::FORBIDDEN,
            RunVmFailureKind::Invalid | RunVmFailureKind::Provision => StatusCode::BAD_REQUEST,
        };
        failure(status, failure_kind.message)
    })
}

#[cfg(test)]
mod tests {
    use super::super::workspace_run_tier_plan::{
        self as plan, check_vm_reuse_fields, DevVmProvisioner, RunVmFailureKind, RunVmSpec,
    };

    #[derive(Clone)]
    struct Row {
        id: String,
        branch_id: String,
        env: String,
        tier: String,
    }

    struct RecordingProvisioner {
        branch_id: String,
        rows: Vec<Row>,
        provision_calls: Vec<(String, String, bool)>,
        reuse_calls: Vec<(String, String)>,
    }

    impl RecordingProvisioner {
        fn new(branch_id: &str) -> Self {
            Self {
                branch_id: branch_id.to_string(),
                rows: Vec::new(),
                provision_calls: Vec::new(),
                reuse_calls: Vec::new(),
            }
        }
    }

    impl DevVmProvisioner for RecordingProvisioner {
        type Vm = String;

        fn ensure_dev_vm(
            &mut self,
            project_name: &str,
            request: &RunVmSpec,
        ) -> Result<String, String> {
            let existing = self
                .rows
                .iter()
                .find(|row| row.env == request.env)
                .cloned();
            if let Some(row) = existing {
                check_vm_reuse_fields(
                    &row.branch_id,
                    &row.tier,
                    &self.branch_id,
                    Some(&request.tier),
                )?;
                self.reuse_calls
                    .push((project_name.to_string(), row.tier.clone()));
                return Ok(row.id);
            }
            let id = format!("vm-{}", self.rows.len() + 1);
            self.provision_calls.push((
                project_name.to_string(),
                request.tier.clone(),
                request.runner_enabled,
            ));
            self.rows.push(Row {
                id: id.clone(),
                branch_id: self.branch_id.clone(),
                env: request.env.clone(),
                tier: request.tier.clone(),
            });
            Ok(id)
        }
    }

    #[test]
    fn run_uses_configured_tier_and_only_defaults_for_legacy_payloads() -> Result<(), String> {
        for tier in ["small", "medium", "large"] {
            let request = plan::development_request(&serde_json::json!({ "env_tier": tier }))?;
            assert_eq!(request.tier, tier);
            assert_eq!(request.env, "development");
            assert!(!request.runner_enabled);
        }
        assert_eq!(plan::development_request(&serde_json::json!({}))?.tier, "small");
        for invalid in [serde_json::json!("giant"), serde_json::json!(null), serde_json::json!(4)] {
            assert!(plan::development_request(&serde_json::json!({ "env_tier": invalid })).is_err());
        }
        assert!(plan::project_uses_dev_vm("apps"));
        assert!(!plan::project_uses_dev_vm("website"));
        assert!(!plan::project_uses_dev_vm("bot"));
        Ok(())
    }

    #[test]
    fn existing_mismatched_vm_is_explained_without_second_machine() -> Result<(), String> {
        check_vm_reuse_fields("branch", "medium", "branch", Some("medium"))?;
        let error = check_vm_reuse_fields("branch", "medium", "branch", Some("large"))
            .expect_err("tier mismatch must be refused");
        assert!(error.contains("medium VM"), "{error}");
        assert!(error.contains("large"), "{error}");
        assert!(error.contains("Update the project size"), "{error}");
        let branch_error = check_vm_reuse_fields("branch-a", "medium", "branch-b", Some("medium"))
            .expect_err("foreign branch must be refused");
        assert!(branch_error.contains("branch"), "{branch_error}");
        Ok(())
    }

    #[test]
    fn node_and_python_run_capture_tier_and_reuse_one_instance() -> Result<(), String> {
        for project_name in ["node-app", "python-app"] {
            let mut provider = RecordingProvisioner::new("branch-1");
            let payload = serde_json::json!({ "env_tier": "medium" });
            let first = plan::prepare_run_vm(
                &mut provider,
                "apps",
                &payload,
                project_name,
                || Ok(()),
                || Ok(()),
            )
            .map_err(|failure| failure.message)?;
            let second = plan::prepare_run_vm(
                &mut provider,
                "apps",
                &payload,
                project_name,
                || Ok(()),
                || Ok(()),
            )
            .map_err(|failure| failure.message)?;
            assert_eq!(first, second);
            assert_eq!(provider.rows.len(), 1);
            assert_eq!(provider.rows[0].tier, "medium");
            assert_eq!(
                provider.provision_calls,
                vec![(project_name.to_string(), "medium".to_string(), false)]
            );
            assert_eq!(provider.reuse_calls.len(), 1);
        }
        let mut legacy = RecordingProvisioner::new("branch-1");
        plan::prepare_run_vm(
            &mut legacy,
            "apps",
            &serde_json::json!({}),
            "legacy-app",
            || Ok(()),
            || Ok(()),
        )
        .map_err(|failure| failure.message)?;
        assert_eq!(legacy.provision_calls[0].1, "small");
        Ok(())
    }

    #[test]
    fn websites_and_bots_never_enter_vm_provisioning() -> Result<(), String> {
        use std::cell::Cell;
        let mut provider = RecordingProvisioner::new("branch-1");
        for project_type in ["website", "bot"] {
            let authorized = Cell::new(false);
            let metered = Cell::new(false);
            let error = plan::prepare_run_vm(
                &mut provider,
                project_type,
                &serde_json::json!({ "env_tier": "large" }),
                "static-site",
                || {
                    authorized.set(true);
                    Ok(())
                },
                || {
                    metered.set(true);
                    Ok(())
                },
            )
            .err()
            .ok_or_else(|| "website/bot must not provision a VM".to_string())?;
            assert_eq!(error.kind, RunVmFailureKind::Invalid);
            assert!(!authorized.get());
            assert!(!metered.get());
        }
        assert!(provider.provision_calls.is_empty());
        assert!(provider.reuse_calls.is_empty());
        assert!(provider.rows.is_empty());

        let files = include_str!("workspace_files.rs");
        let website_branch = "return run_website_via_proxy(&registry, &project).await;";
        assert_eq!(files.matches(website_branch).count(), 1);
        let website_at = files
            .find(website_branch)
            .ok_or_else(|| "website early return".to_string())?;
        let prepare_at = files
            .find("let vm = match super::workspace_run_tier::prepare_run_vm(")
            .ok_or_else(|| "prepare_run_vm call".to_string())?;
        assert!(
            website_at < prepare_at,
            "static websites must return before VM provisioning"
        );
        Ok(())
    }
}
