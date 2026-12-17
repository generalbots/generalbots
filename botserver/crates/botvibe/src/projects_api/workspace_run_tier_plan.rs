//! Pure Run-tier planning and VM reuse policy (#4472).
//!
//! Kept free of database/provider crates so the production Run preparation
//! path can be exercised offline with a recording provisioner.

use serde_json::Value;

pub const VALID_TIERS: &[&str] = &["small", "medium", "large"];
pub const DEFAULT_TIER: &str = "small";
pub const RUN_ENV: &str = "development";

/// Validated development VM request derived from one project setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunVmSpec {
    pub env: String,
    pub tier: String,
    pub runner_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunVmFailureKind {
    Invalid,
    Forbidden,
    Provision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunVmFailure {
    pub kind: RunVmFailureKind,
    pub message: String,
}

impl RunVmFailure {
    fn new(kind: RunVmFailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(RunVmFailureKind::Invalid, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(RunVmFailureKind::Forbidden, message)
    }

    pub fn provision(message: impl Into<String>) -> Self {
        Self::new(RunVmFailureKind::Provision, message)
    }
}

pub fn project_uses_dev_vm(project_type: &str) -> bool {
    !matches!(
        project_type.trim().to_ascii_lowercase().as_str(),
        "website" | "bot"
    )
}

pub fn normalize_tier(raw: &str) -> Result<String, String> {
    let tier = raw.trim().to_lowercase();
    if !VALID_TIERS.contains(&tier.as_str()) {
        return Err(format!(
            "invalid tier '{tier}', expected {}",
            VALID_TIERS.join("/")
        ));
    }
    Ok(tier)
}

/// The wizard saves the selected tier in `payload.env_tier`; legacy projects
/// without a choice keep the small default and invalid values are rejected.
pub fn development_request(payload: &Value) -> Result<RunVmSpec, String> {
    let raw = match payload.get("env_tier") {
        None => DEFAULT_TIER,
        Some(value) => value
            .as_str()
            .ok_or_else(|| "The project VM size must be small, medium or large".to_string())?,
    };
    let tier = normalize_tier(raw)?;
    Ok(RunVmSpec {
        env: RUN_ENV.to_string(),
        tier,
        runner_enabled: false,
    })
}

/// Refuse a foreign branch or a tier mismatch before any provider call; the
/// message names both the existing and the requested size.
pub fn check_vm_reuse_fields(
    existing_branch: &str,
    existing_tier: &str,
    requested_branch: &str,
    requested_tier: Option<&str>,
) -> Result<(), String> {
    if existing_branch != requested_branch {
        return Err("The existing VM does not belong to this project branch".to_string());
    }
    if let Some(tier) = requested_tier {
        if existing_tier != tier {
            return Err(format!(
                "This environment already has a {} VM. The project requests {tier}. Update the project size to {} or ask an administrator to replace the VM.",
                existing_tier, existing_tier
            ));
        }
    }
    Ok(())
}

/// Production boundary for the development Run VM. The real implementation
/// persists the unique `(project_id, env)` row and provisions the Incus
/// container; tests substitute a recording double without allocating compute.
pub trait DevVmProvisioner {
    type Vm;

    fn ensure_dev_vm(
        &mut self,
        project_name: &str,
        request: &RunVmSpec,
    ) -> Result<Self::Vm, String>;
}

/// Production development Run preparation path.
pub fn prepare_run_vm<P: DevVmProvisioner>(
    provisioner: &mut P,
    project_type: &str,
    payload: &Value,
    project_name: &str,
    authorize_larger: impl FnOnce() -> Result<(), String>,
    enforce_metering: impl FnOnce() -> Result<(), String>,
) -> Result<P::Vm, RunVmFailure> {
    if !project_uses_dev_vm(project_type) {
        return Err(RunVmFailure::invalid(
            "This project type does not provision a development VM",
        ));
    }
    let request = development_request(payload).map_err(RunVmFailure::invalid)?;
    if request.tier != DEFAULT_TIER {
        authorize_larger().map_err(RunVmFailure::forbidden)?;
    }
    enforce_metering().map_err(RunVmFailure::forbidden)?;
    provisioner
        .ensure_dev_vm(project_name, &request)
        .map_err(RunVmFailure::provision)
}
