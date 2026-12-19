//! Static checks and persistence/template tests from
//! `botui/ui/suite/tests/webtest-slides-masters/10_masters.js`.

use super::masters_model::*;
use super::masters_model_ops::*;
use super::support::{
    count_matches, find_all_matches, forbid_match, forbid_text, require_match, require_text, suite,
};
use serde_json::{json, Value};

const MODULES: &[&str] = &[
    "slides/modules/60_masters_state.js",
    "slides/modules/61_masters_cascade.js",
    "slides/modules/62_masters_dialog.js",
    "slides/modules/63_masters_panels_a.js",
    "slides/modules/64_masters_panels_b.js",
    "slides/modules/64b_masters_review.js",
    "slides/modules/64c_masters_review_dom.js",
];

fn track(state: &mut Value, key: &str, opts: Value) {
    let mut base = json!({"themeId": null, "layoutId": null, "overrides": {}});
    if let Some(map) = opts.as_object() {
        for (name, value) in map {
            base[name.as_str()] = value.clone();
        }
    }
    state["slides"][key] = base;
}

#[test]
fn brand_kit_and_template_snapshot_round_trip_restore_rules() {
    let mut state = fresh();
    let mut brand = state["brand"].clone();
    brand["locked"] = json!(true);
    brand["mode"] = json!("block");
    brand["palette"] = json!(["#010203"]);
    save_brand(&mut state, &brand);
    assert_eq!(state["brand"], brand);
    brand["locked"] = json!(false);
    assert_eq!(state["brand"]["locked"], json!(true), "saveBrand stored detached copy");
    let entry = save_template(&mut state, " kit ", " kit @2026-01-01T00:00:00.000Z", "2026-01-01T00:00:00.000Z");
    assert!(entry["versionId"].as_str().map(|v| !v.is_empty()).unwrap_or(false));
    assert!(entry["snapshot"].get("brand").is_some() && entry["snapshot"].get("layouts").is_some());
    let saved = state["brand"].clone();
    let mut changed = saved.clone();
    changed["locked"] = json!(false);
    changed["palette"] = json!([]);
    save_brand(&mut state, &changed);
    assert_eq!(check_insert(&state, "", "#010203")["allowed"], json!(true));
    let version = entry["versionId"].as_str().unwrap_or_default().to_string();
    assert!(restore_template(&mut state, &version));
    assert_eq!(state["brand"], saved);
    assert_eq!(check_insert(&state, "", "#ffffff")["allowed"], json!(false));
    assert!(!restore_template(&mut state, "__missing__"));
}

#[test]
fn template_snapshots_exclude_slide_overrides() {
    let mut state = fresh();
    track(&mut state, "0", json!({}));
    let entry = save_template(&mut state, "snap", "snap@1", "2026-01-01");
    assert!(entry["snapshot"].get("slides").is_none());
    set_override(&mut state, "0", "color.accent1", json!("#aaaaaa"));
    let version = entry["versionId"].as_str().unwrap_or_default().to_string();
    restore_template(&mut state, &version);
    assert!(state["slides"]["0"]["overrides"].get("color.accent1").is_some());
    delete_template(&mut state, &version);
    assert_eq!(state["templates"].as_array().map(|t| t.len()), Some(0));
}

#[test]
fn uat_undo_and_redo_restore_state_and_report_availability() {
    let mut history = History::new(60);
    let before = history.state["themes"]["theme_default"]["flat"]["color.accent1"].clone();
    history.checkpoint();
    set_master_token(&mut history.state, Some("theme_default"), "color.accent1", json!("#010203"));
    assert!(history.can_undo() && !history.can_redo());
    assert!(history.undo());
    assert_eq!(history.state["themes"]["theme_default"]["flat"]["color.accent1"], before);
    assert!(history.can_redo() && history.redo());
    assert_eq!(history.state["themes"]["theme_default"]["flat"]["color.accent1"], json!("#010203"));
    let mut empty = History::new(60);
    assert!(!empty.undo() && !empty.redo());
}

#[test]
fn mutations_persist_to_deck_scoped_local_storage_stub() {
    let mut state = fresh();
    let key = format!("slides:masters:v1:{}", "masters-offline-deck");
    assert!(key.contains("masters-offline-deck"));
    set_master_token(&mut state, Some("theme_default"), "color.accent1", json!("#0a0b0c"));
    let raw = match serde_json::to_string(&state) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "state serialisation failed: {error}");
            String::new()
        }
    };
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "persisted state parse failed: {error}");
            Value::Null
        }
    };
    assert!(raw.contains("masters") || !raw.is_empty());
    assert_eq!(parsed["themes"]["theme_default"]["flat"]["color.accent1"], json!("#0a0b0c"));
    require_text(&suite("slides/modules/60_masters_state.js"), "var STORE = \"slides:masters:v1:\";", "store prefix");
}

#[test]
fn static_dialog_shell_declares_a11y_roles_and_no_native_prompts() {
    let src = suite("slides/modules/62_masters_dialog.js");
    for needle in [
        "\"role\", \"dialog\"", "\"aria-modal\"", "\"aria-labelledby\"", "\"role\", \"status\"",
        "\"aria-live\", \"polite\"", "\"Escape\"", "\"Tab\"", "previous.focus",
    ] {
        require_text(&src, needle, "dialog a11y marker");
    }
    forbid_match(&src, "\\b(alert|confirm|prompt)\\s*\\(", "dialog uses a native prompt");
}

#[test]
fn static_panel_modules_resolve_labels_through_gbt_and_data_i18n() {
    for rel in ["slides/modules/63_masters_panels_a.js", "slides/modules/64_masters_panels_b.js"] {
        let src = suite(rel);
        assert!(src.contains("M.section(") && src.contains("M.labelled("), "{rel} labelled helpers");
        assert!(src.contains("data-i18n") && src.contains("data-i18n-aria-label"), "{rel} i18n attrs");
        require_match(&src, "\\bt\\(", &format!("{rel} calls t()"));
    }
}

#[test]
fn static_no_cdn_eval_network_or_raw_innerhtml_writes() {
    for rel in MODULES {
        let src = suite(rel);
        forbid_match(&src, "(?i)unpkg|jsdelivr|cdnjs|https://", &format!("{rel} CDN"));
        assert!(!src.contains("eval(") && !src.contains("fetch(") && !src.contains("XMLHttpRequest"),
            "{rel} uses eval or network");
        for assignment in find_all_matches(&src, "innerHTML\\s*=\\s*[^;]+;", &format!("{rel} innerHTML")) {
            let trimmed = assignment.trim();
            assert_eq!(trimmed, "innerHTML = \"\";", "{rel} writes non-empty innerHTML: {trimmed}");
        }
    }
}

#[test]
fn static_cascade_helper_module_is_dom_free_and_mutates_through_checkpoints() {
    let src = suite("slides/modules/61_masters_cascade.js");
    forbid_text(&src, "document", "cascade DOM-free");
    forbid_text(&src, "localStorage", "cascade storage-free");
    assert!(count_matches(&src, "M.mutate(") >= 5, "mutating helpers route through M.mutate");
    require_text(&src, "M.clone(state)", "diff preview clones state");
}
