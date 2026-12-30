//! Focused #4721 (Q05) runtime rollout config and enforcement tests.

use super::*;

use crate::office_release_gates::{capabilities_json, capabilities_json_with_rollout, decide};
use serde_json::json;

fn row_flags(
    format: OfficeFormat,
    operation: OfficeOperation,
) -> (String, Option<String>, Option<String>) {
    let row = policy()
        .capabilities
        .iter()
        .find(|row| row.format == format && row.operation == operation)
        .expect("capability row");
    (
        row.rust.feature_flag.clone(),
        row.rust.opt_in_flag.clone(),
        row.rust.shadow_flag.clone(),
    )
}

fn opted_in_pairs(format: OfficeFormat, operation: OfficeOperation) -> Vec<(String, String)> {
    let (feature, opt_in, _) = row_flags(format, operation);
    vec![
        (feature, "true".to_string()),
        (opt_in.expect("opt-in flag"), "1".to_string()),
        (OPT_IN_TENANTS_ENV.to_string(), "tenant-test".to_string()),
    ]
}

fn refusal_code(decision: ReleaseDecision) -> &'static str {
    match decision {
        ReleaseDecision::Refuse(refusal) => refusal.code,
        other => panic!("expected refusal, got {other:?}"),
    }
}

#[test]
fn malformed_boolean_config_fails_closed_without_leaking_raw_value() {
    let (feature, opt_in, _) = row_flags(OfficeFormat::Docs, OfficeOperation::Save);
    let rollout = ResolvedRolloutPolicy::from_pairs(vec![
        (feature.clone(), "yes".to_string()),
        (opt_in.expect("opt-in flag"), "1".to_string()),
        (OPT_IN_TENANTS_ENV.to_string(), "tenant-test".to_string()),
    ]);
    assert!(!rollout.config_valid);
    assert!(rollout.malformed_keys.contains(&feature));
    assert_eq!(rollout.preflight_refusal_code(), Some(CONFIG_INVALID_CODE));
    let decision = enforce_rust_write(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        Some("docx"),
        Some("tenant-test"),
        &rollout,
    );
    let ReleaseDecision::Refuse(refusal) = decision else {
        panic!("malformed config must refuse new Rust writes");
    };
    assert_eq!(refusal.code, CONFIG_INVALID_CODE);
    assert!(!refusal.fallback_allowed);
    let value = rollout.to_json();
    assert_eq!(value["config_valid"], json!(false));
    assert_eq!(value["refusal_code"], json!(CONFIG_INVALID_CODE));
    assert_eq!(value["live_proof"], json!("not-run"));
    assert!(
        !value.to_string().contains("yes"),
        "raw malformed config values must not be echoed"
    );
}

#[test]
fn unknown_release_flags_fail_closed_but_legacy_route_stays_allowed() {
    let mut pairs = opted_in_pairs(OfficeFormat::Docs, OfficeOperation::Save);
    pairs.push((
        "GB_OFFICE_RELEASE_UNKNOWN_WRITE".to_string(),
        "1".to_string(),
    ));
    let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
    assert!(!rollout.config_valid);
    assert!(rollout
        .unknown_flags
        .contains("GB_OFFICE_RELEASE_UNKNOWN_WRITE"));
    assert!(rollout.malformed_keys.is_empty());
    assert_eq!(
        refusal_code(enforce_rust_write(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-test"),
            &rollout,
        )),
        CONFIG_INVALID_CODE
    );
    let legacy = decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Legacy,
        Some("docx"),
        &rollout.context(Some("tenant-test")),
    );
    assert!(legacy.is_allowed(), "legacy route must remain available");
    assert!(legacy.write_allowed());
}

#[test]
fn unknown_and_missing_tenants_are_refused_and_allowlist_is_redacted() {
    let rollout = ResolvedRolloutPolicy::from_pairs(opted_in_pairs(
        OfficeFormat::Docs,
        OfficeOperation::Save,
    ));
    assert!(rollout.config_valid);
    let allowed = enforce_rust_write(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        Some("docx"),
        Some("tenant-test"),
        &rollout,
    );
    let ReleaseDecision::Allow(grant) = allowed else {
        panic!("allowlisted opted-in test tenant must be allowed");
    };
    assert_eq!(grant.mode, "opt_in_test_tenants");
    assert!(grant.write_allowed);
    assert_eq!(
        refusal_code(enforce_rust_write(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-unknown"),
            &rollout,
        )),
        "office_release_tenant_not_opted_in"
    );
    assert_eq!(
        refusal_code(enforce_rust_write(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            None,
            &rollout,
        )),
        "office_release_tenant_required"
    );
    let value = rollout.to_json();
    assert_eq!(value["opted_in_tenant_count"], json!(1));
    assert_eq!(value["tenant_allowlist_configured"], json!(true));
    assert!(
        !value.to_string().contains("tenant-test"),
        "tenant allowlist ids must not be exposed through /api/product"
    );

    let mut malformed_pairs = opted_in_pairs(OfficeFormat::Docs, OfficeOperation::Save);
    malformed_pairs.retain(|(key, _)| key.as_str() != OPT_IN_TENANTS_ENV);
    malformed_pairs.push((
        OPT_IN_TENANTS_ENV.to_string(),
        "tenant-a, bad tenant".to_string(),
    ));
    let malformed = ResolvedRolloutPolicy::from_pairs(malformed_pairs);
    assert!(!malformed.config_valid);
    assert!(malformed.malformed_keys.contains(OPT_IN_TENANTS_ENV));
    assert_eq!(
        refusal_code(enforce_rust_write(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-a"),
            &malformed,
        )),
        CONFIG_INVALID_CODE
    );
}

#[test]
fn rollback_switch_stops_new_rust_writes_immediately() {
    let ready = ResolvedRolloutPolicy::from_pairs(opted_in_pairs(
        OfficeFormat::Docs,
        OfficeOperation::Save,
    ));
    assert!(ready.config_valid);
    assert!(enforce_rust_write(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        Some("docx"),
        Some("tenant-test"),
        &ready,
    )
    .write_allowed());

    let mut rollback_pairs = opted_in_pairs(OfficeFormat::Docs, OfficeOperation::Save);
    rollback_pairs.push((ROLLBACK_ENV.to_string(), "1".to_string()));
    let rollback = ResolvedRolloutPolicy::from_pairs(rollback_pairs);
    assert!(rollback.config_valid);
    assert!(rollback.rollback_active);
    assert_eq!(rollback.preflight_refusal_code(), Some(ROLLBACK_CODE));
    let decision = enforce_rust_write(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        Some("docx"),
        Some("tenant-test"),
        &rollback,
    );
    let ReleaseDecision::Refuse(refusal) = decision else {
        panic!("rollback switch must refuse new Rust writes");
    };
    assert_eq!(refusal.code, ROLLBACK_CODE);
    assert!(!refusal.fallback_allowed);
    let legacy = decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Legacy,
        Some("docx"),
        &rollback.context(Some("tenant-test")),
    );
    assert!(legacy.is_allowed(), "rollback must not disable legacy routes");
    let value = rollback.to_json();
    assert_eq!(value["rollback_active"], json!(true));
    assert_eq!(value["refusal_code"], json!(ROLLBACK_CODE));
    assert_eq!(value["live_proof"], json!("not-run"));

    let mut false_pairs = opted_in_pairs(OfficeFormat::Docs, OfficeOperation::Save);
    false_pairs.push((ROLLBACK_ENV.to_string(), "false".to_string()));
    let not_rolled_back = ResolvedRolloutPolicy::from_pairs(false_pairs);
    assert!(not_rolled_back.config_valid);
    assert!(!not_rolled_back.rollback_active);

    let mut malformed_pairs = opted_in_pairs(OfficeFormat::Docs, OfficeOperation::Save);
    malformed_pairs.push((ROLLBACK_ENV.to_string(), "on".to_string()));
    let malformed = ResolvedRolloutPolicy::from_pairs(malformed_pairs);
    assert!(!malformed.config_valid);
    assert!(malformed.rollback_active);
    assert!(malformed.malformed_keys.contains(ROLLBACK_ENV));
    assert_eq!(
        refusal_code(enforce_rust_write(
            OfficeFormat::Docs,
            OfficeOperation::Save,
            Some("docx"),
            Some("tenant-test"),
            &malformed,
        )),
        CONFIG_INVALID_CODE
    );
}

#[test]
fn shadow_mode_stays_read_only_and_writer_helper_refuses_writes() {
    let (feature, opt_in, shadow) = row_flags(OfficeFormat::Sheets, OfficeOperation::Save);
    assert!(opt_in.is_none());
    let rollout = ResolvedRolloutPolicy::from_pairs(vec![
        (feature.clone(), "true".to_string()),
        (shadow.expect("shadow flag"), "1".to_string()),
    ]);
    assert!(rollout.config_valid);
    let base = decide(
        OfficeFormat::Sheets,
        OfficeOperation::Save,
        ReleaseRoute::Rust,
        Some("xlsx"),
        &rollout.context(None),
    );
    let ReleaseDecision::Shadow(grant) = base else {
        panic!("shadow flags must resolve to read-only shadow");
    };
    assert!(grant.shadow_read_only);
    assert!(!grant.write_allowed);
    let decision = enforce_rust_write(
        OfficeFormat::Sheets,
        OfficeOperation::Save,
        Some("xlsx"),
        None,
        &rollout,
    );
    let ReleaseDecision::Refuse(refusal) = decision else {
        panic!("writer helper must refuse a shadow write");
    };
    assert_eq!(refusal.code, SHADOW_READ_ONLY_CODE);
    assert!(!refusal.fallback_allowed);
    assert!(rollout.to_json()["shadow_read_only"].as_bool().unwrap_or(false));
}

#[test]
fn mpp_native_write_stays_disabled_under_rollback_and_bad_config() {
    let (feature, _, shadow) = row_flags(OfficeFormat::Project, OfficeOperation::Save);
    let mut pairs = vec![
        (feature, "true".to_string()),
        (shadow.expect("shadow flag"), "true".to_string()),
    ];
    pairs.push((ROLLBACK_ENV.to_string(), "1".to_string()));
    let rollback = ResolvedRolloutPolicy::from_pairs(pairs.clone());
    for output in ["mpp", "PROJECT.MPP", "application/vnd.ms-project"] {
        assert_eq!(
            refusal_code(enforce_rust_write(
                OfficeFormat::Project,
                OfficeOperation::Save,
                Some(output),
                None,
                &rollback,
            )),
            MPP_NATIVE_WRITE_CODE
        );
    }
    let mut bad_pairs = pairs;
    bad_pairs.push((
        "GB_OFFICE_RELEASE_UNKNOWN".to_string(),
        "not-a-bool".to_string(),
    ));
    let malformed = ResolvedRolloutPolicy::from_pairs(bad_pairs);
    assert_eq!(
        refusal_code(enforce_rust_write(
            OfficeFormat::Project,
            OfficeOperation::Export,
            Some("out.mpp"),
            None,
            &malformed,
        )),
        MPP_NATIVE_WRITE_CODE
    );
}

#[test]
fn unconfigured_rollout_fails_closed_for_new_writes_and_preserves_legacy() {
    let rollout = ResolvedRolloutPolicy::default();
    assert!(!rollout.configured);
    assert!(rollout.config_valid);
    let decision = enforce_rust_write(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        Some("docx"),
        Some("tenant-test"),
        &rollout,
    );
    let ReleaseDecision::Refuse(refusal) = decision else {
        panic!("unconfigured rollout must refuse the new Rust writer");
    };
    assert_eq!(refusal.code, "office_release_feature_disabled");
    assert!(!refusal.fallback_allowed);
    let legacy = decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Legacy,
        Some("docx"),
        &rollout.context(Some("tenant-test")),
    );
    assert!(legacy.is_allowed() && legacy.write_allowed());
    let value = rollout.to_json();
    assert_eq!(value["configured"], json!(false));
    assert_eq!(value["config_valid"], json!(true));
    assert_eq!(value["live_proof"], json!("not-run"));
}

#[test]
fn native_write_output_refusals_survive_rollback_and_bad_config() {
    for pairs in [
        vec![(ROLLBACK_ENV.to_string(), "1".to_string())],
        vec![("GB_OFFICE_RELEASE_UNKNOWN".to_string(), "true".to_string())],
    ] {
        let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
        for (format, output, code) in [
            (OfficeFormat::Docs, "doc", NATIVE_WRITE_DISABLED_CODE),
            (OfficeFormat::Docs, "mpp", MPP_NATIVE_WRITE_CODE),
            (OfficeFormat::Sheets, "pdf", UNKNOWN_OUTPUT_CODE),
            (OfficeFormat::Slides, "xlsx", OUTPUT_FORMAT_MISMATCH_CODE),
        ] {
            let decision = enforce_rust_write(format, OfficeOperation::Save, Some(output), None, &rollout);
            assert_eq!(refusal_code(decision), code, "{output}");
        }
    }
}

#[test]
fn product_capabilities_expose_resolved_rollout_honestly() {
    let (feature, _, _) = row_flags(OfficeFormat::Docs, OfficeOperation::Open);
    let mut pairs = opted_in_pairs(OfficeFormat::Docs, OfficeOperation::Open);
    pairs.retain(|(key, _)| key.as_str() != OPT_IN_TENANTS_ENV);
    pairs.push((
        OPT_IN_TENANTS_ENV.to_string(),
        "tenant-secret-id".to_string(),
    ));
    let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
    let value = capabilities_json_with_rollout(&rollout);
    assert_eq!(value["evidence"]["live_proof"], json!("not-run"));
    assert_eq!(value["evidence"]["status"], json!("contract-only"));
    assert_eq!(value["rollout"]["live_proof"], json!("not-run"));
    assert_eq!(value["rollout"]["config_valid"], json!(true));
    assert_eq!(value["rollout"]["opted_in_tenant_count"], json!(1));
    assert_eq!(value["rollout"]["tenant_allowlist_configured"], json!(true));
    assert_eq!(value["rollout"]["shadow_read_only"], json!(true));
    assert_eq!(value["rollout"]["mpp_native_write"]["enabled"], json!(false));
    assert_eq!(value["native_write"]["docx"]["enabled"], json!(true));
    assert_eq!(value["native_write"]["mpp"]["enabled"], json!(false));
    assert!(!value["native_write"]["docx"]["format_versions"]
        .as_array()
        .expect("format versions")
        .is_empty());
    assert!(value["rollout"]["enabled_flags"]
        .as_array()
        .expect("enabled flags")
        .iter()
        .any(|flag| flag.as_str() == Some(feature.as_str())));
    assert!(
        !value.to_string().contains("tenant-secret-id"),
        "resolved rollout must not leak tenant allowlist ids"
    );
    let env_value = capabilities_json();
    assert_eq!(env_value["rollout"]["live_proof"], json!("not-run"));
    assert_eq!(
        env_value["rollout"]["status"],
        json!("runtime-config-resolved")
    );
    let env_rollout = ResolvedRolloutPolicy::from_env();
    assert_eq!(env_rollout.to_json()["live_proof"], json!("not-run"));
}
