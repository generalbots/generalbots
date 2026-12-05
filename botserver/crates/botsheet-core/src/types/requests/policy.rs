//! Enterprise policy requests and the read-only review payload (#3197).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::super::enterprise_policy::{AuditEntry, EnterprisePolicy, PolicyChange};

/// `GET /api/sheet/policy?sheet_id=...`
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolicyQuery {
    /// The grid may post the literal id `current` before the first save.
    #[serde(default, alias = "id")]
    pub sheet_id: Option<String>,
}

/// `POST /api/sheet/policy`
///
/// The policy is accepted as raw JSON so an unknown enum value or a wrong type
/// answers with the machine-readable `policy_invalid` code instead of a generic
/// extractor rejection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyUpdateRequest {
    #[serde(alias = "id")]
    pub sheet_id: String,
    pub policy: serde_json::Value,
    /// Optional note stored verbatim in the change history.
    #[serde(default)]
    pub note: Option<String>,
}

/// `POST /api/sheet/policy/audit` — appends an audit entry. Identity and
/// timestamp are server-derived; `at` exists only so a test can prove the
/// retention window refuses an old entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyAuditRequest {
    #[serde(alias = "id")]
    pub sheet_id: String,
    pub kind: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub at: Option<DateTime<Utc>>,
}

/// `POST /api/sheet/policy/snapshot[/verify]` — the workbook whose rules are
/// signed or checked (#3198).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicySnapshotRequest {
    #[serde(alias = "id")]
    pub sheet_id: String,
}

/// Why a verification answered valid or invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SnapshotReason {
    /// The stored signature matches the current rules.
    Match,
    /// The rules changed since the snapshot was signed.
    Modified,
    /// The workbook has no snapshot yet.
    Missing,
}

/// `POST /api/sheet/policy/snapshot/verify` — the server's verdict, never a
/// browser-computed flag.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotVerification {
    pub sheet_id: String,
    pub valid: bool,
    pub reason: SnapshotReason,
    /// The snapshot record as stored, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored: Option<super::super::workbook_snapshot::WorkbookSnapshot>,
    /// Digest of the rules as they are now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_hash: Option<String>,
    pub checked_at: DateTime<Utc>,
}

/// The read-only review payload: the effective policy, its provenance and the
/// caller's ability to change it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyView {
    pub sheet_id: String,
    pub policy: EnterprisePolicy,
    /// Always "server": the policy is enforced by the handlers, not the browser.
    pub enforcement: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<String>,
    #[serde(default)]
    pub history: Vec<PolicyChange>,
    /// True only for the workbook owner, who is the policy administrator.
    pub can_edit: bool,
    /// Entries inside the retention window, newest last.
    #[serde(default)]
    pub audit: Vec<AuditEntry>,
}

impl PolicyView {
    #[must_use]
    pub fn new(sheet_id: &str, policy: EnterprisePolicy, can_edit: bool) -> Self {
        Self {
            sheet_id: sheet_id.to_string(),
            audit: policy.audit.entries.clone(),
            updated_at: policy.updated_at,
            updated_by: policy.updated_by.clone(),
            history: policy.history.clone(),
            policy,
            enforcement: "server".to_string(),
            can_edit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_review_payload_names_server_enforcement() {
        let view = PolicyView::new("s1", EnterprisePolicy::default(), true);
        assert_eq!(view.enforcement, "server");
        assert!(view.can_edit);
        assert_eq!(view.sheet_id, "s1");
    }

    #[test]
    fn the_query_accepts_the_grid_alias() {
        let query: PolicyQuery = match serde_json::from_str(r#"{"id":"current"}"#) {
            Ok(query) => query,
            Err(error) => {
                log::warn!("policy query parse failed: {error}");
                PolicyQuery::default()
            }
        };
        assert_eq!(query.sheet_id.as_deref(), Some("current"));
    }
}
