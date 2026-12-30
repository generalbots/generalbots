//! Q05 (#4721) — cross-module integration proof for fail-closed runtime
//! rollout enforcement across every declared format/operation row.
//!
//! This target exercises the public `botsecurity_core` rollout loader and
//! writer helper over the embedded 20-row matrix, the `/api/product`
//! capabilities payload and the explicit legacy route. It records no hardware
//! or browser evidence and keeps `live_proof: "not-run"` honest.

use botsecurity_core::office_release_gates::{
    capabilities_json, capabilities_json_with_rollout, decide, policy, LegacyStage,
    OfficeFormat, OfficeOperation, ReleaseDecision, ReleaseRoute, RustStage,
    MPP_NATIVE_WRITE_CODE, OPT_IN_TENANTS_ENV,
};
use botsecurity_core::office_release_rollout::{
    enforce_rust_write, ResolvedRolloutPolicy, CONFIG_INVALID_CODE, ROLLBACK_CODE, ROLLBACK_ENV,
    SHADOW_READ_ONLY_CODE,
};
use serde_json::json;

fn all_flag_pairs() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for row in &policy().capabilities {
        pairs.push((row.rust.feature_flag.clone(), "true".to_string()));
        if let Some(flag) = row.rust.opt_in_flag.as_ref() {
            pairs.push((flag.clone(), "1".to_string()));
        }
        if let Some(flag) = row.rust.shadow_flag.as_ref() {
            pairs.push((flag.clone(), "true".to_string()));
        }
    }
    pairs.push((OPT_IN_TENANTS_ENV.to_string(), "tenant-test".to_string()));
    pairs
}

fn refusal_code(decision: ReleaseDecision) -> &'static str {
    match decision {
        ReleaseDecision::Refuse(refusal) => refusal.code,
        other => panic!("expected typed refusal, got {other:?}"),
    }
}

fn legacy_decision(
    row: &botsecurity_core::office_release_gates::CapabilityRow,
    rollout: &ResolvedRolloutPolicy,
) -> ReleaseDecision {
    decide(
        row.format,
        row.operation,
        ReleaseRoute::Legacy,
        None,
        &rollout.context(Some("tenant-test")),
    )
}

#[test]
fn all_flags_only_allow_the_docs_save_test_tenant_writer_and_refuse_shadow_writes() {
    let rollout = ResolvedRolloutPolicy::from_pairs(all_flag_pairs());
    assert!(rollout.config_valid);
    assert!(!rollout.rollback_active);
    assert_eq!(policy().capabilities.len(), 20);
    let mut allowed_writes = 0usize;
    let mut shadow_write_refusals = 0usize;
    for row in &policy().capabilities {
        let decision = enforce_rust_write(
            row.format,
            row.operation,
            None,
            Some("tenant-test"),
            &rollout,
        );
        match row.rust.stage {
            RustStage::OptInTestTenants
                if row.format == OfficeFormat::Docs && row.operation == OfficeOperation::Save =>
            {
                let ReleaseDecision::Allow(grant) = decision else {
                    panic!("docs save opt-in writer must be allowed for the test tenant");
                };
                assert!(grant.write_allowed);
                assert_eq!(grant.mode, "opt_in_test_tenants");
                assert!(grant.wired, "docs save is the only wired Rust writer");
                assert!(!grant.silent_fallback);
                allowed_writes += 1;
            }
            RustStage::ShadowReadOnly => {
                assert!(row.operation.is_write());
                assert_eq!(refusal_code(decision), SHADOW_READ_ONLY_CODE);
                assert!(!row.rust.wired, "shadow rows stay contract-only/unwired");
                shadow_write_refusals += 1;
            }
            RustStage::OptInTestTenants => {
                assert_eq!(row.operation, OfficeOperation::Open);
                let ReleaseDecision::Allow(grant) = decision else {
                    panic!("opted-in open probe must be allowed read-only");
                };
                assert!(!grant.write_allowed);
                assert!(!grant.wired, "open opt-in rows stay contract-only/unwired");
            }
            RustStage::Unsupported => {
                assert_eq!(refusal_code(decision), "office_release_unsupported");
            }
            RustStage::Stable | RustStage::Disabled => {
                panic!("unexpected stage for {} / {}", row.format.as_str(), row.operation.as_str());
            }
        }
        let legacy = legacy_decision(row, &rollout);
        if row.legacy.stage == LegacyStage::LegacyStable {
            assert!(legacy.is_allowed(), "legacy route must stay available");
        } else {
            assert_eq!(refusal_code(legacy), "office_release_legacy_unsupported");
        }
    }
    assert_eq!(allowed_writes, 1, "only docs save is a test-tenant writer");
    assert_eq!(shadow_write_refusals, 14, "every shadow row refuses writes");
}

#[test]
fn unconfigured_rollout_refuses_new_routes_and_exposes_native_write_metadata() {
    let rollout = ResolvedRolloutPolicy::default();
    for row in &policy().capabilities {
        let decision = enforce_rust_write(
            row.format,
            row.operation,
            None,
            Some("tenant-test"),
            &rollout,
        );
        assert_eq!(
            refusal_code(decision),
            "office_release_feature_disabled",
            "unconfigured failure for {}/{}",
            row.format.as_str(),
            row.operation.as_str()
        );
        let legacy = legacy_decision(row, &rollout);
        if row.legacy.stage == LegacyStage::LegacyStable {
            assert!(legacy.is_allowed(), "legacy stays available without release flags");
        }
    }
    let value = capabilities_json_with_rollout(&rollout);
    assert_eq!(value["rollout"]["configured"], json!(false));
    assert_eq!(value["native_write"]["docx"]["enabled"], json!(true));
    assert_eq!(value["native_write"]["xlsx"]["enabled"], json!(true));
    assert_eq!(value["native_write"]["pptx"]["enabled"], json!(true));
    assert_eq!(value["native_write"]["xml"]["enabled"], json!(true));
    assert_eq!(value["native_write"]["mpp"]["enabled"], json!(false));
    assert_eq!(value["native_write"]["mpp"]["code"], json!(MPP_NATIVE_WRITE_CODE));
    assert_eq!(value["evidence"]["status"], json!("contract-only"));
    assert_eq!(value["evidence"]["live_proof"], json!("not-run"));
    assert!(value["evidence"]["tested_build"].is_null());
}

#[test]
fn rollback_switch_refuses_all_new_rust_routes_but_keeps_legacy_and_mpp_refusals() {
    let mut pairs = all_flag_pairs();
    pairs.push((ROLLBACK_ENV.to_string(), "1".to_string()));
    let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
    assert!(rollout.config_valid);
    assert!(rollout.rollback_active);
    for row in &policy().capabilities {
        let decision = enforce_rust_write(
            row.format,
            row.operation,
            None,
            Some("tenant-test"),
            &rollout,
        );
        assert_eq!(refusal_code(decision), ROLLBACK_CODE);
        let legacy = legacy_decision(row, &rollout);
        if row.legacy.stage == LegacyStage::LegacyStable {
            assert!(legacy.is_allowed(), "rollback must preserve legacy routes");
        }
    }
    for output in ["mpp", "PROJECT.MPP", "application/vnd.ms-project"] {
        for format in [OfficeFormat::Project, OfficeFormat::Docs] {
            let decision = enforce_rust_write(
                format,
                OfficeOperation::Save,
                Some(output),
                Some("tenant-test"),
                &rollout,
            );
            assert_eq!(refusal_code(decision), MPP_NATIVE_WRITE_CODE);
        }
    }
    for (format, output, code) in [
        (OfficeFormat::Docs, "doc", "office_release_native_write_disabled"),
        (OfficeFormat::Sheets, "pdf", "office_release_unknown_output"),
        (OfficeFormat::Slides, "xlsx", "office_release_output_format_mismatch"),
    ] {
        let decision = enforce_rust_write(format, OfficeOperation::Save, Some(output), None, &rollout);
        assert_eq!(refusal_code(decision), code);
    }
    let value = capabilities_json_with_rollout(&rollout);
    assert_eq!(value["rollout"]["rollback_active"], json!(true));
    assert_eq!(value["rollout"]["refusal_code"], json!(ROLLBACK_CODE));
    assert_eq!(value["evidence"]["live_proof"], json!("not-run"));
    assert_eq!(value["rollout"]["live_proof"], json!("not-run"));
}

#[test]
fn unknown_config_flag_fails_closed_for_new_routes_but_not_legacy() {
    let mut pairs = all_flag_pairs();
    pairs.push((
        "GB_OFFICE_RELEASE_UNKNOWN_WRITER".to_string(),
        "true".to_string(),
    ));
    let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
    assert!(!rollout.config_valid);
    assert!(rollout
        .unknown_flags
        .contains("GB_OFFICE_RELEASE_UNKNOWN_WRITER"));
    for row in &policy().capabilities {
        let decision = enforce_rust_write(
            row.format,
            row.operation,
            None,
            Some("tenant-test"),
            &rollout,
        );
        assert_eq!(refusal_code(decision), CONFIG_INVALID_CODE);
        let legacy = legacy_decision(row, &rollout);
        if row.legacy.stage == LegacyStage::LegacyStable {
            assert!(legacy.is_allowed(), "invalid rollout config only gates Rust routes");
        }
    }
    let value = capabilities_json_with_rollout(&rollout);
    assert_eq!(value["rollout"]["config_valid"], json!(false));
    assert_eq!(
        value["rollout"]["refusal_code"],
        json!(CONFIG_INVALID_CODE)
    );
    assert_eq!(value["evidence"]["live_proof"], json!("not-run"));
}

#[test]
fn product_capabilities_include_resolved_rollout_without_tenant_leak_or_live_claim() {
    let tenant_marker = "tenant-integration-secret";
    let mut pairs = all_flag_pairs();
    pairs.retain(|(key, _)| key != OPT_IN_TENANTS_ENV);
    pairs.push((OPT_IN_TENANTS_ENV.to_string(), tenant_marker.to_string()));
    let rollout = ResolvedRolloutPolicy::from_pairs(pairs);
    let value = capabilities_json_with_rollout(&rollout);
    assert_eq!(value["issue"], json!(4721));
    assert_eq!(value["task"], json!("Q05"));
    assert_eq!(value["evidence"]["status"], json!("contract-only"));
    assert_eq!(value["evidence"]["live_proof"], json!("not-run"));
    assert_eq!(value["evidence"]["tested_build"], serde_json::Value::Null);
    assert_eq!(value["rollout"]["status"], json!("runtime-config-resolved"));
    assert_eq!(value["rollout"]["live_proof"], json!("not-run"));
    assert_eq!(value["rollout"]["config_valid"], json!(true));
    assert_eq!(value["rollout"]["opted_in_tenant_count"], json!(1));
    assert_eq!(value["rollout"]["tenant_allowlist_configured"], json!(true));
    assert_eq!(value["rollout"]["shadow_read_only"], json!(true));
    assert_eq!(value["rollout"]["mpp_native_write"]["enabled"], json!(false));
    assert!(
        !value.to_string().contains(tenant_marker),
        "public capabilities must not leak tenant allowlist ids"
    );
    let env_value = capabilities_json();
    assert_eq!(env_value["evidence"]["live_proof"], json!("not-run"));
    assert_eq!(env_value["rollout"]["live_proof"], json!("not-run"));
}
