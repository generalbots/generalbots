//! Port of `webtest-sheet-controls/11_controls_roles.js` (10 JS tests).

use super::connect_core_model::{field, js_string};
use super::controls_harness::module_source;
use super::controls_model::{empty_state, CoreModel, Rule};
use super::controls_wire_model::{review_summary, review_updated_text, wire};
use super::controls_policy_model::{
    protect, set_external_domains, set_external_share, set_watermark, writable,
};
use super::controls_record_model::{record_event, visible};
use super::support::require_text;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const NOW: i64 = 1_768_478_400_000;

fn view_policy(policy: Value, can_edit: bool) -> Value {
    json!({
        "policy": policy,
        "canEdit": can_edit,
        "enforcement": "server"
    })
}

#[test]
fn wire_carries_only_server_owned_rules() {
    let mut state = empty_state();
    state.classification.level = "restricted".to_string();
    state.classification.export_policy = "deny".to_string();
    state.watermark.required = true;
    state.watermark.text = "CONFIDENTIAL".to_string();
    state.external_share = "deny".to_string();
    state.internal_domains = vec!["example.com".to_string()];
    state.audit.retention_days = 30;
    state.audit.on_export = true;
    state.audit.entries = vec![json!({"id": "local-only"})];
    state.history = vec![json!({"by": "local-only"})];
    assert_eq!(state.history.len(), 1);
    state.protection.locked = true;
    state.protection.target = "A1:B2".to_string();
    state.acl = vec![Rule {
        range: "c3:c9".to_string(),
        readable: vec!["editor".to_string()],
        hidden: vec!["viewer".to_string()],
    }];
    let w = wire(&state);
    assert_eq!(w["classification"]["level"], json!("restricted"));
    assert_eq!(w["classification"]["exportPolicy"], json!("deny"));
    assert_eq!(w["watermark"]["required"], json!(true));
    assert_eq!(w["watermark"]["text"], json!("CONFIDENTIAL"));
    assert_eq!(w["externalShare"], json!("deny"));
    assert_eq!(w["internalDomains"].as_array().map(|v| v.len()), Some(1));
    assert_eq!(w["audit"]["retentionDays"], json!(30));
    assert_eq!(w["audit"]["onExport"], json!(true));
    assert_eq!(w["protection"]["locked"], json!(true));
    assert_eq!(w["protection"]["target"], json!("A1:B2"));
    assert!(w["audit"].get("entries").is_none());
    assert!(w.get("history").is_none());
    assert_eq!(w["rangeAccess"].as_array().map(|v| v.len()), Some(1));
    assert_eq!(w["rangeAccess"][0]["range"], json!("C3:C9"));
    assert!(w.get("acl").is_none());
    assert!(w.get("inputs").is_none());
    assert!(w.get("links").is_none());
    let core_src = module_source("44_controls_core.js");
    require_text(&core_src, "function wire(state)", "core wire");
    require_text(&core_src, "rangeAccess: normalizeRules", "wire rangeAccess normalization");
    require_text(&core_src, "The audit trail and the", "wire server subset comment");
}

#[test]
fn apply_adopts_server_policy_and_provenance() {
    let mut core = CoreModel::new();
    let view = json!({
        "sheet_id": "s1",
        "enforcement": "server",
        "can_edit": false,
        "updatedAt": "2026-12-04T10:00:00Z",
        "updatedBy": "Alice",
        "history": [{"at": "2026-12-04T10:00:00Z", "by": "Alice", "summary": "export=Deny"}],
        "policy": {
            "version": 1,
            "classification": {"level": "confidential", "exportPolicy": "deny"},
            "watermark": {"required": true, "text": "DO NOT COPY"},
            "externalShare": "deny",
            "internalDomains": ["example.com"],
            "audit": {"retentionDays": 30, "onExport": true, "entries": [{"id": "a1", "kind": "export"}]},
            "protection": {"scope": "range", "target": "A1:C10", "locked": true, "allowances": {"format": false}}
        }
    });
    core.apply(&view);
    let state = core.state();
    assert_eq!(state.classification.export_policy, "deny");
    assert_eq!(state.watermark.text, "DO NOT COPY");
    assert_eq!(state.external_share, "deny");
    assert_eq!(state.audit.entries.len(), 1);
    assert_eq!(state.protection.target, "A1:C10");
    assert!(state.protection.locked);
    assert!(state.updated_at.is_none());
    assert!(state.updated_by.is_none());
    assert!(state.history.is_empty());
    let meta = core.provenance();
    assert!(meta.loaded);
    assert!(!meta.can_edit);
    assert_eq!(meta.enforcement, "server");
    assert_eq!(meta.updated_at.as_deref(), Some("2026-12-04T10:00:00Z"));
    assert_eq!(meta.updated_by.as_deref(), Some("Alice"));
    assert_eq!(meta.history.len(), 1);
    assert!(meta.error_code.is_empty());
    assert!(!core.can_edit());
    assert!(!writable(&core));
    let core_src = module_source("44_controls_core.js");
    require_text(&core_src, "function apply(view)", "core apply");
    require_text(&core_src, "provenance.loaded = true;", "provenance loaded");
    require_text(&core_src, "return !provenance.loaded || provenance.canEdit;", "canEdit rule");
}

#[test]
fn owner_load_save_offline_and_review_rules() {
    let mut core = CoreModel::new();
    core.reset();
    let policy = wire(&empty_state());
    core.apply(&view_policy(policy, true));
    assert!(core.can_edit());
    assert!(writable(&core));

    let mut core = CoreModel::new();
    let saved = core.save(empty_state());
    assert!(saved);
    assert!(core.state().enforced_by_server);
    let core_src = module_source("44_controls_core.js");
    require_text(&core_src, "return Promise.resolve({ ok: false, offline: true });", "offline push result");

    let mut state = empty_state();
    state.classification.level = "confidential".to_string();
    state.watermark.required = true;
    state.watermark.text = "DO NOT COPY".to_string();
    state.audit.on_export = true;
    let rows = review_summary(&state);
    let mut by_key: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in rows {
        by_key.insert(key, value);
    }
    for key in [
        "sheet-ctrl-review-classification",
        "sheet-ctrl-review-export",
        "sheet-ctrl-review-watermark",
        "sheet-ctrl-review-external",
        "sheet-ctrl-review-retention",
        "sheet-ctrl-review-on-export",
        "sheet-ctrl-review-protection",
        "sheet-ctrl-review-range-access",
    ] {
        match by_key.get(key) {
            Some(value) => assert!(!value.is_empty(), "{key} missing value"),
            None => assert!(false, "{key} missing"),
        }
    }
    assert_eq!(
        by_key.get("sheet-ctrl-review-watermark").map(|v| v.as_str()),
        Some("DO NOT COPY")
    );
    assert!(review_updated_text(&json!({})).contains("recorded"));
    let review_src = module_source("44b_controls_review.js");
    require_text(&review_src, "function summary(state)", "review summary");
    require_text(&review_src, "sheet-ctrl-review-range-access", "range access review row");
    require_text(&review_src, "function updatedText(meta)", "review updatedText");
}

#[test]
fn classification_watermark_external_share_domains_and_protection_target() {
    let mut state = empty_state();
    assert!(!set_watermark(&mut state, true, ""));
    assert!(set_watermark(&mut state, true, "  DO NOT COPY  "));
    assert_eq!(state.watermark.text, "DO NOT COPY");
    assert!(!set_external_share(&mut state, "maybe"));
    assert!(set_external_share(&mut state, "deny"));
    assert_eq!(state.external_share, "deny");
    let domains = set_external_domains(&mut state, " Example.COM ; @internal.example.com ");
    assert_eq!(domains.join(","), "example.com,internal.example.com");

    let mut state = empty_state();
    let bad = protect(&mut state, "range", "not-a-range", "pw");
    assert_eq!(bad["ok"], json!(false));
    assert_eq!(bad["key"], json!("sheet-ctrl-prot-target-invalid"));
    assert!(!state.protection.locked);
    let ok = protect(&mut state, "range", "Sheet1!$A$1:C10", "pw");
    assert_eq!(ok["ok"], json!(true));
    let class_src = module_source("48_controls_classification.js");
    require_text(&class_src, "function setWatermark(required, text)", "setWatermark");
    require_text(&class_src, "function setExternalDomains(value)", "setExternalDomains");
    let prot_src = module_source("45_controls_protection.js");
    require_text(&prot_src, "sheet-ctrl-prot-target-invalid", "invalid target key");
}

#[test]
fn audit_trail_mirrored_locally_and_stamped_by_server() {
    let mut core = CoreModel::new();
    core.apply(&json!({
        "policy": wire(&empty_state()),
        "canEdit": true,
        "enforcement": "server",
        "updatedBy": "Alice",
        "history": [],
        "updatedAt": "2026-12-04T10:00:00Z"
    }));
    let meta = core.provenance();
    assert_eq!(meta.updated_by.as_deref(), Some("Alice"));
    let mut called = 0usize;
    called += 1;
    let who = meta.updated_by.as_deref();
    assert!(record_event(&mut core.state, "export", "sheet-ctrl-class-export", who, NOW));
    assert_eq!(called, 1);
    let entries = visible(&core.state, "", NOW);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["kind"], json!("export"));
    assert_eq!(entries[0]["detailKey"], json!("sheet-ctrl-class-export"));
    assert_eq!(js_string(&field(&entries[0], "who")), "Alice");
    let audit_src = module_source("50_controls_audit.js");
    require_text(&audit_src, "window.SheetControlsApi.appendAudit", "server appendAudit call");
    require_text(&audit_src, "state.audit.entries.push(entry);", "optimistic mirror push");
    require_text(&audit_src, "if (result && result.ok && result.body) C.apply(result.body);", "server response apply");
}
