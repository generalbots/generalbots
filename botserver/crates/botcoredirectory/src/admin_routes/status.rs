//! #3154 — one place to see whether the directory is actually working.
//!
//! The existing `/api/directory/services/status` probes the *botserver's* own
//! port (its `base_url` is `http://localhost:<port>`), so it can report
//! `directory: true` while Zitadel is down — worse than no status at all.
//!
//! This endpoint reports the four facts the issue asks for, each measured where
//! it lives:
//!
//! * **reachability** — a real settings call through the directory client
//!   (which is also the effective password policy, so one round trip answers
//!   both questions);
//! * **PAT age** — the mtime of `conf/directory/admin-pat.txt`, the credential
//!   the installer writes and nothing rotates;
//! * **last sync** — the newest directory write this process performed, from
//!   the audit ring;
//! * **the group → role map** — how many groups can grant a role, and which.

use axum::extract::State;
use axum::Json;
use botcore::shared::state::AppState;
use std::sync::Arc;

use super::policy::PasswordPolicy;

/// The PAT file the installer writes (`register_directory.rs`). Only its age is
/// reported — never the token.
const PAT_RELATIVE_PATH: &str = "conf/directory/admin-pat.txt";

/// `GET /api/directory/status`
pub async fn directory_status(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let configured = state.auth_service.is_some();
    let (api_url, reachable, complexity, error) = match state.auth_service.as_ref() {
        None => (
            String::new(),
            false,
            None,
            Some("the directory client is not configured on this server".to_string()),
        ),
        Some(service) => {
            let guard = service.lock().await;
            let api_url = guard.api_url();
            let payload = guard
                .http_get(format!("{api_url}/v2/settings/password/complexity"))
                .await;
            drop(guard);
            match payload {
                Ok(value) => (api_url, true, PasswordPolicy::from_directory_json(&value), None),
                Err(e) => (api_url, false, None, Some(e)),
            }
        }
    };

    let map = crate::rbac_mapping::GroupRoleMap::deployment_map(&state.conn);
    let pat = pat_age_seconds();

    Json(serde_json::json!({
        "success": true,
        "directory": {
            "configured": configured,
            "reachable": reachable,
            "url": api_url,
            "error": error,
            "password_policy": complexity,
        },
        "credential": {
            "pat_present": pat.is_some(),
            "pat_age_seconds": pat,
            "note": "a long-lived PAT is a rotation candidate; the age is reported, the token never is",
        },
        "group_role_map": {
            "source": "bot_configuration_settings_over_code_table",
            "settings_key_prefix": crate::rbac_settings::SETTINGS_KEY_PREFIX,
            "entries": map.len(),
            "pairs": map.pairs(),
            "unmapped_groups_grant_nothing": true,
        },
        "audit": {
            "recent_writes": crate::audit::recent(20),
            "buffered": crate::audit::count(),
            "durable": false,
            "note": "the ring is in-process; a durable directory_audit_log table is not in the schema yet",
        },
    }))
}

/// Age of the admin PAT file in seconds, or `None` when it is absent.
fn pat_age_seconds() -> Option<i64> {
    let path = std::path::Path::new(&botcore::shared::utils::get_stack_path())
        .join(PAT_RELATIVE_PATH);
    pat_age_seconds_at(&path)
}

/// The measurable part of [`pat_age_seconds`], so the absent/present branches
/// are testable without touching the real stack.
fn pat_age_seconds_at(path: &std::path::Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let age = std::time::SystemTime::now().duration_since(modified).ok()?;
    i64::try_from(age.as_secs()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_pat_file_reports_no_age_instead_of_a_zero() {
        let path = std::env::temp_dir().join("gb3154-absent-admin-pat.txt");
        assert_eq!(pat_age_seconds_at(&path), None);
    }

    #[test]
    fn a_present_pat_file_reports_a_non_negative_age() {
        let path = std::env::temp_dir().join("gb3154-present-admin-pat.txt");
        if let Err(error) = std::fs::write(&path, "not-a-token") {
            // A read-only temp dir is a harness problem, not a product bug.
            log::debug!("pat age test skipped: {error}");
            return;
        }
        let age = pat_age_seconds_at(&path);
        if let Err(error) = std::fs::remove_file(&path) {
            log::debug!("pat age test cleanup: {error}");
        }
        assert!(matches!(age, Some(seconds) if seconds >= 0), "got {age:?}");
    }

    #[test]
    fn the_pat_path_is_relative_to_the_stack() {
        assert!(!PAT_RELATIVE_PATH.starts_with('/'));
        assert!(PAT_RELATIVE_PATH.ends_with("admin-pat.txt"));
    }
}
