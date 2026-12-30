//! Q05 (#4721) — runtime release enforcement for Docs Rust writers.
//!
//! The release matrix names `docs/save` (renderer `docs-docx-patch`) as the
//! first opt-in test-tenant writer candidate and the only wired Rust row. The
//! story-patch handler calls this gate before admitting or writing anything.
//! Enforcement is fail-closed by default: an unconfigured process has no
//! feature/opt-in flag enabled, so it refuses with a typed JSON response
//! instead of bypassing the gate. Legacy routes are never called as a hidden
//! fallback. The normal `/api/docs/save` route stays the `legacy_stable` path
//! and is intentionally not blocked by rollback or invalid rollout config.

use axum::http::StatusCode;
use axum::Json;
use botsecurity_core::office_release_gates::{
    decide, OfficeFormat, OfficeOperation, ReleaseDecision, ReleaseRefusal, ReleaseRoute,
    MPP_NATIVE_WRITE_CODE, NATIVE_WRITE_DISABLED_CODE, OUTPUT_FORMAT_MISMATCH_CODE,
    UNKNOWN_OUTPUT_CODE,
};
use botsecurity_core::office_release_rollout::{
    enforce_rust_write, ResolvedRolloutPolicy, CONFIG_INVALID_CODE, ROLLBACK_CODE,
    SHADOW_READ_ONLY_CODE,
};
use serde_json::{json, Value};

use crate::state::DocState;

fn active_rollout(state: &DocState) -> ResolvedRolloutPolicy {
    if let Some(rollout) = state.release_rollout_override.clone() {
        return rollout;
    }
    ResolvedRolloutPolicy::from_env()
}

fn refusal_status(code: &str) -> StatusCode {
    match code {
        CONFIG_INVALID_CODE | ROLLBACK_CODE | "office_release_policy_not_fail_closed" => {
            StatusCode::CONFLICT
        }
        _ => StatusCode::FORBIDDEN,
    }
}

fn refusal_message(code: &str) -> &'static str {
    match code {
        SHADOW_READ_ONLY_CODE => "Shadow mode is read-only and cannot perform an Office write",
        ROLLBACK_CODE => "Office release rollback is active; the new Rust writer is stopped",
        CONFIG_INVALID_CODE => {
            "Office release configuration is invalid; new Rust writes fail closed"
        }
        "office_release_feature_disabled" => "The Rust Office writer feature flag is not enabled",
        "office_release_opt_in_required" | "office_release_opt_in_missing" => {
            "The Rust Office test-tenant opt-in is not enabled"
        }
        "office_release_shadow_disabled" => "The Rust Office shadow comparison is not enabled",
        "office_release_tenant_required" => "A tenant id is required for the opt-in writer",
        "office_release_tenant_not_opted_in" => {
            "This tenant is not opted in for the Rust Office writer"
        }
        "office_release_unsupported" | "office_release_disabled" => {
            "The Rust Office capability is unsupported or disabled"
        }
        "office_release_legacy_unsupported" => {
            "The legacy route does not implement this Office operation"
        }
        "office_release_unknown_format"
        | "office_release_unknown_operation"
        | "office_release_unknown_capability"
        | "office_release_ambiguous_capability" => {
            "The Office release capability was not recognized"
        }
        "office_release_policy_not_fail_closed" => {
            "The Office release policy is not fail-closed; new Rust writes are refused"
        }
        "office_release_write_not_allowed" => {
            "This Office operation is not a permitted Rust write"
        }
        MPP_NATIVE_WRITE_CODE => {
            "Native Microsoft Project (.mpp) writing is disabled; export Project XML instead"
        }
        NATIVE_WRITE_DISABLED_CODE => {
            "Native writing for this Office format is disabled; use the supported modern format"
        }
        UNKNOWN_OUTPUT_CODE => {
            "The requested output format is not declared in the native-write capability table"
        }
        OUTPUT_FORMAT_MISMATCH_CODE => {
            "The requested output format does not belong to this Office app"
        }
        _ => "The new Rust Office write was refused by the release policy",
    }
}

fn refusal_response(
    format: OfficeFormat,
    operation: OfficeOperation,
    requested_output: Option<&str>,
    tenant_id: Option<&str>,
    rollout: &ResolvedRolloutPolicy,
    refusal: ReleaseRefusal,
) -> (StatusCode, Json<Value>) {
    let legacy = decide(
        format,
        operation,
        ReleaseRoute::Legacy,
        requested_output,
        &rollout.context(tenant_id),
    );
    let (legacy_route_available, legacy_route) = match legacy {
        ReleaseDecision::Allow(grant) | ReleaseDecision::Shadow(grant) => {
            (grant.write_allowed, Some(grant.route))
        }
        ReleaseDecision::Refuse(_) => (false, None),
    };
    let status = refusal_status(refusal.code);
    (
        status,
        Json(json!({
            "error": refusal_message(refusal.code),
            "code": refusal.code,
            "route": refusal.route,
            "fallback_allowed": refusal.fallback_allowed,
            "config_valid": rollout.config_valid,
            "rollback_active": rollout.rollback_active,
            "legacy_route_available": legacy_route_available,
            "legacy_route": legacy_route,
        })),
    )
}

fn synthetic_refusal(code: &'static str, route: String) -> ReleaseRefusal {
    ReleaseRefusal {
        code,
        route,
        reason: refusal_message(code).to_string(),
        fallback_allowed: false,
    }
}

pub(super) fn enforce_with_rollout(
    format: OfficeFormat,
    operation: OfficeOperation,
    requested_output: Option<&str>,
    tenant_id: Option<&str>,
    rollout: &ResolvedRolloutPolicy,
) -> Result<(), (StatusCode, Json<Value>)> {
    let decision = enforce_rust_write(format, operation, requested_output, tenant_id, rollout);
    match decision {
        ReleaseDecision::Allow(grant) if grant.write_allowed => Ok(()),
        ReleaseDecision::Allow(grant) => Err(refusal_response(
            format,
            operation,
            requested_output,
            tenant_id,
            rollout,
            synthetic_refusal("office_release_write_not_allowed", grant.route),
        )),
        ReleaseDecision::Shadow(grant) => Err(refusal_response(
            format,
            operation,
            requested_output,
            tenant_id,
            rollout,
            synthetic_refusal(SHADOW_READ_ONLY_CODE, grant.route),
        )),
        ReleaseDecision::Refuse(refusal) => Err(refusal_response(
            format,
            operation,
            requested_output,
            tenant_id,
            rollout,
            refusal,
        )),
    }
}

pub(super) fn enforce_rust_writer(
    state: &DocState,
    format: OfficeFormat,
    operation: OfficeOperation,
    requested_output: Option<&str>,
    tenant_id: Option<&str>,
) -> Result<(), (StatusCode, Json<Value>)> {
    let rollout = active_rollout(state);
    enforce_with_rollout(format, operation, requested_output, tenant_id, &rollout)
}

/// Enforce the `docs/save` opt-in writer row before a story patch mutates any
/// object. `DocState::bucket_name` is the tenant/bot boundary used by the
/// release allowlist.
pub(super) fn enforce_docs_story_patch(
    state: &DocState,
) -> Result<(), (StatusCode, Json<Value>)> {
    enforce_rust_writer(
        state,
        OfficeFormat::Docs,
        OfficeOperation::Save,
        Some("docx"),
        Some(state.bucket_name.as_str()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_core::office_release_gates::OPT_IN_TENANTS_ENV;
    use botsecurity_core::office_release_rollout::ROLLBACK_ENV;

    const FEATURE: &str = "GB_OFFICE_RELEASE_DOCS_SAVE";
    const OPT_IN: &str = "GB_OFFICE_RELEASE_DOCS_SAVE_TEST_TENANTS";

    fn opted_in_pairs() -> Vec<(String, String)> {
        vec![
            (FEATURE.to_string(), "true".to_string()),
            (OPT_IN.to_string(), "1".to_string()),
            (OPT_IN_TENANTS_ENV.to_string(), "tenant-a".to_string()),
        ]
    }

    #[test]
    fn shadow_write_is_refused_with_typed_response() {
        let rollout = ResolvedRolloutPolicy::from_pairs(vec![
            (
                "GB_OFFICE_RELEASE_SHEETS_SAVE".to_string(),
                "true".to_string(),
            ),
            (
                "GB_OFFICE_RELEASE_SHEETS_SAVE_SHADOW".to_string(),
                "true".to_string(),
            ),
        ]);
        let (status, Json(body)) = enforce_with_rollout(
            OfficeFormat::Sheets,
            OfficeOperation::Save,
            Some("xlsx"),
            None,
            &rollout,
        )
        .expect_err("shadow mode must never write");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], json!(SHADOW_READ_ONLY_CODE));
        assert_eq!(body["fallback_allowed"], json!(false));
        assert_eq!(body["legacy_route_available"], json!(true));
        assert_eq!(body["legacy_route"], json!("/api/sheet/save"));
    }

    #[test]
    fn rollback_refuses_docs_save_and_reports_legacy_route_available() {
        let mut pairs = opted_in_pairs();
        pairs.push((ROLLBACK_ENV.to_string(), "1".to_string()));
        let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
        let (status, Json(body)) = enforce_with_rollout(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-a"),
            &rollout,
        )
        .expect_err("rollback must stop the new Rust writer");
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], json!(ROLLBACK_CODE));
        assert_eq!(body["fallback_allowed"], json!(false));
        assert_eq!(body["legacy_route_available"], json!(true));
        assert_eq!(body["legacy_route"], json!("/api/docs/save"));
        assert!(decide(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            ReleaseRoute::Legacy,
            Some("docx"),
            &rollout.context(Some("tenant-a")),
        )
        .write_allowed());
    }

    #[test]
    fn allowed_opt_in_tenant_passes_and_other_tenants_are_refused() {
        let rollout = ResolvedRolloutPolicy::from_pairs(opted_in_pairs());
        assert!(enforce_with_rollout(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-a"),
            &rollout,
        )
        .is_ok());
        let (status, Json(body)) = enforce_with_rollout(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-b"),
            &rollout,
        )
        .expect_err("non-allowlisted tenant must be refused");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], json!("office_release_tenant_not_opted_in"));
        assert_eq!(body["legacy_route_available"], json!(true));
        let (status, Json(body)) = enforce_with_rollout(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            None,
            &rollout,
        )
        .expect_err("missing tenant must be refused");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], json!("office_release_tenant_required"));
    }

    #[test]
    fn invalid_config_fails_closed_and_keeps_legacy_available() {
        let mut pairs = opted_in_pairs();
        pairs.push((
            "GB_OFFICE_RELEASE_UNKNOWN_WRITER".to_string(),
            "true".to_string(),
        ));
        let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
        let (status, Json(body)) = enforce_with_rollout(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-a"),
            &rollout,
        )
        .expect_err("invalid rollout config must refuse new writes");
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], json!(CONFIG_INVALID_CODE));
        assert_eq!(body["fallback_allowed"], json!(false));
        assert_eq!(body["legacy_route_available"], json!(true));
        assert_eq!(body["legacy_route"], json!("/api/docs/save"));
        assert!(decide(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            ReleaseRoute::Legacy,
            Some("docx"),
            &rollout.context(Some("tenant-a")),
        )
        .write_allowed());
    }

    #[test]
    fn mpp_native_write_refusal_is_typed_and_keeps_xml_legacy_route() -> Result<(), String> {
        let rollout = ResolvedRolloutPolicy::default();
        let refusal = enforce_with_rollout(
            OfficeFormat::Project,
            OfficeOperation::Export,
            Some("mpp"),
            None,
            &rollout,
        );
        let (status, Json(body)) = match refusal {
            Err(error) => error,
            Ok(()) => return Err("native MPP writing must stay disabled".to_string()),
        };
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], json!(MPP_NATIVE_WRITE_CODE));
        assert_eq!(body["fallback_allowed"], json!(false));
        assert_eq!(body["legacy_route_available"], json!(false));
        assert_eq!(body["legacy_route"], json!(null));
        let Some(message) = body["error"].as_str() else {
            return Err("refusal body missing error message".to_string());
        };
        assert!(message.contains("disabled") && message.contains("Project XML"));
        assert!(decide(
            OfficeFormat::Project,
            OfficeOperation::Export,
            ReleaseRoute::Legacy,
            Some("xml"),
            &rollout.context(None),
        )
        .write_allowed());
        Ok(())
    }

    #[test]
    fn unconfigured_default_rollout_refuses_new_docs_write_without_fallback() {
        let rollout = ResolvedRolloutPolicy::default();
        let (status, Json(body)) = enforce_with_rollout(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-a"),
            &rollout,
        )
        .expect_err("unconfigured rollout must fail closed for the new writer");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], json!("office_release_feature_disabled"));
        assert_eq!(body["fallback_allowed"], json!(false));
        assert_eq!(body["legacy_route_available"], json!(true));
        assert_eq!(body["legacy_route"], json!("/api/docs/save"));
        assert!(decide(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            ReleaseRoute::Legacy,
            Some("docx"),
            &rollout.context(Some("tenant-a")),
        )
        .write_allowed());
    }

    #[test]
    fn disabled_unknown_and_mismatched_outputs_are_typed_refusals() {
        let rollout = ResolvedRolloutPolicy::default();
        for (output, code) in [
            ("doc", NATIVE_WRITE_DISABLED_CODE),
            ("mpp", MPP_NATIVE_WRITE_CODE),
            ("pdf", UNKNOWN_OUTPUT_CODE),
            ("xlsx", OUTPUT_FORMAT_MISMATCH_CODE),
        ] {
            let (status, Json(body)) = enforce_with_rollout(
                OfficeFormat::Docs,
                OfficeOperation::Save,
                Some(output),
                Some("tenant-a"),
                &rollout,
            )
            .expect_err("unsupported output must be refused");
            assert_eq!(status, StatusCode::FORBIDDEN, "{output}");
            assert_eq!(body["code"], json!(code), "{output}");
            assert_eq!(body["fallback_allowed"], json!(false), "{output}");
        }
    }
}
