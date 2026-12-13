//! #3577 — a versioned audit contract for privileged changes.
//!
//! The admin trail in [`crate::audit_log`] answers "who changed what, when and
//! with which result". This module defines the *shape* of a privileged change so
//! that a reviewer can reconstruct the decision without the event becoming a
//! copy of the protected data:
//!
//! * `version` — the contract revision, so an old row stays readable after the
//!   shape changes;
//! * `actor` — the acting class and id, never the acted-on user's payload;
//! * `object` — the target type and id;
//! * `decision` and `outcome` — whether the change was allowed and whether it
//!   was only attempted, completed, refused, failed or rolled back;
//! * `revision` and `diff` — the object revision and the *names* of the fields
//!   that changed. No field value is stored, so a credential or document body
//!   cannot leak through the diff;
//! * `note` — short operator prose, passed through the shared redactor.
//!
//! [`record_change_event`] returns an error when the event store is
//! unavailable, letting a high-impact caller refuse the change instead of
//! mutating without a trail.

use std::sync::Arc;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audit_log_redaction::redact_details;

/// Revision of the event envelope written by this module.
pub const AUDIT_EVENT_VERSION: u16 = 1;

/// Longest action/scope/target label kept in the envelope.
const MAX_LABEL_LEN: usize = 120;
/// Longest free-form note kept in the envelope.
const MAX_NOTE_LEN: usize = 240;
/// Most changed-field names kept per diff category.
const MAX_DIFF_FIELDS: usize = 32;

/// The class of principal that attempted a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorClass {
    User,
    Admin,
    Service,
    Bot,
    System,
    Anonymous,
}

impl ActorClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Admin => "admin",
            Self::Service => "service",
            Self::Bot => "bot",
            Self::System => "system",
            Self::Anonymous => "anonymous",
        }
    }

    /// Classifies an authenticated principal without trusting request text.
    #[must_use]
    pub fn from_user(user: &AuthenticatedUser) -> Self {
        if user.is_admin() {
            Self::Admin
        } else if user.is_service() {
            Self::Service
        } else if user.is_bot() {
            Self::Bot
        } else if user.is_authenticated() {
            Self::User
        } else {
            Self::Anonymous
        }
    }
}

/// Authorization decision attached to the change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Deny,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
}

/// Lifecycle of the change. `Attempted` is deliberately distinct from
/// `Completed`, so an audit reader can tell a refused or interrupted request
/// from a mutation that actually happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Attempted,
    Completed,
    Refused,
    Failed,
    RolledBack,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Attempted => "attempted",
            Self::Completed => "completed",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::RolledBack => "rolled_back",
        }
    }

    /// Only a completed change is a success for the legacy
    /// `audit_log.outcome_success` column.
    #[must_use]
    pub fn succeeded(self) -> bool {
        matches!(self, Self::Completed)
    }

    fn risk_level(self) -> &'static str {
        match self {
            Self::Completed | Self::Attempted => "info",
            Self::RolledBack => "warning",
            Self::Refused | Self::Failed => "high",
        }
    }
}

/// Field names (never values) whose content changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSummary {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
}

impl DiffSummary {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn added(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.added = sanitise_fields(fields);
        self
    }

    #[must_use]
    pub fn changed(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.changed = sanitise_fields(fields);
        self
    }

    #[must_use]
    pub fn removed(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.removed = sanitise_fields(fields);
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }

    /// Total number of field names, bounded by [`MAX_DIFF_FIELDS`].
    #[must_use]
    pub fn field_count(&self) -> usize {
        self.added.len() + self.changed.len() + self.removed.len()
    }
}

fn sanitise_fields(
    fields: impl IntoIterator<Item = impl Into<String>>,
) -> Vec<String> {
    fields
        .into_iter()
        .map(|field| sanitise_label(&field.into()))
        .filter(|field| !field.is_empty())
        .take(MAX_DIFF_FIELDS)
        .collect()
}

fn sanitise_label(label: &str) -> String {
    let redacted = redact_details(label);
    redacted.chars().take(MAX_LABEL_LEN).collect()
}

fn sanitise_note(note: &str) -> String {
    let redacted = redact_details(note);
    redacted.chars().take(MAX_NOTE_LEN).collect()
}

/// One privileged change to record.
pub struct ChangeEvent<'a> {
    pub action: &'a str,
    pub actor_class: ActorClass,
    pub actor_id: Uuid,
    /// Tenant/workspace/policy scope the actor was authorised for.
    pub authorized_scope: Option<&'a str>,
    pub target_type: &'a str,
    pub target_id: Option<Uuid>,
    pub decision: Decision,
    pub outcome: Outcome,
    /// Version of the policy that allowed the change.
    pub policy_revision: Option<u32>,
    /// Version of the changed object, when it has one.
    pub revision: Option<u64>,
    pub diff: Option<DiffSummary>,
    pub correlation_id: Option<Uuid>,
    pub note: Option<&'a str>,
}

impl<'a> ChangeEvent<'a> {
    /// Renders the versioned, audit-safe JSON stored in `audit_log.details`.
    #[must_use]
    pub fn to_details(&self) -> String {
        let diff = self.diff.as_ref().map(|summary| DiffSummary {
            added: summary.added.clone(),
            changed: summary.changed.clone(),
            removed: summary.removed.clone(),
        });
        let payload = serde_json::json!({
            "v": AUDIT_EVENT_VERSION,
            "action": sanitise_label(self.action),
            "actor_class": self.actor_class.as_str(),
            "authorized_scope": self.authorized_scope.map(sanitise_label),
            "object": {
                "type": sanitise_label(self.target_type),
                "id": self.target_id,
            },
            "decision": self.decision.as_str(),
            "outcome": self.outcome.as_str(),
            "policy_revision": self.policy_revision,
            "revision": self.revision,
            "diff": diff,
            "correlation_id": self.correlation_id,
            "note": self.note.map(sanitise_note),
        });

        match serde_json::to_string(&payload) {
            Ok(json) => json,
            Err(e) => {
                // The payload only contains strings, integers and UUIDs, so
                // this is unreachable in practice; keep a valid minimal
                // envelope rather than dropping the event.
                log::error!("audit: could not serialise change event: {e}");
                format!(
                    "{{\"v\":{AUDIT_EVENT_VERSION},\"action\":\"{}\",\"actor_class\":\"{}\",\"decision\":\"{}\",\"outcome\":\"{}\"}}",
                    sanitise_label(self.action),
                    self.actor_class.as_str(),
                    self.decision.as_str(),
                    self.outcome.as_str()
                )
            }
        }
    }
}

/// Reads the contract revision from stored details, or `None` for a legacy
/// human-readable note.
#[must_use]
pub fn event_version(details: &str) -> Option<u16> {
    let value: serde_json::Value = serde_json::from_str(details).ok()?;
    let version = value.get("v")?.as_u64()?;
    u16::try_from(version).ok()
}

/// Resolves the actor identity for a handler that may or may not have an
/// authenticated principal attached.
#[must_use]
pub fn actor_identity(user: Option<&AuthenticatedUser>) -> (ActorClass, Uuid) {
    match user {
        Some(user) => (ActorClass::from_user(user), user.user_id),
        None => (ActorClass::Anonymous, Uuid::nil()),
    }
}

/// The audit store did not accept the event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditUnavailable;

impl std::fmt::Display for AuditUnavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("audit storage is unavailable")
    }
}

impl std::error::Error for AuditUnavailable {}

/// Records one privileged change. A caller that treats the change as
/// high-impact MUST propagate the error and refuse the mutation; a best-effort
/// caller can use [`record_change_best_effort`].
pub fn record_change_event(
    state: &Arc<AppState>,
    event: ChangeEvent<'_>,
) -> Result<(), AuditUnavailable> {
    let details = event.to_details();
    crate::audit_log::persist_event(
        state,
        crate::audit_log::AuditRow {
            event_type: "privileged_change",
            actor_type: event.actor_class.as_str(),
            actor_id: event.actor_id,
            action: event.action,
            target_type: Some(event.target_type),
            target_id: event.target_id,
            success: event.outcome.succeeded(),
            details: Some(&details),
            risk_level: event.outcome.risk_level(),
        },
    )
    .map_err(|_| AuditUnavailable)
}

/// Records a change and logs (without values) when storage is unavailable.
/// Returns whether the event was persisted.
pub fn record_change_best_effort(state: &Arc<AppState>, event: ChangeEvent<'_>) -> bool {
    let action = event.action.to_string();
    match record_change_event(state, event) {
        Ok(()) => true,
        Err(_) => {
            log::error!("audit: privileged change not persisted ({action})");
            false
        }
    }
}

#[cfg(test)]
#[path = "audit_contract_tests.rs"]
mod tests;
