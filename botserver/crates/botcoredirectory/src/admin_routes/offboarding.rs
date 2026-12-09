//! #3154 — offboarding: close an account everywhere, in one audited run.
//!
//! The issue's criterion 7 asks for more than "hide the user": deactivate,
//! revoke tokens/sessions, and cut mail/Drive access, all recorded. Deleting the
//! local row (which `provisioning::deprovision_user` did) is the one thing an
//! auditor never wants, so deletion is an explicit choice: `keep_for_audit`
//! defaults to true and deactivation is the default action.
//!
//! The provider call goes **first**. If Zitadel refuses, the account is left
//! exactly as it was and the request fails, so an operator never sees
//! "offboarded" on an account that can still authenticate. Every following step
//! is best-effort and each outcome is reported individually — a mail row that
//! cannot be disabled must not hide the fact that the login is already closed.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use serde::Deserialize;
use std::sync::Arc;

use super::{error_body, gb_user, missing_directory, ApiError};

/// What the caller asked for.
#[derive(Debug, Clone, Deserialize)]
pub struct OffboardRequest {
    /// Free text recorded in the audit line.
    #[serde(default)]
    pub reason: Option<String>,
    /// `false` deletes the directory user; `true` (default) deactivates it.
    #[serde(default = "default_keep_for_audit")]
    pub keep_for_audit: bool,
}

fn default_keep_for_audit() -> bool {
    true
}

/// One closed door. Ordered: the identity provider first, then the local
/// account, then the sessions, then the services that hang off the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffboardingStep {
    DirectoryDeactivate,
    DirectoryDelete,
    DisableGbAccount,
    RevokeSessions,
    DisableMail,
}

impl OffboardingStep {
    pub fn name(self) -> &'static str {
        match self {
            Self::DirectoryDeactivate => "directory_deactivate",
            Self::DirectoryDelete => "directory_delete",
            Self::DisableGbAccount => "disable_gb_account",
            Self::RevokeSessions => "revoke_sessions",
            Self::DisableMail => "disable_mail",
        }
    }

    /// The provider call — the only step whose failure aborts the run.
    pub fn is_directory(self) -> bool {
        matches!(self, Self::DirectoryDeactivate | Self::DirectoryDelete)
    }
}

/// The plan for one offboarding run. Pure, so the ordering and the
/// keep-for-audit branch are testable without a directory.
pub fn plan(keep_for_audit: bool) -> Vec<OffboardingStep> {
    let directory = if keep_for_audit {
        OffboardingStep::DirectoryDeactivate
    } else {
        OffboardingStep::DirectoryDelete
    };
    vec![
        directory,
        OffboardingStep::DisableGbAccount,
        OffboardingStep::RevokeSessions,
        OffboardingStep::DisableMail,
    ]
}

/// `POST /api/directory/users/:id/offboard`
pub async fn offboard_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(request): Json<OffboardRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let directory_id = gb_user::validate_directory_id(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, error_body(&e)))?;
    let plan = plan(request.keep_for_audit);
    let reason = request
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .unwrap_or("no reason given");

    // Step 1 — the identity provider. A refusal aborts the run.
    let directory_step = plan
        .iter()
        .copied()
        .find(|step| step.is_directory())
        .ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                error_body("offboarding plan has no directory step"),
            )
        })?;
    let directory_outcome = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(missing_directory)?
            .lock()
            .await;
        match directory_step {
            OffboardingStep::DirectoryDeactivate => {
                crate::client::lifecycle::deactivate_user(&*auth_service, &directory_id).await
            }
            OffboardingStep::DirectoryDelete => {
                crate::client::lifecycle::delete_user(&*auth_service, &directory_id).await
            }
            OffboardingStep::DisableGbAccount
            | OffboardingStep::RevokeSessions
            | OffboardingStep::DisableMail => Err("not a directory step".to_string()),
        }
    };
    if let Err(refusal) = directory_outcome {
        crate::audit::record(
            "offboard_user",
            "admin",
            &directory_id,
            &format!("failed at {}: {refusal}", directory_step.name()),
        );
        return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
    }

    // Step 2..n — the local half. Best effort, reported per step.
    let gb_user_row = gb_user::resolve_gb_user(&state, &directory_id, None);
    let mut steps: Vec<serde_json::Value> = vec![serde_json::json!({
        "step": directory_step.name(),
        "outcome": "ok",
    })];

    match &gb_user_row {
        Ok(Some(row)) => {
            let disabled = gb_user::set_gb_active(&state, row.id, false);
            steps.push(serde_json::json!({
                "step": OffboardingStep::DisableGbAccount.name(),
                "outcome": outcome_label(&disabled),
            }));

            let revoked =
                crate::auth_routes::revoke_user_sessions(&directory_id, &row.email, None).await;
            steps.push(serde_json::json!({
                "step": OffboardingStep::RevokeSessions.name(),
                "outcome": "ok",
                "sessions_revoked": revoked,
            }));

            let mail = gb_user::disable_mail(&state, &row.email);
            steps.push(serde_json::json!({
                "step": OffboardingStep::DisableMail.name(),
                "outcome": outcome_label(&mail),
            }));
        }
        Ok(None) => {
            for step in [
                OffboardingStep::DisableGbAccount,
                OffboardingStep::RevokeSessions,
                OffboardingStep::DisableMail,
            ] {
                steps.push(serde_json::json!({
                    "step": step.name(),
                    "outcome": "skipped: no local account",
                }));
            }
        }
        Err(error) => {
            steps.push(serde_json::json!({
                "step": "local_account_lookup",
                "outcome": format!("failed: {error}"),
            }));
        }
    }

    let failures = steps
        .iter()
        .filter(|step| {
            step.get("outcome")
                .and_then(|value| value.as_str())
                .map(|outcome| outcome.starts_with("failed"))
                .unwrap_or(false)
        })
        .count();
    let summary = if failures == 0 {
        "ok".to_string()
    } else {
        format!("{failures} step(s) failed")
    };
    crate::audit::record(
        "offboard_user",
        "admin",
        &directory_id,
        &format!(
            "{summary}; kept_for_audit={}; reason={reason}",
            request.keep_for_audit
        ),
    );

    Ok(Json(serde_json::json!({
        "success": failures == 0,
        "user_id": directory_id,
        "kept_for_audit": request.keep_for_audit,
        "reason": reason,
        "steps": steps,
    })))
}

/// `Ok(0)` is a legitimate "nothing to change" (no mail account); keep the
/// label distinguishable from a failure.
fn outcome_label(result: &Result<usize, String>) -> String {
    match result {
        Ok(0) => "ok: nothing to change".to_string(),
        Ok(rows) => format!("ok: {rows} row(s)"),
        Err(error) => format!("failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeping_for_audit_deactivates_instead_of_deleting() {
        let steps = plan(true);
        assert_eq!(steps.first(), Some(&OffboardingStep::DirectoryDeactivate));
        assert!(!steps.contains(&OffboardingStep::DirectoryDelete));
    }

    #[test]
    fn deleting_is_only_reachable_on_an_explicit_choice() {
        let steps = plan(false);
        assert_eq!(steps.first(), Some(&OffboardingStep::DirectoryDelete));
        assert!(!steps.contains(&OffboardingStep::DirectoryDeactivate));
    }

    #[test]
    fn a_session_revoke_can_never_run_before_the_account_is_closed() {
        for keep in [true, false] {
            let steps = plan(keep);
            let account = steps
                .iter()
                .position(|s| *s == OffboardingStep::DisableGbAccount);
            let sessions = steps
                .iter()
                .position(|s| *s == OffboardingStep::RevokeSessions);
            assert!(account.is_some() && sessions.is_some());
            assert!(
                account < sessions,
                "the account must be disabled before its sessions are revoked"
            );
        }
    }

    #[test]
    fn the_default_request_keeps_the_record() {
        let request: OffboardRequest = serde_json::from_str("{}").unwrap_or(OffboardRequest {
            reason: None,
            keep_for_audit: false,
        });
        assert!(request.keep_for_audit, "deleting must be opt-in");
    }

    #[test]
    fn outcome_labels_distinguish_nothing_to_change_from_failure() {
        assert_eq!(outcome_label(&Ok(0)), "ok: nothing to change");
        assert_eq!(outcome_label(&Ok(2)), "ok: 2 row(s)");
        assert!(outcome_label(&Err("boom".to_string())).starts_with("failed"));
    }
}
