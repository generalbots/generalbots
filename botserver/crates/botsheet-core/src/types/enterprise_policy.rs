//! Server-enforced enterprise policy for a workbook (#3197).
//!
//! The Enterprise controls workspace in the sheet UI used to keep every rule in
//! `localStorage` (`gb-sheet-controls:<sheetId>`), so "protect this range" only
//! greyed out toolbar buttons: another author could still write the range, share
//! the workbook externally or export it. This module is the server-side
//! contract. The wireshape mirrors the browser preview exactly (see
//! `44_controls_core.js`) so both sides read the same object, but the policy is
//! persisted in the workbook JSON (`policy` key, no new table) and every write,
//! share and export is decided here before it mutates anything.
//!
//! This module is pure: no Drive, no HTTP, no global state. The registry lives
//! in [`super::enterprise_policy_store`].

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::enterprise_policy_rules::parse_range;

/// Version of the persisted policy document.
pub const POLICY_VERSION: u32 = 1;
/// Audit retention the preview ships with (one year).
pub const DEFAULT_RETENTION_DAYS: u32 = 365;
/// Upper bound accepted for the retention window (ten years).
pub const MAX_RETENTION_DAYS: u32 = 3_650;
/// The audit trail is bounded: an audited export is refused when it is full.
pub const MAX_AUDIT_ENTRIES: usize = 500;
/// Provenance is bounded so the workbook JSON cannot grow without limit.
pub const MAX_HISTORY_ENTRIES: usize = 50;

/// Machine-readable refusal codes. Every code is part of the API contract and
/// is asserted in the tests: clients branch on the code, never on the prose.
pub mod codes {
    pub const INVALID: &str = "policy_invalid";
    pub const ADMIN_REQUIRED: &str = "policy_admin_required";
    pub const RETENTION_OUT_OF_RANGE: &str = "policy_retention_out_of_range";
    pub const AUDIT_ENTRY_EXPIRED: &str = "policy_audit_entry_expired";
    pub const AUDIT_FULL: &str = "policy_audit_full";
    pub const WATERMARK_TEXT_REQUIRED: &str = "policy_watermark_text_required";
    pub const EXPORT_DENIED: &str = "policy_export_denied";
    pub const EXPORT_APPROVAL_REQUIRED: &str = "policy_export_approval_required";
    pub const EXTERNAL_SHARE_DENIED: &str = "policy_external_share_denied";
    pub const RANGE_PROTECTED: &str = "policy_range_protected";
    pub const RANGE_ROLE_DENIED: &str = "policy_range_role_denied";
    pub const RANGE_TARGET_INVALID: &str = "policy_range_target_invalid";
    pub const DOMAIN_INVALID: &str = "policy_domain_invalid";
    pub const WORKSHEET_PROTECTED: &str = "worksheet_protected";
}

/// HTTP class a refusal maps to (the crate is HTTP-free, so this is an enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyStatus {
    /// The caller may not do this (403).
    Forbidden,
    /// The request violates a rule parameter (422).
    Unprocessable,
}

/// A refused policy action: a stable code plus a short English rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyError {
    pub code: &'static str,
    pub message: &'static str,
    pub status: PolicyStatus,
}

impl PolicyError {
    pub(crate) const fn forbidden(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            status: PolicyStatus::Forbidden,
        }
    }

    pub(crate) const fn unprocessable(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            status: PolicyStatus::Unprocessable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClassificationLevel {
    Public,
    #[default]
    Internal,
    Confidential,
    Restricted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ExportPolicy {
    #[default]
    Allow,
    Deny,
    Approve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ExternalShare {
    /// Any grantee may be added, including one addressed by e-mail only.
    #[default]
    Allow,
    /// A grantee that is not a resolved platform account is refused.
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProtectionScope {
    Workbook,
    #[default]
    Sheet,
    Range,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationPolicy {
    #[serde(default)]
    pub level: ClassificationLevel,
    #[serde(default)]
    pub export_policy: ExportPolicy,
}

impl Default for ClassificationPolicy {
    fn default() -> Self {
        Self {
            level: ClassificationLevel::Internal,
            export_policy: ExportPolicy::Allow,
        }
    }
}

/// Watermark rule. When `required`, exports carry the text; a policy that
/// requires a watermark but has no text is refused at write time and at export
/// time (`policy_watermark_text_required`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WatermarkPolicy {
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub kind: String,
    /// Server-derived identity: the client never supplies this field.
    pub who: String,
    pub at: DateTime<Utc>,
    #[serde(default)]
    pub detail: String,
}

/// Audit rule: the retention window, whether exports must be audited, and the
/// trail itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditPolicy {
    #[serde(default = "default_retention_days")]
    pub retention_days: u32,
    #[serde(default)]
    pub on_export: bool,
    #[serde(default)]
    pub entries: Vec<AuditEntry>,
}

fn default_retention_days() -> u32 {
    DEFAULT_RETENTION_DAYS
}

impl Default for AuditPolicy {
    fn default() -> Self {
        Self {
            retention_days: DEFAULT_RETENTION_DAYS,
            on_export: false,
            entries: Vec::new(),
        }
    }
}

/// Range protection enforced on every write. The password hash is deliberately
/// *not* the server gate — a hash in a browser is not a secret. Ownership
/// authorises a policy change; the hash only unlocks the local dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectionPolicy {
    #[serde(default)]
    pub scope: ProtectionScope,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub password_hash: Option<String>,
    #[serde(default)]
    pub allowances: BTreeMap<String, bool>,
}

impl Default for ProtectionPolicy {
    fn default() -> Self {
        let mut allowances = BTreeMap::new();
        for (key, value) in [
            ("selectLocked", true),
            ("selectUnlocked", true),
            ("filter", false),
            ("format", false),
            ("insertDeleteRows", false),
            ("sort", false),
            ("usePivot", false),
        ] {
            allowances.insert(key.to_string(), value);
        }
        Self {
            scope: ProtectionScope::Sheet,
            target: String::new(),
            locked: false,
            password_hash: None,
            allowances,
        }
    }
}

/// One provenance record: who changed the policy, when, and what changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyChange {
    pub at: DateTime<Utc>,
    pub by: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnterprisePolicy {
    #[serde(default = "policy_version")]
    pub version: u32,
    #[serde(default)]
    pub classification: ClassificationPolicy,
    #[serde(default)]
    pub watermark: WatermarkPolicy,
    #[serde(default)]
    pub external_share: ExternalShare,
    /// Domains a grantee e-mail may belong to and still count as internal.
    #[serde(default)]
    pub internal_domains: Vec<String>,
    #[serde(default)]
    pub audit: AuditPolicy,
    #[serde(default)]
    pub protection: ProtectionPolicy,
    /// Range-to-role rules (#3303): the write gate for a role the workbook
    /// marks read-only on a range. Reading the range is still a UI preview.
    #[serde(default)]
    pub range_access: Vec<super::enterprise_policy_access::RangeAccessRule>,
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub updated_by: Option<String>,
    /// Newest last; bounded by [`MAX_HISTORY_ENTRIES`].
    #[serde(default)]
    pub history: Vec<PolicyChange>,
    /// Server-side signed snapshot of the rules above (#3198). Server-owned:
    /// an incoming policy payload can never rewrite it.
    #[serde(default)]
    pub snapshot: Option<super::workbook_snapshot::WorkbookSnapshot>,
}

fn policy_version() -> u32 {
    POLICY_VERSION
}

impl Default for EnterprisePolicy {
    fn default() -> Self {
        Self {
            version: POLICY_VERSION,
            classification: ClassificationPolicy::default(),
            watermark: WatermarkPolicy::default(),
            external_share: ExternalShare::Allow,
            internal_domains: Vec::new(),
            audit: AuditPolicy::default(),
            protection: ProtectionPolicy::default(),
            range_access: Vec::new(),
            updated_at: None,
            updated_by: None,
            history: Vec::new(),
            snapshot: None,
        }
    }
}

/// The action a handler is about to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyAction<'a> {
    /// A cell write. `formatting` marks a presentation-only change, which the
    /// `format` allowance can permit on a protected range.
    WriteCell {
        row: u32,
        col: u32,
        formatting: bool,
    },
    /// An export/print of the workbook in `format`.
    Export { format: &'a str },
    /// A share grant. `external` is derived by the server from the request
    /// shape (an e-mail-only grantee is external), never from a client flag.
    Share { external: bool },
    /// Appending an audit entry with the given server timestamp.
    AppendAudit { at: DateTime<Utc> },
}

impl EnterprisePolicy {
    /// Accepts the preview's payload with defensive bounds, so a legacy or
    /// hand-written document cannot disable the audit trail by accident.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.version = POLICY_VERSION;
        self.audit.retention_days = self.audit.retention_days.clamp(1, MAX_RETENTION_DAYS);
        self.watermark.text = self.watermark.text.trim().to_string();
        self.protection.target = self.protection.target.trim().to_uppercase();
        self.range_access = self.normalized_range_access();
        self.internal_domains = normalize_domains(&self.internal_domains);
        trim_tail(&mut self.audit.entries, MAX_AUDIT_ENTRIES);
        trim_tail(&mut self.history, MAX_HISTORY_ENTRIES);
        self
    }

    /// Values a policy may not be persisted with. Checked before the policy is
    /// written, so a stored policy is always executable.
    pub fn validate(&self) -> Result<(), PolicyError> {
        if self.audit.retention_days == 0 || self.audit.retention_days > MAX_RETENTION_DAYS {
            return Err(PolicyError::unprocessable(
                codes::RETENTION_OUT_OF_RANGE,
                "The audit retention window must be between 1 and 3650 days",
            ));
        }
        if self.watermark.required && self.watermark.text.trim().is_empty() {
            return Err(PolicyError::unprocessable(
                codes::WATERMARK_TEXT_REQUIRED,
                "A required watermark needs a text",
            ));
        }
        if self.protection.locked
            && self.protection.scope == ProtectionScope::Range
            && parse_range(&self.protection.target).is_none()
        {
            return Err(PolicyError::unprocessable(
                codes::RANGE_TARGET_INVALID,
                "Range protection needs an A1 range such as A1:C10",
            ));
        }
        self.validate_range_access()?;
        if let Some(bad) = self
            .internal_domains
            .iter()
            .find(|domain| !valid_domain(domain))
        {
            log::debug!("policy rejected an internal domain: {bad}");
            return Err(PolicyError::unprocessable(
                codes::DOMAIN_INVALID,
                "An internal domain must look like example.com",
            ));
        }
        Ok(())
    }
}

pub(crate) fn trim_tail<T>(list: &mut Vec<T>, limit: usize) {
    if list.len() > limit {
        let drop = list.len() - limit;
        list.drain(0..drop);
    }
}

fn normalize_domains(domains: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for domain in domains {
        let clean = domain
            .trim()
            .trim_start_matches('@')
            .trim_start_matches("*.")
            .to_ascii_lowercase();
        if clean.is_empty() || out.iter().any(|seen| seen == &clean) {
            continue;
        }
        out.push(clean);
    }
    out
}

fn valid_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

#[cfg(test)]
#[path = "enterprise_policy_tests.rs"]
mod enterprise_policy_tests;
