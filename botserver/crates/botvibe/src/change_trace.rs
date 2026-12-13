//! #3588 — provenance for a production change: request → deploy → rollback.
//!
//! The deployment history already lives in `vibe_projects.payload.deployments`
//! and is read by `ProjectRegistry::list_deployments` (the deploy/version API).
//! This module is the offline validator for that trace: it needs no database,
//! no server and no Vibe VM, so CI can prove the chain rules on every PR.
//!
//! A *deploy* record carries the request provenance (`requested_env`, the
//! resolved `deploy_rev`, whether production was `approved`) and the release
//! target (`url`, `container`, `domain`). A *rollback* record names the deploy
//! it reverses in `rollback_of` (that record's `at` timestamp), so a reader can
//! walk request → deploy → rollback without guessing from timestamps.

use chrono::DateTime;
use serde::Serialize;
use serde_json::{json, Value};

/// Track value written by a successful deploy.
pub const TRACK_DEPLOY: &str = "ok";
/// Track value written by an operator rollback.
pub const TRACK_ROLLBACK: &str = "rollback";

/// One broken link in the trace. `code` is stable for tests and dashboards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TraceProblem {
    pub code: &'static str,
    pub at: String,
    pub detail: String,
}

/// Result of validating a history slice (newest first, as `list_deployments`
/// returns it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TraceReport {
    pub valid: bool,
    pub checked: usize,
    pub deploys: usize,
    pub rollbacks: usize,
    pub problems: Vec<TraceProblem>,
}

fn text(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn problem(code: &'static str, at: &str, detail: String) -> TraceProblem {
    TraceProblem {
        code,
        at: at.to_string(),
        detail,
    }
}

fn parse_at(value: &str) -> Option<DateTime<chrono::FixedOffset>> {
    DateTime::parse_from_rfc3339(value).ok()
}

/// Validate one rollback target before any redeploy side effect. The target
/// must be a recorded deploy for the same environment, never a rollback entry
/// (redeploying a rollback re-applies an unknown revision).
pub fn validate_rollback_target(target: &Value, env: &str) -> Result<(), String> {
    let track = text(target, "track");
    if track != TRACK_DEPLOY {
        return Err(format!(
            "rollback target is a '{track}' record, not a deploy; select the deployment it replaced"
        ));
    }
    let target_env = text(target, "env");
    if target_env != env {
        return Err(format!(
            "rollback target belongs to env '{target_env}', not '{env}'"
        ));
    }
    if text(target, "at").is_empty() {
        return Err("rollback target has no recorded timestamp".to_string());
    }
    Ok(())
}

/// Build the history record for a rollback. Both rollback paths (the
/// `publish/rollback` tool and the HTTP route) use this so the trace shape
/// cannot drift between them.
pub fn rollback_record(env: &str, target: &Value, index: usize) -> Value {
    let mut record = json!({
        "env": env,
        "at": chrono::Utc::now().to_rfc3339(),
        "url": text(target, "url"),
        "container": text(target, "container"),
        "domain": text(target, "domain"),
        "track": TRACK_ROLLBACK,
        "rollback_of": text(target, "at"),
        "to_index": index,
    });
    for key in ["deploy_rev", "requested_env"] {
        if let Some(value) = target.get(key).and_then(Value::as_str) {
            if !value.is_empty() {
                record[key] = json!(value);
            }
        }
    }
    record
}

/// Validate a deployment history slice. `rows` must be newest first (the
/// order `ProjectRegistry::list_deployments` produces).
pub fn validate_trace(rows: &[Value]) -> TraceReport {
    let mut problems: Vec<TraceProblem> = Vec::new();
    let mut deploys = 0usize;
    let mut rollbacks = 0usize;
    for (index, row) in rows.iter().enumerate() {
        let at = text(row, "at");
        let env = text(row, "env");
        let track = text(row, "track");
        if at.is_empty() {
            problems.push(problem(
                "missing_at",
                &at,
                "record has no timestamp".to_string(),
            ));
        }
        if env.is_empty() {
            problems.push(problem(
                "missing_env",
                &at,
                "record has no environment".to_string(),
            ));
        }
        if index > 0 {
            let newer = text(&rows[index - 1], "at");
            if let (Some(previous), Some(current)) = (parse_at(&newer), parse_at(&at)) {
                if current > previous {
                    problems.push(problem(
                        "history_out_of_order",
                        &at,
                        format!("record is newer than the row before it ({newer})"),
                    ));
                }
            }
        }
        match track.as_str() {
            TRACK_DEPLOY => {
                deploys += 1;
                if row.get("deploy_rev").is_none() {
                    problems.push(problem(
                        "missing_deploy_rev",
                        &at,
                        "deploy record does not name the revision it shipped".to_string(),
                    ));
                }
                if row.get("requested_env").is_none() {
                    problems.push(problem(
                        "missing_requested_env",
                        &at,
                        "deploy record does not carry the original request environment".to_string(),
                    ));
                }
                if env == "production"
                    && row.get("approved").and_then(Value::as_bool) != Some(true)
                {
                    problems.push(problem(
                        "production_not_approved",
                        &at,
                        "production deploy record does not carry an approval".to_string(),
                    ));
                }
            }
            TRACK_ROLLBACK => {
                rollbacks += 1;
                let target_at = text(row, "rollback_of");
                if target_at.is_empty() {
                    problems.push(problem(
                        "missing_rollback_of",
                        &at,
                        "rollback record does not name the deployment it reversed".to_string(),
                    ));
                    continue;
                }
                let target = rows
                    .iter()
                    .enumerate()
                    .skip(index + 1)
                    .find(|(_, candidate)| {
                        text(candidate, "at") == target_at && text(candidate, "env") == env
                    });
                match target {
                    None => problems.push(problem(
                        "rollback_target_missing",
                        &at,
                        format!("no older deploy record has timestamp '{target_at}'"),
                    )),
                    Some((_, candidate)) if text(candidate, "track") != TRACK_DEPLOY => {
                        problems.push(problem(
                            "rollback_target_not_deploy",
                            &at,
                            format!("'{target_at}' is not a deploy record"),
                        ));
                    }
                    Some(_) => {}
                }
            }
            other => problems.push(problem(
                "unknown_track",
                &at,
                format!("unknown deployment track '{other}'"),
            )),
        }
    }
    TraceReport {
        valid: problems.is_empty(),
        checked: rows.len(),
        deploys,
        rollbacks,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deploy(at: &str, env: &str, rev: &str) -> Value {
        json!({
            "env": env,
            "at": at,
            "url": "https://example.test/",
            "container": "c1",
            "domain": "",
            "track": TRACK_DEPLOY,
            "deploy_rev": rev,
            "requested_env": env,
            "approved": true,
        })
    }

    fn rollback(at: &str, env: &str, target: &str) -> Value {
        json!({
            "env": env,
            "at": at,
            "url": "https://example.test/",
            "container": "c1",
            "domain": "",
            "track": TRACK_ROLLBACK,
            "rollback_of": target,
            "to_index": 1,
        })
    }

    #[test]
    fn a_request_deploy_rollback_chain_is_valid() {
        let rows = vec![
            rollback(
                "2026-12-13T12:05:00+00:00",
                "production",
                "2026-12-13T12:00:00+00:00",
            ),
            deploy("2026-12-13T12:00:00+00:00", "production", "abc123"),
            deploy("2026-12-12T12:00:00+00:00", "production", "def456"),
        ];
        let report = validate_trace(&rows);
        assert!(report.valid, "{:?}", report.problems);
        assert_eq!(report.deploys, 2);
        assert_eq!(report.rollbacks, 1);
    }

    #[test]
    fn a_rollback_without_its_target_is_reported() {
        let rows = vec![
            rollback(
                "2026-12-13T12:05:00+00:00",
                "production",
                "2026-12-13T12:00:00+00:00",
            ),
            deploy("2026-12-13T11:00:00+00:00", "production", "abc123"),
        ];
        let report = validate_trace(&rows);
        assert!(!report.valid);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.code == "rollback_target_missing"));
    }

    #[test]
    fn a_rollback_cannot_target_another_rollback() {
        let rows = vec![
            rollback(
                "2026-12-13T12:05:00+00:00",
                "production",
                "2026-12-13T12:00:00+00:00",
            ),
            rollback(
                "2026-12-13T12:00:00+00:00",
                "production",
                "2026-12-13T11:00:00+00:00",
            ),
            deploy("2026-12-13T11:00:00+00:00", "production", "abc123"),
        ];
        let report = validate_trace(&rows);
        assert!(!report.valid);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.code == "rollback_target_not_deploy"));
    }

    #[test]
    fn a_deploy_without_request_provenance_is_reported() {
        let rows = vec![json!({
            "env": "production",
            "at": "2026-12-13T12:00:00+00:00",
            "track": TRACK_DEPLOY,
        })];
        let report = validate_trace(&rows);
        assert!(!report.valid);
        let codes: Vec<_> = report.problems.iter().map(|p| p.code).collect();
        assert!(codes.contains(&"missing_deploy_rev"));
        assert!(codes.contains(&"missing_requested_env"));
    }

    #[test]
    fn a_production_deploy_without_approval_is_reported() {
        let rows = vec![json!({
            "env": "production",
            "at": "2026-12-13T12:00:00+00:00",
            "track": TRACK_DEPLOY,
            "deploy_rev": "abc123",
            "requested_env": "production",
            "approved": false,
        })];
        let report = validate_trace(&rows);
        assert!(!report.valid);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.code == "production_not_approved"));
    }

    #[test]
    fn out_of_order_history_is_reported() {
        let rows = vec![
            deploy("2026-12-12T12:00:00+00:00", "production", "abc123"),
            deploy("2026-12-13T12:00:00+00:00", "production", "def456"),
        ];
        let report = validate_trace(&rows);
        assert!(!report.valid);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.code == "history_out_of_order"));
    }

    #[test]
    fn rollback_record_names_the_target_and_carries_its_revision() {
        let target = deploy("2026-12-13T12:00:00+00:00", "production", "abc123");
        let record = rollback_record("production", &target, 1);
        assert_eq!(record["track"], TRACK_ROLLBACK);
        assert_eq!(record["rollback_of"], "2026-12-13T12:00:00+00:00");
        assert_eq!(record["deploy_rev"], "abc123");
        assert_eq!(record["to_index"], 1);
    }

    #[test]
    fn rollback_target_must_be_a_deploy_in_the_same_env() {
        let deploy = deploy("2026-12-13T12:00:00+00:00", "production", "abc123");
        assert!(validate_rollback_target(&deploy, "production").is_ok());
        assert!(validate_rollback_target(&deploy, "staging").is_err());
        let rollback = rollback("2026-12-13T12:00:00+00:00", "production", "x");
        assert!(validate_rollback_target(&rollback, "production").is_err());
    }
}
