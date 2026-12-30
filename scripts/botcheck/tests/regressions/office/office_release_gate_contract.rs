//! #4721 (Q05) — static contract for the Office release-by-format matrix.
//!
//! Reads the embedded JSON policy and the shipped Rust/endpoint wiring. This is
//! an offline source contract only: it deliberately does not claim a live
//! staging rollback, browser UAT or native desktop round trip.

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

const POLICY_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_release_gates.json";
const MODULE_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_release_gates.rs";
const DECISION_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_release_gates_decision.rs";
const TESTS_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_release_gates_tests.rs";
const ROLLOUT_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_release_rollout.rs";
const ROLLOUT_TESTS_PATH: &str =
    "botserver/crates/botsecurity-core/src/office_release_rollout_tests.rs";
const LIB_PATH: &str = "botserver/crates/botsecurity-core/src/lib.rs";
const PRODUCT_HANDLER_PATH: &str = "botserver/src/main_module/routes/product_handlers.rs";
const RELEASE_WRITE_GATE_PATH: &str =
    "botserver/crates/botdocs/src/handlers_api/release_write_gate.rs";
const DOCX_STORY_TESTS_PATH: &str =
    "botserver/crates/botdocs/src/handlers_api/docx_story_release_gate_tests.rs";
const ROLLOUT_ENFORCEMENT_PATH: &str = "bottest/tests/office_fidelity/rollout_enforcement.rs";
const BOTBOOK_PAGE: &str = "botbook/src/07-user-interface/apps/office-release.md";
const FLAG_PREFIX: &str = "GB_OFFICE_RELEASE_";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()))
}

fn policy() -> Value {
    let text = read(POLICY_PATH);
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("invalid release gate JSON {POLICY_PATH}: {error}"))
}

fn str_list(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn field<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string at {pointer}"))
}

#[test]
fn matrix_covers_every_format_and_operation_with_honest_gate_stages() {
    let policy = policy();
    assert_eq!(policy["version"], Value::from(1));
    assert_eq!(policy["issue"], Value::from(4721));
    assert_eq!(policy["task"], Value::from("Q05"));
    assert_eq!(policy["fail_closed"], Value::Bool(true));
    let formats: Vec<String> = str_list(&policy, "formats");
    let operations: Vec<String> = str_list(&policy, "operations");
    let format_refs: Vec<&str> = formats.iter().map(String::as_str).collect();
    let operation_refs: Vec<&str> = operations.iter().map(String::as_str).collect();
    assert_eq!(format_refs, vec!["docs", "sheets", "slides", "project"]);
    assert_eq!(operation_refs, vec!["open", "edit", "save", "export", "undo"]);

    let rows = policy["capabilities"]
        .as_array()
        .expect("capabilities array");
    assert_eq!(rows.len(), 20, "four formats x five operations");
    let mut pairs = BTreeSet::new();
    let mut flags = BTreeSet::new();
    for row in rows {
        let format = field(row, "/format");
        let operation = field(row, "/operation");
        assert!(formats.iter().any(|known| known.as_str() == format), "{format}");
        assert!(operations.iter().any(|known| known.as_str() == operation), "{operation}");
        assert!(pairs.insert(format!("{format}/{operation}")), "duplicate {format}/{operation}");
        assert!(!field(row, "/renderer").trim().is_empty());
        assert!(!field(row, "/version").trim().is_empty());
        let legacy_stage = field(row, "/legacy/stage");
        let rust_stage = field(row, "/rust/stage");
        assert!(
            matches!(legacy_stage, "legacy_stable" | "unsupported"),
            "legacy stage {legacy_stage}"
        );
        assert!(
            matches!(
                rust_stage,
                "stable" | "opt_in_test_tenants" | "shadow_read_only" | "disabled" | "unsupported"
            ),
            "rust stage {rust_stage}"
        );
        assert_ne!(rust_stage, "stable", "no new Rust route claims stable release");
        assert_ne!(rust_stage, "disabled", "disabled rows use unsupported/MPP policy");
        let each_flag = [
            Some(field(row, "/rust/feature_flag")),
            row.pointer("/rust/opt_in_flag").and_then(Value::as_str),
            row.pointer("/rust/shadow_flag").and_then(Value::as_str),
        ];
        for flag in each_flag.into_iter().flatten() {
            assert!(flag.starts_with(FLAG_PREFIX), "flag prefix {flag}");
            assert!(flags.insert(flag.to_string()), "duplicate flag {flag}");
        }
        assert!(field(row, "/rust/route").starts_with(format));
        let wired = format == "docs" && operation == "save";
        assert_eq!(
            row.pointer("/rust/wired").and_then(Value::as_bool),
            Some(wired),
            "only docs/save may claim a wired Rust route for {format}/{operation}"
        );
        assert_eq!(
            field(row, "/rust/route_status"),
            if wired { "wired" } else { "contract_only_unwired" },
            "route status for {format}/{operation}"
        );
        if legacy_stage == "legacy_stable" {
            assert!(
                row.pointer("/legacy/route")
                    .and_then(Value::as_str)
                    .is_some_and(|route| !route.is_empty()),
                "legacy route for {format}/{operation}"
            );
            assert_eq!(row["legacy"]["more_capable"], Value::Bool(true));
        } else {
            assert_eq!(row["legacy"]["more_capable"], Value::Bool(false));
        }
        match operation {
            "open" => {
                assert_eq!(rust_stage, "opt_in_test_tenants", "open {format}");
                assert!(row.pointer("/rust/opt_in_flag").and_then(Value::as_str).is_some());
                assert!(row.pointer("/rust/shadow_flag").is_none_or(Value::is_null));
            }
            "undo" if format == "slides" => {
                assert_eq!(legacy_stage, "unsupported");
                assert_eq!(rust_stage, "unsupported");
            }
            _ if format == "docs" && operation == "save" => {
                assert_eq!(
                    rust_stage, "opt_in_test_tenants",
                    "only the first test-tenant writer candidate is opt-in"
                );
                assert!(row.pointer("/rust/opt_in_flag").and_then(Value::as_str).is_some());
            }
            _ => {
                assert_eq!(rust_stage, "shadow_read_only", "{format}/{operation}");
                assert!(row.pointer("/rust/shadow_flag").and_then(Value::as_str).is_some());
                assert!(row.pointer("/rust/opt_in_flag").is_none_or(Value::is_null));
            }
        }
    }
    assert_eq!(pairs.len(), 20);
}

#[test]
fn release_evidence_mpp_and_rollback_contracts_are_honest() {
    let policy = policy();
    assert_eq!(policy["mpp_native_write"]["enabled"], Value::Bool(false));
    assert_eq!(
        policy["mpp_native_write"]["code"],
        Value::from("mpp_native_write_disabled")
    );
    let reason = field(&policy, "/mpp_native_write/reason");
    assert!(reason.contains("disabled"));
    assert!(reason.contains("desktop round trip"));
    assert_eq!(policy["evidence"]["status"], Value::from("contract-only"));
    assert_eq!(policy["evidence"]["live_proof"], Value::from("not-run"));
    assert!(policy["evidence"]["tested_build"].is_null());
    assert!(
        policy["evidence"]["known_limitations"]
            .as_array()
            .is_some_and(|items| !items.is_empty()),
        "known limitations are recorded instead of claiming live proof"
    );
    assert_eq!(policy["legacy_policy"]["preserved"], Value::Bool(true));
    assert_eq!(policy["legacy_policy"]["more_capable"], Value::Bool(true));
    assert_eq!(policy["legacy_policy"]["silent_fallback"], Value::Bool(false));
    assert_eq!(
        policy["legacy_policy"]["original_download_preserved"],
        Value::Bool(true)
    );
    assert_eq!(
        policy["legacy_policy"]["draft_recovery_preserved"],
        Value::Bool(true)
    );
    assert_eq!(
        policy["rollback_policy"]["stops_new_writer_immediately"],
        Value::Bool(true)
    );
    assert_eq!(
        policy["rollback_policy"]["original_download_preserved"],
        Value::Bool(true)
    );
    assert_eq!(
        policy["rollback_policy"]["draft_recovery_preserved"],
        Value::Bool(true)
    );
    assert_eq!(policy["rollback_policy"]["silent_fallback"], Value::Bool(false));

    let native = policy.get("native_write").and_then(Value::as_object)
        .expect("native_write capability table");
    assert_eq!(native["mpp"]["enabled"], Value::Bool(false));
    assert_eq!(native["mpp"]["native_write"], Value::Bool(false));
    assert_eq!(native["mpp"]["code"], Value::from("mpp_native_write_disabled"));
    assert_eq!(native["mpp"]["enabled"], policy["mpp_native_write"]["enabled"]);
    for format in ["docx", "xlsx", "pptx", "xml"] {
        let entry = &native[format];
        assert_eq!(entry["format"], Value::from(format));
        assert_eq!(entry["native_write"], Value::Bool(true), "{format} flag");
        assert_eq!(entry["enabled"], Value::Bool(true), "{format} enabled");
        assert!(!field(entry, "/extension").is_empty(), "{format} extension");
        assert!(!field(entry, "/content_type").is_empty(), "{format} content type");
        assert!(entry["format_versions"].as_array().is_some_and(|v| !v.is_empty()));
        assert!(entry["corpus_refs"].as_array().is_some_and(|v| !v.is_empty()));
    }
    for disabled in ["doc", "xls", "ppt"] {
        assert_eq!(native[disabled]["enabled"], Value::Bool(false), "{disabled}");
        assert_eq!(native[disabled]["code"], Value::from("office_release_native_write_disabled"));
    }
}

#[test]
fn shipped_rust_gate_and_product_endpoint_wiring_exist() {
    let module = read(MODULE_PATH);
    let decision = read(DECISION_PATH);
    let gate_source = format!("{module}\n{decision}");
    let tests = read(TESTS_PATH);
    let rollout = read(ROLLOUT_PATH);
    let rollout_tests = read(ROLLOUT_TESTS_PATH);
    let lib = read(LIB_PATH);
    let handler = read(PRODUCT_HANDLER_PATH);

    assert!(
        lib.contains("pub mod office_release_gates;"),
        "release gate module is exported from botsecurity-core"
    );
    assert!(
        lib.contains("pub mod office_release_rollout;"),
        "runtime rollout module is exported from botsecurity-core"
    );
    assert!(
        module.contains("mod decision;"),
        "release gate module is split from its pure decision layer"
    );
    for needle in [
        "include_str!(\"office_release_gates.json\")",
        "fail_closed_policy",
        "MPP_NATIVE_WRITE_CODE",
        "fallback_allowed: false",
        "RustStage::ShadowReadOnly",
        "write_allowed: false",
        "RustStage::OptInTestTenants",
        "OPT_IN_TENANTS_ENV",
        "pub fn capabilities_json()",
        "pub fn decide_by_names(",
        "pub fn capabilities_json_with_rollout(",
        "ResolvedRolloutPolicy::from_env()",
    ] {
        assert!(gate_source.contains(needle), "release gate source missing {needle:?}");
    }
    for needle in [
        "pub struct ResolvedRolloutPolicy",
        "pub fn from_pairs",
        "pub fn from_env()",
        "pub fn enforce_rust_write(",
        "ROLLBACK_ENV",
        "CONFIG_INVALID_CODE",
        "ROLLBACK_CODE",
        "SHADOW_READ_ONLY_CODE",
        "MPP_NATIVE_WRITE_CODE",
        "NATIVE_WRITE_DISABLED_CODE",
        "UNKNOWN_OUTPUT_CODE",
        "OUTPUT_FORMAT_MISMATCH_CODE",
        "opted_in_tenant_count",
        "shadow_read_only",
        "live_proof",
    ] {
        assert!(rollout.contains(needle), "rollout module missing {needle:?}");
    }
    for marker in [
        "malformed_boolean_config_fails_closed_without_leaking_raw_value",
        "unknown_release_flags_fail_closed_but_legacy_route_stays_allowed",
        "unknown_and_missing_tenants_are_refused_and_allowlist_is_redacted",
        "rollback_switch_stops_new_rust_writes_immediately",
        "shadow_mode_stays_read_only_and_writer_helper_refuses_writes",
        "mpp_native_write_stays_disabled_under_rollback_and_bad_config",
        "unconfigured_rollout_fails_closed_for_new_writes_and_preserves_legacy",
        "native_write_output_refusals_survive_rollback_and_bad_config",
        "product_capabilities_expose_resolved_rollout_honestly",
    ] {
        assert!(rollout_tests.contains(marker), "rollout test missing {marker:?}");
    }
    for marker in [
        "matrix_covers_every_format_operation_pair_and_records_capability_metadata",
        "legacy_routes_remain_allowed_when_every_new_feature_switch_is_off",
        "feature_switch_immediately_stops_opt_in_writer_without_fallback",
        "shadow_mode_is_read_only_even_when_the_operation_is_a_save",
        "test_tenant_opt_in_requires_feature_opt_in_flag_and_allowlisted_tenant",
        "unsupported_and_unknown_capabilities_fail_closed",
        "mpp_native_write_stays_disabled_even_with_every_gate_enabled",
        "native_write_metadata_covers_formats_versions_corpus_and_refusals",
        "requested_output_is_validated_against_native_write_for_all_formats",
        "capabilities_json_exposes_the_matrix_and_keeps_legacy_mpp_and_evidence_honest",
    ] {
        assert!(tests.contains(marker), "release gate Rust test missing {marker:?}");
    }
    let release_gate = read(RELEASE_WRITE_GATE_PATH);
    assert!(release_gate.contains("ResolvedRolloutPolicy::from_env()"));
    assert!(
        !release_gate.contains("if rollout.configured || rollout.rollback_active"),
        "unconfigured env must not bypass the new writer gate"
    );
    assert!(!release_gate.contains("else {\n        return Ok(())"), "no unconfigured bypass");
    for marker in ["unconfigured_default_rollout_refuses_new_docs_write_without_fallback", "disabled_unknown_and_mismatched_outputs_are_typed_refusals"] {
        assert!(release_gate.contains(marker), "write-gate test missing {marker:?}");
    }
    let story_tests = read(DOCX_STORY_TESTS_PATH);
    assert!(
        story_tests.contains("unconfigured_story_patch_fails_closed_without_writes"),
        "handler tests must prove unconfigured story-patch refusal"
    );
    let enforcement = read(ROLLOUT_ENFORCEMENT_PATH);
    for marker in [
        "unconfigured_rollout_refuses_new_routes_and_exposes_native_write_metadata",
        "all_flags_only_allow_the_docs_save_test_tenant_writer_and_refuse_shadow_writes",
    ] {
        assert!(enforcement.contains(marker), "rollout enforcement missing {marker:?}");
    }
    let book = read(BOTBOOK_PAGE);
    for needle in ["GB_OFFICE_RELEASE_ROLLBACK", "office_release_feature_disabled", "mpp_native_write_disabled", "contract-only", "not-run", "supported", "docx", "xlsx", "pptx", "mpp", "xml"] {
        assert!(book.contains(needle), "office release botbook page missing {needle:?}");
    }
    assert!(
        handler.contains("\"office_release_capabilities\""),
        "/api/product advertises office_release_capabilities"
    );
    assert!(
        handler
            .contains("botsecurity_core::office_release_gates::capabilities_json()"),
        "/api/product reads the shared release matrix instead of duplicating it"
    );
    let workflow = read(".github/workflows/ci.yml");
    assert!(
        workflow.contains("cargo test --locked -p botsecurity-core --lib office_release"),
        "CI must execute the Q05 release gate and rollout unit tests"
    );
    assert!(
        workflow.contains("handlers_api::docx_story::release_gate_tests"),
        "CI must execute the Q05 Docs story-patch release-gate tests"
    );
}

#[test]
fn release_refusal_response_adapter_and_locale_catalogs_are_wired() {
    let outcome = read("botui/ui/suite/js/office-save-outcome.js");
    let notice = read("botui/ui/suite/js/office-save-notice.js");
    let adapter = format!("{outcome}\n{notice}");
    assert!(
        outcome.contains("function isReleaseRefusal("),
        "response adapter identifies release-gate refusals without success:false"
    );
    for code in [
        "office_release_rollback_active",
        "office_release_config_invalid",
        "office_release_policy_not_fail_closed",
        "office_release_feature_disabled",
        "office_release_disabled",
        "office_release_opt_in_missing",
        "office_release_opt_in_required",
        "office_release_tenant_required",
        "office_release_tenant_not_opted_in",
        "office_release_shadow_disabled",
        "office_release_shadow_read_only",
        "office_release_write_not_allowed",
        "office_release_unsupported",
        "office_release_legacy_unsupported",
        "office_release_unknown_format",
        "office_release_unknown_operation",
        "office_release_unknown_capability",
        "office_release_ambiguous_capability",
        "office_release_unknown_output",
        "office_release_native_write_disabled",
        "office_release_output_format_mismatch",
        "mpp_native_write_disabled",
    ] {
        assert!(adapter.contains(code), "response adapter missing refusal code {code}");
    }
    let keys = [
        "office-save-reason-release-rollback",
        "office-save-reason-release-config-invalid",
        "office-save-reason-release-feature-disabled",
        "office-save-reason-release-tenant-not-opted-in",
        "office-save-reason-release-shadow-read-only",
        "office-save-reason-release-capability-unavailable",
        "office-save-reason-mpp-native-write-disabled",
        "office-save-next-step-release-rollback",
        "office-save-next-step-release-config-invalid",
        "office-save-next-step-release-feature-disabled",
        "office-save-next-step-release-tenant-not-opted-in",
        "office-save-next-step-release-shadow-read-only",
        "office-save-next-step-release-capability-unavailable",
        "office-save-next-step-mpp-native-write-disabled",
    ];
    for locale in ["en", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/office-save.ftl"));
        for key in keys {
            assert!(
                catalog.contains(key),
                "locale {locale} office-save.ftl missing {key}"
            );
        }
    }
    let workflow = read(".github/workflows/ci.yml");
    assert!(
        workflow.contains("node botui/ui/suite/tests/issue_4721_q05_release_response_offline.js"),
        "CI must execute the Q05 release refusal response adapter regression"
    );
    assert!(
        workflow.contains("cargo test --locked -p botdocs --lib handlers_api::release_write_gate::tests"),
        "CI must execute the Q05 release write-gate response tests"
    );
    let inventory = read("scripts/botcheck/offline-inventory/00_scheduled.tsv");
    assert!(
        inventory.contains("issue_4721_q05_release_response_offline.js"),
        "offline inventory must classify the Q05 response adapter regression"
    );
}
