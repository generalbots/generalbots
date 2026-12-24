//! #4721 (Q05) — release gates by Office format and operation.
//!
//! One embedded JSON matrix records, for Docs / Sheets / Slides / Project and
//! open / edit / save / export / undo, the legacy route, the new Rust route,
//! its renderer and version, its feature/opt-in/shadow gates and the rollback
//! contract. The matrix is deliberately conservative: legacy routes remain the
//! default and more capable path, new Rust writers are opt-in for test tenants
//! or read-only shadow comparisons, and native MPP writing is always refused.
//!
//! [`decide`] and [`decide_by_names`] are pure, fail-closed decisions. A refused
//! new write never carries a silent fallback flag: callers must surface the
//! typed refusal and may only serve the legacy path when the client explicitly
//! selected the legacy route, never as a hidden retry that rebuilds an original.
//!
//! The stored evidence is contract-only (`live_proof: "not-run"`). This module
//! advertises the honest release state through `/api/product`; it does not claim
//! a staging rollback, browser UAT or native desktop round trip happened.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[path = "office_release_gates_decision.rs"]
mod decision;
pub use decision::{
    decide, decide_by_names, ReleaseContext, ReleaseDecision, ReleaseGrant, ReleaseRefusal,
    ReleaseRoute,
};

/// Prefix shared by every environment/config switch in the release matrix.
pub const FLAG_PREFIX: &str = "GB_OFFICE_RELEASE_";
/// Comma-separated tenant ids allowed through an opt-in test-tenant gate.
pub const OPT_IN_TENANTS_ENV: &str = "GB_OFFICE_RELEASE_OPT_IN_TENANTS";
/// Stable refusal code for any native .mpp write attempt.
pub const MPP_NATIVE_WRITE_CODE: &str = "mpp_native_write_disabled";

/// The four Office product families covered by the release matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficeFormat {
    Docs,
    Sheets,
    Slides,
    Project,
}

impl OfficeFormat {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::Sheets => "sheets",
            Self::Slides => "slides",
            Self::Project => "project",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "docs" | "docx" => Some(Self::Docs),
            "sheets" | "sheet" | "xlsx" => Some(Self::Sheets),
            "slides" | "pptx" => Some(Self::Slides),
            "project" | "mspdi" | "mpp" => Some(Self::Project),
            _ => None,
        }
    }
}

/// The operations gated per format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficeOperation {
    Open,
    Edit,
    Save,
    Export,
    Undo,
}

impl OfficeOperation {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Edit => "edit",
            Self::Save => "save",
            Self::Export => "export",
            Self::Undo => "undo",
        }
    }

    /// Open reads a document; every other operation in this matrix can change
    /// bytes, emit a new artifact or change persisted state.
    #[must_use]
    pub fn is_write(self) -> bool {
        !matches!(self, Self::Open)
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Self::Open),
            "edit" => Some(Self::Edit),
            "save" => Some(Self::Save),
            "export" => Some(Self::Export),
            "undo" => Some(Self::Undo),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyStage {
    LegacyStable,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RustStage {
    Stable,
    OptInTestTenants,
    ShadowReadOnly,
    Disabled,
    Unsupported,
}

impl RustStage {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::OptInTestTenants => "opt_in_test_tenants",
            Self::ShadowReadOnly => "shadow_read_only",
            Self::Disabled => "disabled",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evidence {
    pub status: String,
    pub live_proof: String,
    pub tested_build: Option<String>,
    pub known_limitations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MppWritePolicy {
    pub enabled: bool,
    pub code: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyPolicy {
    pub preserved: bool,
    pub more_capable: bool,
    pub silent_fallback: bool,
    pub original_download_preserved: bool,
    pub draft_recovery_preserved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackPolicy {
    pub stops_new_writer_immediately: bool,
    pub original_download_preserved: bool,
    pub draft_recovery_preserved: bool,
    pub silent_fallback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyRoute {
    pub route: Option<String>,
    pub stage: LegacyStage,
    pub more_capable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustRoute {
    pub route: String,
    pub stage: RustStage,
    pub feature_flag: String,
    pub opt_in_flag: Option<String>,
    pub shadow_flag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityRow {
    pub format: OfficeFormat,
    pub operation: OfficeOperation,
    pub renderer: String,
    pub version: String,
    #[serde(default)]
    pub note: Option<String>,
    pub legacy: LegacyRoute,
    pub rust: RustRoute,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleasePolicy {
    pub version: u32,
    pub issue: u32,
    pub task: String,
    pub fail_closed: bool,
    pub evidence: Evidence,
    pub mpp_native_write: MppWritePolicy,
    pub legacy_policy: LegacyPolicy,
    pub rollback_policy: RollbackPolicy,
    pub formats: Vec<OfficeFormat>,
    pub operations: Vec<OfficeOperation>,
    pub capabilities: Vec<CapabilityRow>,
}

static RELEASE_POLICY: OnceLock<ReleasePolicy> = OnceLock::new();

fn fail_closed_policy() -> ReleasePolicy {
    ReleasePolicy {
        version: 0,
        issue: 4721,
        task: "Q05".to_string(),
        fail_closed: true,
        evidence: Evidence {
            status: "fail-closed".to_string(),
            live_proof: "not-run".to_string(),
            tested_build: None,
            known_limitations: vec!["release matrix unavailable; new routes refuse".to_string()],
        },
        mpp_native_write: MppWritePolicy {
            enabled: false,
            code: MPP_NATIVE_WRITE_CODE.to_string(),
            reason: "MPP native writing is disabled.".to_string(),
        },
        legacy_policy: LegacyPolicy {
            preserved: true,
            more_capable: true,
            silent_fallback: false,
            original_download_preserved: true,
            draft_recovery_preserved: true,
        },
        rollback_policy: RollbackPolicy {
            stops_new_writer_immediately: true,
            original_download_preserved: true,
            draft_recovery_preserved: true,
            silent_fallback: false,
        },
        formats: Vec::new(),
        operations: Vec::new(),
        capabilities: Vec::new(),
    }
}

/// The embedded matrix. A parse failure stays fail-closed with no capabilities.
#[must_use]
pub fn policy() -> &'static ReleasePolicy {
    RELEASE_POLICY.get_or_init(|| {
        let parsed =
            serde_json::from_str::<ReleasePolicy>(include_str!("office_release_gates.json"));
        match parsed {
            Ok(table)
                if table.fail_closed
                    && table.mpp_native_write.code.as_str() == MPP_NATIVE_WRITE_CODE =>
            {
                table
            }
            Ok(table) => {
                log::error!(
                    "office release gate policy is not fail-closed (issue {}); refusing new routes",
                    table.issue
                );
                fail_closed_policy()
            }
            Err(error) => {
                log::error!("office release gate policy failed to load: {error}");
                fail_closed_policy()
            }
        }
    })
}

/// Honest capability payload published in `/api/product` under
/// `office_release_capabilities`, including the resolved runtime rollout
/// policy from the process environment. No runtime mutation is attempted here.
#[must_use]
pub fn capabilities_json() -> Value {
    let rollout = crate::office_release_rollout::ResolvedRolloutPolicy::from_env();
    capabilities_json_with_rollout(&rollout)
}

/// Deterministic variant used by tests and config-file callers that already
/// resolved the rollout policy.
#[must_use]
pub fn capabilities_json_with_rollout(
    rollout: &crate::office_release_rollout::ResolvedRolloutPolicy,
) -> Value {
    let mut value = serde_json::to_value(policy()).unwrap_or_else(|error| {
        log::error!("office release gate serialization failed: {error}");
        json!({
            "version": 0,
            "issue": 4721,
            "task": "Q05",
            "fail_closed": true,
            "error": "office_release_policy_unavailable",
            "mpp_native_write": {
                "enabled": false,
                "code": MPP_NATIVE_WRITE_CODE,
                "reason": "MPP native writing is disabled."
            },
            "capabilities": []
        })
    });
    if let Some(object) = value.as_object_mut() {
        object.insert("rollout".to_string(), rollout.to_json());
    }
    value
}

#[cfg(test)]
#[path = "office_release_gates_tests.rs"]
mod tests;
