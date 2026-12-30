//! Rust contract checks for the #4721 (Q05) Office release matrix.

use super::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn context(flags: &[&str], tenants: &[&str], tenant: Option<&str>) -> ReleaseContext {
    ReleaseContext {
        enabled_flags: flags.iter().map(|flag| (*flag).to_string()).collect(),
        opted_in_tenants: tenants.iter().map(|value| (*value).to_string()).collect(),
        tenant_id: tenant.map(str::to_string),
    }
}

fn flags_for_row(row: &CapabilityRow) -> Vec<&str> {
    let mut out = vec![row.rust.feature_flag.as_str()];
    if let Some(flag) = row.rust.opt_in_flag.as_deref() {
        out.push(flag);
    }
    if let Some(flag) = row.rust.shadow_flag.as_deref() {
        out.push(flag);
    }
    out
}

#[test]
fn matrix_covers_every_format_operation_pair_and_records_capability_metadata() {
    let table = policy();
    assert_eq!(table.version, 1);
    assert_eq!(table.issue, 4721);
    assert_eq!(table.task, "Q05");
    assert!(table.fail_closed);
    assert_eq!(table.formats.len(), 4);
    assert_eq!(table.operations.len(), 5);
    let expected_formats = ["docs", "sheets", "slides", "project"];
    let expected_operations = ["open", "edit", "save", "export", "undo"];
    let formats: Vec<&str> = table.formats.iter().map(|format| format.as_str()).collect();
    let operations: Vec<&str> = table
        .operations
        .iter()
        .map(|operation| operation.as_str())
        .collect();
    assert_eq!(formats.as_slice(), expected_formats.as_slice());
    assert_eq!(operations.as_slice(), expected_operations.as_slice());
    assert_eq!(table.capabilities.len(), 20);
    let mut pairs = BTreeSet::new();
    for row in &table.capabilities {
        let key = (row.format.as_str(), row.operation.as_str());
        assert!(pairs.insert(key), "duplicate capability row {key:?}");
        assert!(!row.renderer.trim().is_empty(), "renderer for {key:?}");
        assert!(!row.version.trim().is_empty(), "version for {key:?}");
        assert!(row.rust.route.starts_with(row.format.as_str()));
        assert!(row.rust.feature_flag.starts_with(FLAG_PREFIX));
        let wired = row.format == OfficeFormat::Docs && row.operation == OfficeOperation::Save;
        assert_eq!(row.rust.wired, wired, "only docs/save is wired for {key:?}");
        assert_eq!(row.rust.route_status, if wired { RouteWiring::Wired } else { RouteWiring::ContractOnlyUnwired }, "route wiring status for {key:?}");
        match row.rust.stage {
            RustStage::OptInTestTenants => {
                let flag = row.rust.opt_in_flag.as_deref().unwrap_or("");
                assert!(flag.starts_with(FLAG_PREFIX), "opt-in flag for {key:?}");
                assert!(row.rust.shadow_flag.is_none(), "opt-in row {key:?}");
            }
            RustStage::ShadowReadOnly => {
                let flag = row.rust.shadow_flag.as_deref().unwrap_or("");
                assert!(flag.starts_with(FLAG_PREFIX), "shadow flag for {key:?}");
                assert!(row.rust.opt_in_flag.is_none(), "shadow row {key:?}");
            }
            RustStage::Stable | RustStage::Disabled | RustStage::Unsupported => {}
        }
        if row.legacy.stage == LegacyStage::LegacyStable {
            assert!(row.legacy.route.as_deref().is_some_and(|r| !r.is_empty()));
            assert!(row.legacy.more_capable, "legacy row {key:?} stays more capable");
        } else {
            assert!(!row.legacy.more_capable, "unsupported legacy row {key:?}");
        }
    }
    assert_eq!(pairs.len(), 20, "every format/operation pair exists exactly once");
}

#[test]
fn mpp_write_is_disabled_and_its_metadata_is_not_marked_live_tested() {
    let table = policy();
    assert!(!table.mpp_native_write.enabled);
    assert_eq!(table.mpp_native_write.code.as_str(), MPP_NATIVE_WRITE_CODE);
    assert!(table.mpp_native_write.reason.contains("disabled"));
    assert_eq!(table.evidence.live_proof, "not-run");
    assert_eq!(table.evidence.tested_build, None);
    assert_eq!(table.evidence.status, "contract-only");
    let mpp = table.native_write.get("mpp").expect("mpp native-write entry");
    assert!(!mpp.native_write);
    assert!(!mpp.enabled);
    assert_eq!(mpp.code.as_deref(), Some(MPP_NATIVE_WRITE_CODE));
    assert_eq!(table.mpp_native_write.enabled, mpp.enabled);
    assert!(table.legacy_policy.preserved);
    assert!(table.legacy_policy.more_capable);
    assert!(!table.legacy_policy.silent_fallback);
    assert!(table.legacy_policy.original_download_preserved);
    assert!(table.legacy_policy.draft_recovery_preserved);
    assert!(table.rollback_policy.stops_new_writer_immediately);
    assert!(table.rollback_policy.original_download_preserved);
    assert!(table.rollback_policy.draft_recovery_preserved);
    assert!(!table.rollback_policy.silent_fallback);
}

#[test]
fn legacy_routes_remain_allowed_when_every_new_feature_switch_is_off() {
    let off = ReleaseContext::default();
    for row in &policy().capabilities {
        let decision = decide(row.format, row.operation, ReleaseRoute::Legacy, None, &off);
        if row.legacy.stage == LegacyStage::LegacyStable {
            let ReleaseDecision::Allow(grant) = decision else {
                panic!("legacy route unexpectedly refused for {}/{}", row.format.as_str(), row.operation.as_str());
            };
            assert_eq!(grant.mode, "legacy_stable");
            assert_eq!(grant.route, row.legacy.route.clone().unwrap_or_default());
            assert_eq!(grant.write_allowed, row.operation.is_write());
            assert!(!grant.shadow_read_only);
            assert!(!grant.silent_fallback);
            assert!(grant.rollback_stop_flag.is_none());
        } else {
            let ReleaseDecision::Refuse(refusal) = decision else {
                panic!("unsupported legacy route must refuse");
            };
            assert_eq!(refusal.code, "office_release_legacy_unsupported");
            assert!(!refusal.fallback_allowed);
        }
    }
}

#[test]
fn feature_switch_immediately_stops_opt_in_writer_without_fallback() {
    let row = policy()
        .capabilities
        .iter()
        .find(|row| row.format == OfficeFormat::Docs && row.operation == OfficeOperation::Save)
        .expect("docs save row");
    let feature = row.rust.feature_flag.as_str();
    let opt_in = row.rust.opt_in_flag.as_deref().expect("opt-in flag");
    let enabled = context(&[feature, opt_in], &["tenant-test"], Some("tenant-test"));
    let allowed = decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Rust,
        Some("docx"),
        &enabled,
    );
    let ReleaseDecision::Allow(grant) = allowed else {
        panic!("opted-in test tenant must be allowed");
    };
    assert_eq!(grant.mode, "opt_in_test_tenants");
    assert!(grant.write_allowed, "save is a write");
    assert!(!grant.shadow_read_only);
    assert!(!grant.silent_fallback);
    assert_eq!(grant.rollback_stop_flag.as_deref(), Some(feature));

    let switched_off = context(&[opt_in], &["tenant-test"], Some("tenant-test"));
    let refused = decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Rust,
        Some("docx"),
        &switched_off,
    );
    let ReleaseDecision::Refuse(refusal) = refused else {
        panic!("feature switch off must stop the new writer");
    };
    assert_eq!(refusal.code, "office_release_feature_disabled");
    assert!(!refusal.fallback_allowed, "no silent fallback to legacy or rebuild");
    assert!(!decide_grant_write_allowed(&switched_off, row));
    // Turning the switch off does not stop the explicit legacy save route.
    assert!(decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Legacy,
        Some("docx"),
        &switched_off,
    )
    .write_allowed());
}

fn decide_grant_write_allowed(context: &ReleaseContext, row: &CapabilityRow) -> bool {
    decide(row.format, row.operation, ReleaseRoute::Rust, None, context).write_allowed()
}

#[test]
fn test_tenant_opt_in_requires_feature_opt_in_flag_and_allowlisted_tenant() {
    let row = policy()
        .capabilities
        .iter()
        .find(|row| row.format == OfficeFormat::Docs && row.operation == OfficeOperation::Open)
        .expect("docs open row");
    let feature = row.rust.feature_flag.as_str();
    let opt_in = row.rust.opt_in_flag.as_deref().expect("opt-in flag");
    let missing_opt_in = context(&[feature], &["tenant-test"], Some("tenant-test"));
    assert_eq!(
        decide(row.format, row.operation, ReleaseRoute::Rust, None, &missing_opt_in).code(),
        Some("office_release_opt_in_required")
    );
    let missing_tenant = context(&[feature, opt_in], &["tenant-test"], None);
    assert_eq!(
        decide(row.format, row.operation, ReleaseRoute::Rust, None, &missing_tenant).code(),
        Some("office_release_tenant_required")
    );
    let wrong_tenant = context(&[feature, opt_in], &["tenant-test"], Some("tenant-other"));
    assert_eq!(
        decide(row.format, row.operation, ReleaseRoute::Rust, None, &wrong_tenant).code(),
        Some("office_release_tenant_not_opted_in")
    );
    let allowed = context(&[feature, opt_in], &["tenant-test"], Some("tenant-test"));
    let decision = decide(row.format, row.operation, ReleaseRoute::Rust, None, &allowed);
    let ReleaseDecision::Allow(grant) = decision else {
        panic!("all opt-in gates on must allow a test tenant");
    };
    assert_eq!(grant.mode, "opt_in_test_tenants");
    assert!(!grant.write_allowed, "open reads and is never a write");
}

#[test]
fn shadow_mode_is_read_only_even_when_the_operation_is_a_save() {
    let row = policy()
        .capabilities
        .iter()
        .find(|row| row.format == OfficeFormat::Sheets && row.operation == OfficeOperation::Save)
        .expect("sheets save row");
    let feature = row.rust.feature_flag.as_str();
    let shadow = row.rust.shadow_flag.as_deref().expect("shadow flag");
    let off = ReleaseContext::default();
    assert_eq!(
        decide(row.format, row.operation, ReleaseRoute::Rust, None, &off).code(),
        Some("office_release_feature_disabled")
    );
    let feature_only = context(&[feature], &[], None);
    assert_eq!(
        decide(row.format, row.operation, ReleaseRoute::Rust, None, &feature_only).code(),
        Some("office_release_shadow_disabled")
    );
    let shadow_on = context(&[feature, shadow], &[], None);
    let decision = decide(row.format, row.operation, ReleaseRoute::Rust, None, &shadow_on);
    let ReleaseDecision::Shadow(grant) = decision else {
        panic!("shadow flags must select read-only shadow mode");
    };
    assert!(grant.shadow_read_only);
    assert!(!grant.write_allowed, "shadow mode can never write");
    assert_eq!(grant.mode, "shadow_read_only");
    assert!(!grant.silent_fallback);
}

#[test]
fn unsupported_and_unknown_capabilities_fail_closed() {
    let all_flags: Vec<&str> = policy()
        .capabilities
        .iter()
        .flat_map(flags_for_row)
        .collect();
    let context = context(&all_flags, &["tenant-test"], Some("tenant-test"));
    assert_eq!(
        decide(
            OfficeFormat::Slides,
            OfficeOperation::Undo,
            ReleaseRoute::Rust,
            None,
            &context,
        )
        .code(),
        Some("office_release_unsupported")
    );
    assert_eq!(
        decide(
            OfficeFormat::Slides,
            OfficeOperation::Undo,
            ReleaseRoute::Legacy,
            None,
            &context,
        )
        .code(),
        Some("office_release_legacy_unsupported")
    );
    assert_eq!(
        decide_by_names("word", "save", ReleaseRoute::Rust, None, &context).code(),
        Some("office_release_unknown_format")
    );
    assert_eq!(
        decide_by_names("docs", "print", ReleaseRoute::Legacy, None, &context).code(),
        Some("office_release_unknown_operation")
    );
}

#[test]
fn mpp_native_write_stays_disabled_even_with_every_gate_enabled() {
    let all_flags: Vec<&str> = policy()
        .capabilities
        .iter()
        .flat_map(flags_for_row)
        .collect();
    let context = context(&all_flags, &["tenant-test"], Some("tenant-test"));
    for operation in [OfficeOperation::Save, OfficeOperation::Export] {
        for route in [ReleaseRoute::Rust, ReleaseRoute::Legacy] {
            for output in ["mpp", "PROJECT.MPP", "application/vnd.ms-project"] {
                let decision = decide(OfficeFormat::Project, operation, route, Some(output), &context);
                let ReleaseDecision::Refuse(refusal) = decision else {
                    panic!("MPP write must be refused");
                };
                assert_eq!(refusal.code, MPP_NATIVE_WRITE_CODE);
                assert!(!refusal.fallback_allowed);
            }
        }
    }
    let xml_export = decide(
        OfficeFormat::Project,
        OfficeOperation::Export,
        ReleaseRoute::Legacy,
        Some("xml"),
        &context,
    );
    assert!(xml_export.is_allowed(), "Project XML export remains available");
    assert!(xml_export.write_allowed());
}

#[test]
fn native_write_metadata_covers_formats_versions_corpus_and_refusals() {
    let table = policy();
    for (format, product_format) in [("docx", OfficeFormat::Docs), ("xlsx", OfficeFormat::Sheets), ("pptx", OfficeFormat::Slides), ("xml", OfficeFormat::Project)] {
        let entry = table.native_write.get(format).expect("native-write entry");
        assert_eq!(entry.format, format);
        assert_eq!(entry.product_format, product_format);
        assert!(entry.native_write && entry.enabled, "{format} enabled");
        assert!(entry.code.is_none(), "{format} has no disabled code");
        assert!(!entry.extension.trim().is_empty(), "{format} extension");
        assert!(!entry.content_type.trim().is_empty(), "{format} content type");
        assert!(!entry.format_versions.is_empty(), "{format} versions");
        assert!(!entry.corpus_refs.is_empty(), "{format} corpus refs");
    }
    for disabled in ["mpp", "doc", "xls", "ppt"] {
        let entry = table.native_write.get(disabled).expect("disabled entry");
        assert!(!entry.native_write && !entry.enabled, "{disabled} disabled");
        assert!(entry.code.as_deref().is_some_and(|code| !code.is_empty()));
        assert!(!entry.format_versions.is_empty(), "{disabled} versions");
    }
    let capability = capabilities_json();
    assert_eq!(capability["native_write"]["docx"]["native_write"], json!(true));
    assert_eq!(capability["native_write"]["mpp"]["enabled"], json!(false));
    assert_eq!(capability["native_write"]["mpp"]["code"], json!(MPP_NATIVE_WRITE_CODE));
    assert!(capability["native_write"]["docx"]["corpus_refs"]
        .as_array()
        .is_some_and(|refs| !refs.is_empty()));
    assert!(capability["evidence"]["tested_build"].is_null());
    assert_eq!(capability["evidence"]["live_proof"], json!("not-run"));
}

#[test]
fn requested_output_is_validated_against_native_write_for_all_formats() {
    let all_flags: Vec<&str> = policy()
        .capabilities
        .iter()
        .flat_map(flags_for_row)
        .collect();
    let context = context(&all_flags, &["tenant-test"], Some("tenant-test"));
    let allowed = decide(
        OfficeFormat::Docs,
        OfficeOperation::Save,
        ReleaseRoute::Rust,
        Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        &context,
    );
    assert!(allowed.write_allowed(), "declared docx output stays allowed");
    for (format, operation, output, code) in [
        (OfficeFormat::Docs, OfficeOperation::Save, "doc", NATIVE_WRITE_DISABLED_CODE),
        (OfficeFormat::Docs, OfficeOperation::Save, "mpp", MPP_NATIVE_WRITE_CODE),
        (OfficeFormat::Docs, OfficeOperation::Save, "xlsx", OUTPUT_FORMAT_MISMATCH_CODE),
        (OfficeFormat::Sheets, OfficeOperation::Save, "pdf", UNKNOWN_OUTPUT_CODE),
    ] {
        for route in [ReleaseRoute::Rust, ReleaseRoute::Legacy] {
            let decision = decide(format, operation, route, Some(output), &context);
            let ReleaseDecision::Refuse(refusal) = decision else {
                panic!("{output} must be refused");
            };
            assert_eq!(refusal.code, code, "{output}");
            assert!(!refusal.fallback_allowed, "{output} must not fall back");
        }
    }
}

#[test]
fn from_lookup_reads_explicit_flags_and_tenant_allowlist() {
    let mut values = BTreeMap::new();
    values.insert("GB_OFFICE_RELEASE_DOCS_OPEN".to_string(), "true".to_string());
    values.insert(
        "GB_OFFICE_RELEASE_DOCS_OPEN_TEST_TENANTS".to_string(),
        "1".to_string(),
    );
    values.insert(
        OPT_IN_TENANTS_ENV.to_string(),
        " tenant-a, tenant-b ".to_string(),
    );
    let context = ReleaseContext::from_lookup(Some("tenant-b"), |name| values.get(name).cloned());
    assert!(context.flag_enabled("GB_OFFICE_RELEASE_DOCS_OPEN"));
    assert!(context.flag_enabled("GB_OFFICE_RELEASE_DOCS_OPEN_TEST_TENANTS"));
    assert!(context.opted_in_tenants.contains("tenant-a"));
    assert!(context.opted_in_tenants.contains("tenant-b"));
    assert_eq!(context.tenant_id.as_deref(), Some("tenant-b"));
    assert!(decide(
        OfficeFormat::Docs,
        OfficeOperation::Open,
        ReleaseRoute::Rust,
        None,
        &context,
    )
    .is_allowed());
}

#[test]
fn capabilities_json_exposes_the_matrix_and_keeps_legacy_mpp_and_evidence_honest() {
    let value = capabilities_json();
    assert_eq!(value["issue"], json!(4721));
    assert_eq!(value["task"], json!("Q05"));
    assert_eq!(value["fail_closed"], json!(true));
    assert_eq!(value["mpp_native_write"]["enabled"], json!(false));
    assert_eq!(value["mpp_native_write"]["code"], json!(MPP_NATIVE_WRITE_CODE));
    assert_eq!(value["evidence"]["live_proof"], json!("not-run"));
    assert_eq!(value["evidence"]["tested_build"], Value::Null);
    assert_eq!(value["legacy_policy"]["more_capable"], json!(true));
    assert_eq!(value["legacy_policy"]["silent_fallback"], json!(false));
    assert_eq!(value["rollback_policy"]["stops_new_writer_immediately"], json!(true));
    assert_eq!(value["rollback_policy"]["original_download_preserved"], json!(true));
    assert_eq!(value["rollback_policy"]["draft_recovery_preserved"], json!(true));
    let rows = value["capabilities"].as_array().expect("capability rows");
    assert_eq!(rows.len(), 20);
    assert!(rows.iter().any(|row| {
        row["format"] == json!("docs")
            && row["operation"] == json!("save")
            && row["rust"]["stage"] == json!("opt_in_test_tenants")
    }));
    assert!(rows.iter().any(|row| {
        row["format"] == json!("slides")
            && row["operation"] == json!("undo")
            && row["rust"]["stage"] == json!("unsupported")
    }));
}
