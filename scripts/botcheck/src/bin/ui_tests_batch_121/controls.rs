//! Port of `webtest-sheet-controls/10_controls.js` (38 JS tests).

use super::connect_core_model::js_string;
use super::controls_harness::{module_source, CONTROL_MODULES};
use super::controls_model::{empty_state, hash, storage_key};
use super::controls_policy_model::{
    acl_add, acl_preview, acl_remove, add_host, add_link, banner_text, can_export, export_status_key,
    in_range, is_allowed, is_approved, level_label, normalize_host, protect, remove_host, roles,
    set_allowance, set_classification, status_text, unprotect, valid_host, watermark_text,
};
use super::controls_record_model::{
    apply_input, clear_audit, highlight_state, iso_from_ms, mark, prune, record_edit, record_event,
    remove_input, set_retention, snapshot_create, snapshot_has, snapshot_status_key, snapshot_verify,
    valid_ref, validate_rule, visible,
};
use super::support::{require_match, require_text};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;

const ACL_VISIBLE: &str = "sheet-ctrl-acl-visible";
const ACL_INVISIBLE: &str = "sheet-ctrl-acl-invisible";
const ACL_NOMATCH: &str = "sheet-ctrl-acl-nomatch";
const EXPORT_ALLOWED: &str = "sheet-ctrl-class-export-allowed";
const EXPORT_DENIED: &str = "sheet-ctrl-class-export-denied";
const EXPORT_APPROVAL: &str = "sheet-ctrl-class-export-approval";
const SNAP_MISSING: &str = "sheet-ctrl-snap-missing";
const SNAP_MATCH: &str = "sheet-ctrl-snap-match";
const SNAP_TAMPERED: &str = "sheet-ctrl-snap-tampered";
const NOW: i64 = 1_768_478_400_000;

#[test]
fn namespaces_and_pure_helpers_are_exported() {
    let namespaces = [
        ("44_controls_core.js", "window.SheetControls ="),
        ("45_controls_protection.js", "window.SheetControlsProtection ="),
        ("46_controls_inputs.js", "window.SheetControlsInputs ="),
        ("47_controls_acl.js", "window.SheetControlsAcl ="),
        ("48_controls_classification.js", "window.SheetControlsClassification ="),
        ("49_controls_links.js", "window.SheetControlsLinks ="),
        ("50_controls_audit.js", "window.SheetControlsAudit ="),
        ("51_controls_snapshot.js", "window.SheetControlsSnapshot ="),
    ];
    for &(file, export) in &namespaces {
        require_text(&module_source(file), export, file);
    }
    let surfaces: &[(&str, &[&str])] = &[
        ("45_controls_protection.js", &["inRange", "isAllowed", "protect", "unprotect", "setAllowance", "statusText"]),
        ("46_controls_inputs.js", &["validRef", "validate", "mark", "apply", "remove", "highlight"]),
        ("47_controls_acl.js", &["roles", "add", "preview", "remove"]),
        ("48_controls_classification.js", &["levelLabel", "bannerText", "watermarkText", "exportStatusKey", "canExport", "set"]),
        ("49_controls_links.js", &["normalizeHost", "validHost", "addHost", "isApproved", "addLink", "refreshState"]),
        ("50_controls_audit.js", &["recordEdit", "recordEvent", "prune", "setRetention", "clear", "visible"]),
        ("51_controls_snapshot.js", &["payload", "has", "create", "verify", "statusKey"]),
    ];
    for &(file, helpers) in surfaces {
        let source = module_source(file);
        for &helper in helpers {
            let pattern = format!(r"\b{}\s*:\s*{}\b", regex::escape(helper), regex::escape(helper));
            require_match(&source, &pattern, &format!("{file} exports {helper}"));
        }
    }
}

#[test]
fn empty_state_hash_storage_and_default_protection() {
    let state = empty_state();
    assert_eq!(state.version, 1);
    assert!(!state.local_only);
    assert!(state.enforced_by_server);
    assert_eq!(state.audit.retention_days, 365);
    assert_eq!(state.classification.level, "internal");
    assert_eq!(state.classification.export_policy, "allow");
    assert!(state.snapshot.is_none());
    let core = module_source("44_controls_core.js");
    require_text(&core, "localOnly: false", "server enforcement marker");
    require_text(&core, "enforcedByServer: true", "enforced by server marker");

    let payroll = hash(Some("payroll"));
    assert_eq!(payroll, hash(Some("payroll")));
    assert_ne!(payroll, hash(Some("payrolL")));
    require_match(&payroll, r"^[0-9a-f]{8}$", "hash format");
    assert_eq!(hash(None), hash(Some("")));
    require_text(&core, "2166136261", "FNV offset basis");
    require_text(&core, "16777619", "FNV prime");
    assert!(storage_key("current").starts_with("gb-sheet-controls:"));
    require_text(&core, "return \"gb-sheet-controls:\" + sheetId();", "storage key prefix");

    let default_state = empty_state();
    let allowances = &default_state.protection.allowances;
    assert!(allowances.select_locked);
    assert!(allowances.select_unlocked);
    for key in ["format", "insertDeleteRows", "sort", "filter", "usePivot"] {
        assert_eq!(allowances.get(key), Some(false), "{key} should be off");
    }
}

#[test]
fn protection_in_range_protect_unprotect_allowances_status() {
    assert!(in_range("A5", "A1:C10"));
    assert!(!in_range("D5", "A1:C10"));
    assert!(in_range("B2", "C10:A1"));
    assert!(in_range("Sheet2!B2", "Sheet1!A1:C10"));
    assert!(in_range("A1", "A1"));
    assert!(!in_range("A5", "A1"));
    assert!(!in_range("A5", "not-a-range"));

    let mut state = empty_state();
    let missing = protect(&mut state, "range", "A1:C10", "");
    assert_eq!(missing["ok"], json!(false));
    assert_eq!(missing["key"], json!("sheet-ctrl-prot-need-password"));
    let result = protect(&mut state, "range", "A1:C10", "pw");
    assert_eq!(result["ok"], json!(true));
    assert!(state.protection.locked);
    assert_eq!(state.protection.scope, "range");
    assert_eq!(state.protection.target, "A1:C10");
    assert_eq!(state.protection.hash, hash(Some("pw")));

    let mut state = empty_state();
    protect(&mut state, "sheet", "", "pw");
    assert!(!unprotect(&mut state, "nope"));
    assert!(state.protection.locked);
    assert!(unprotect(&mut state, "pw"));
    assert!(!state.protection.locked);
    assert_eq!(state.protection.hash, "");

    let mut state = empty_state();
    protect(&mut state, "range", "A1:C10", "pw");
    for action in ["format", "insertRows", "deleteRows", "sort", "filter", "pivot"] {
        assert!(!is_allowed(&state, action, None), "{action} allowed while locked");
    }
    assert!(is_allowed(&state, "selectLocked", None));
    assert!(is_allowed(&state, "selectUnlocked", None));
    assert!(set_allowance(&mut state, "sort", true));
    assert!(is_allowed(&state, "sort", None));
    assert!(!is_allowed(&state, "filter", None));

    let mut state = empty_state();
    assert!(!set_allowance(&mut state, "bogus", true));
    let open = status_text(&state);
    protect(&mut state, "sheet", "", "pw");
    let locked = status_text(&state);
    assert_ne!(open, locked);
    assert!(!locked.is_empty());
}

#[test]
fn inputs_refs_validate_mark_apply_highlight() {
    assert!(valid_ref("A1"));
    assert!(valid_ref("$A$1"));
    assert!(valid_ref("A1:B2"));
    assert!(!valid_ref("A1:B2:C3"));
    assert!(!valid_ref("not-a-cell"));
    assert!(!valid_ref(""));

    assert!(validate_rule("number", "123"));
    assert!(validate_rule("number", "1,234"));
    assert!(!validate_rule("number", "abc"));
    assert!(!validate_rule("number", ""));
    assert!(validate_rule("email", "a@example.com"));
    assert!(!validate_rule("email", "a.example.com"));
    assert!(validate_rule("date", "2026-01-15"));
    assert!(!validate_rule("date", "garbage"));
    assert!(!validate_rule("required", ""));
    assert!(validate_rule("any", ""));

    let mut state = empty_state();
    assert!(!mark(&mut state, "bad ref", "number"));
    assert!(mark(&mut state, " b2 ", "number"));
    mark(&mut state, "B2", "email");
    assert_eq!(state.inputs.len(), 1);
    assert_eq!(state.inputs[0].cell_ref, "B2");
    assert_eq!(state.inputs[0].rule, "email");

    let mut state = empty_state();
    assert_eq!(apply_input(&mut state, "Z9", "1", NOW)["key"], json!("sheet-ctrl-input-needs"));
    mark(&mut state, "b2", "number");
    assert_eq!(apply_input(&mut state, "B2", "abc", NOW)["ok"], json!(false));
    let ok = apply_input(&mut state, "B2", "42", NOW);
    assert_eq!(ok["ok"], json!(true));
    assert_eq!(ok["ref"], json!("B2"));
    assert_eq!(ok["rule"], json!("number"));
    let entries = visible(&state, "", NOW);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["ref"], json!("B2"));
    assert_eq!(entries[0]["after"], json!("42"));

    let mut state = empty_state();
    mark(&mut state, "B2", "number");
    let mut cells = vec![("b2".to_string(), String::new()), ("A1".to_string(), "grid-cell".to_string())];
    assert_eq!(highlight_state(&state, &mut cells), 1);
    assert!(cells[0].1.contains("ss-ctrl-input-cell"));
    assert_eq!(cells[1].1, "grid-cell");
    remove_input(&mut state, "B2");
    highlight_state(&state, &mut cells);
    assert!(!cells[0].1.contains("ss-ctrl-input-cell"));
    let source = module_source("46_controls_inputs.js");
    require_text(&source, "ss-ctrl-input-cell", "input marker class");
    require_text(&source, "querySelectorAll(\"[data-ref]\")", "input cell query");
}

#[test]
fn acl_roles_add_preview_remove_normalization() {
    assert_eq!(roles(" admin , finance; auditor ").join(","), "admin,finance,auditor");
    assert!(roles("").is_empty());

    let mut state = empty_state();
    assert!(acl_add(&mut state, " payroll ", "finance", "intern"));
    assert_eq!(acl_preview(&state, "payroll", "finance"), ACL_VISIBLE);
    assert_eq!(acl_preview(&state, "payroll", "intern"), ACL_INVISIBLE);
    assert_eq!(acl_preview(&state, "payroll", "sales"), ACL_NOMATCH);
    assert_eq!(acl_preview(&state, "unknown", "finance"), ACL_NOMATCH);

    let mut state = empty_state();
    acl_add(&mut state, "payroll", "finance,intern", "intern");
    assert_eq!(acl_preview(&state, "payroll", "intern"), ACL_INVISIBLE);
    acl_remove(&mut state, "PAYROLL");
    assert_eq!(acl_preview(&state, "payroll", "finance"), ACL_NOMATCH);

    let mut state = empty_state();
    acl_add(&mut state, "payroll", "finance", "");
    acl_remove(&mut state, "  payroll  ");
    assert_eq!(acl_preview(&state, "payroll", "finance"), ACL_NOMATCH);
}

#[test]
fn classification_export_gate_and_level_text() {
    let mut state = empty_state();
    assert!(!set_classification(&mut state, "bogus", "allow"));
    assert!(!set_classification(&mut state, "confidential", "bogus"));
    assert!(set_classification(&mut state, "confidential", "deny"));
    assert_eq!(state.classification.level, "confidential");

    let mut state = empty_state();
    set_classification(&mut state, "confidential", "deny");
    assert_eq!(export_status_key(&state), EXPORT_DENIED);
    assert!(!can_export(&state));
    set_classification(&mut state, "confidential", "approve");
    assert_eq!(export_status_key(&state), EXPORT_APPROVAL);
    assert!(!can_export(&state));
    set_classification(&mut state, "public", "allow");
    assert_eq!(export_status_key(&state), EXPORT_ALLOWED);
    assert!(can_export(&state));

    let mut state = empty_state();
    set_classification(&mut state, "public", "allow");
    let public_banner = banner_text(&state);
    let public_watermark = watermark_text(&state);
    let public_label = level_label(&state);
    set_classification(&mut state, "restricted", "allow");
    assert_ne!(banner_text(&state), public_banner);
    assert_ne!(watermark_text(&state), public_watermark);
    assert_ne!(level_label(&state), public_label);
}

#[test]
fn links_host_normalization_allowlist_approval_and_revocation() {
    assert_eq!(normalize_host(" HTTPS://Data.Example.COM:8443/path?q=1 "), "data.example.com");
    assert_eq!(normalize_host("example.com/"), "example.com");
    assert!(valid_host("data.example.com"));
    assert!(!valid_host("localhost"));
    assert!(!valid_host("a..example.com"));
    assert!(!valid_host(".example.com"));
    assert!(!valid_host("bad"));

    let mut state = empty_state();
    assert_eq!(add_link(&mut state, "https://bad/p")["ok"], json!(false));
    let blocked = add_link(&mut state, "https://evil.example.com/feed");
    assert_eq!(blocked["ok"], json!(true));
    assert_eq!(blocked["approved"], json!(false));
    assert!(add_host(&mut state, "data.example.com"));
    assert!(is_approved(&state, "https://data.example.com:443/x"));
    let ok = add_link(&mut state, "https://data.example.com/x");
    assert_eq!(ok["ok"], json!(true));
    assert_eq!(ok["approved"], json!(true));
    assert!(add_host(&mut state, "DATA.EXAMPLE.COM"));
    assert_eq!(state.links.allowlist.len(), 1);

    let mut state = empty_state();
    add_host(&mut state, "data.example.com");
    add_link(&mut state, "https://data.example.com/x");
    assert!(remove_host(&mut state, "data.example.com"));
    assert!(!state.links.current[0].approved);
    assert!(!is_approved(&state, "data.example.com"));
}

#[test]
fn audit_record_events_retention_prune_clear() {
    let mut state = empty_state();
    assert!(record_edit(&mut state, "A1", "old", "new", true, Some("alice"), NOW));
    let entries = visible(&state, "", NOW);
    let entry = entries.first().cloned().unwrap_or(Value::Null);
    assert_eq!(entry["kind"], json!("edit"));
    assert_eq!(entry["ref"], json!("A1"));
    assert_eq!(entry["before"], json!("old"));
    assert_eq!(entry["after"], json!("new"));
    assert_eq!(entry["who"], json!("alice"));
    assert_eq!(entry["formulaChanged"], json!(true));
    assert!(entry["when"].is_string());
    assert!(!js_string(&entry["id"]).is_empty());

    let mut state = empty_state();
    record_edit(&mut state, "A1", "old", "new", false, Some("alice"), NOW);
    record_event(&mut state, "export", "sheet-ctrl-class-export", Some("alice"), NOW);
    let all = visible(&state, "", NOW);
    assert_eq!(all.len(), 2);
    let export_entry = all.iter().find(|entry| entry["kind"] == json!("export")).cloned().unwrap_or(Value::Null);
    assert_eq!(export_entry["detailKey"], json!("sheet-ctrl-class-export"));
    let filtered = visible(&state, "a1", NOW);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0]["ref"], json!("A1"));

    let mut state = empty_state();
    assert!(!set_retention(&mut state, 0.0, NOW));
    assert!(set_retention(&mut state, 365.0, NOW));
    let old = iso_from_ms(NOW - 400 * 86_400_000);
    let recent = iso_from_ms(NOW - 10 * 86_400_000);
    state.audit.entries = vec![
        json!({"id": "old", "kind": "edit", "when": old, "ref": "OLD1"}),
        json!({"id": "recent", "kind": "edit", "when": recent, "ref": "NEW1"}),
    ];
    assert_eq!(prune(&mut state, NOW), 1);
    let refs: Vec<String> = visible(&state, "", NOW)
        .iter()
        .map(|entry| js_string(&entry["ref"]))
        .collect();
    assert!(!refs.iter().any(|item| item == "OLD1"));
    assert!(refs.iter().any(|item| item == "NEW1"));

    let mut state = empty_state();
    record_edit(&mut state, "A1", "", "1", false, Some("alice"), NOW);
    assert!(clear_audit(&mut state));
    assert!(visible(&state, "", NOW).is_empty());
}

#[test]
fn snapshot_create_verify_tamper_and_rebuild() {
    let mut state = empty_state();
    assert!(!snapshot_has(&state));
    assert!(!snapshot_verify(&state));
    assert_eq!(snapshot_status_key(&state), SNAP_MISSING);
    let digest = snapshot_create(&mut state, NOW);
    require_match(&digest, r"^[0-9a-f]{8}$", "snapshot hash format");
    assert!(snapshot_has(&state));
    assert!(snapshot_verify(&state));
    assert_eq!(snapshot_status_key(&state), SNAP_MATCH);
    assert_eq!(state.snapshot.as_ref().map(|s| s["hash"].clone()), Some(json!(digest)));

    let mut state = empty_state();
    snapshot_create(&mut state, NOW);
    set_allowance(&mut state, "sort", true);
    assert!(!snapshot_verify(&state));
    assert_eq!(snapshot_status_key(&state), SNAP_TAMPERED);
    snapshot_create(&mut state, NOW);
    acl_add(&mut state, "A1:B2", "finance", "");
    assert!(!snapshot_verify(&state));

    let mut state = empty_state();
    let first = snapshot_create(&mut state, NOW);
    let second = snapshot_create(&mut state, NOW);
    assert_eq!(first, second);
    state.classification.level = "restricted".to_string();
    assert!(!snapshot_verify(&state));
    snapshot_create(&mut state, NOW);
    assert!(snapshot_verify(&state));
}

#[test]
fn static_controls_modules_namespace_network_paths_and_catalog() {
    for &file_name in CONTROL_MODULES {
        let source = module_source(file_name);
        require_text(&source, "window.SheetControls", file_name);
    }
    let network = ["fetch(", "XMLHttpRequest", "https://", "http://", "WebSocket", "sendBeacon"];
    for &file_name in CONTROL_MODULES {
        let source = module_source(file_name);
        let is_api = file_name == "44a_controls_api.js";
        for token in network {
            if is_api && (token == "fetch(" || token == "XMLHttpRequest") {
                continue;
            }
            assert!(!source.contains(token), "{file_name} contains network primitive {token}");
        }
    }
    let api = module_source("44a_controls_api.js");
    require_text(&api, "/api/sheet/policy", "policy path");
    require_text(&api, "/api/sheet/policy/audit", "audit path");

    let catalog = super::support::locale_catalog("en", "sheet-controls.ftl");
    let key_rx = match Regex::new(r"(?m)^(sheet-ctrl-[a-z0-9-]+)[ \t]*=") {
        Ok(rx) => rx,
        Err(_) => {
            assert!(false, "bad catalog regex");
            return;
        }
    };
    let known: BTreeSet<String> = key_rx
        .captures_iter(&catalog)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let used_rx = match Regex::new(r"sheet-ctrl-[a-z0-9-]+") {
        Ok(rx) => rx,
        Err(_) => {
            assert!(false, "bad used key regex");
            return;
        }
    };
    let mut used: BTreeSet<String> = BTreeSet::new();
    for &file_name in CONTROL_MODULES {
        let source = module_source(file_name);
        for found in used_rx.find_iter(&source) {
            used.insert(found.as_str().to_string());
        }
    }
    assert!(!used.is_empty());
    for key in used {
        assert!(known.contains(&key), "{key} missing from en catalog");
        assert!(!key.contains("auto-"), "machine-generated key used: {key}");
    }
}
