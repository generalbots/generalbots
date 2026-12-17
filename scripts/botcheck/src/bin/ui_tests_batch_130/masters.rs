//! Rust port of `botui/ui/suite/tests/webtest-slides-masters/10_masters.js`.
//! Runtime assertions run against the Rust mirror in `masters_model.rs`;
//! DOM-bound tests use the same static source checks as the JavaScript suite.

use super::masters_model::*;
use super::masters_model_ops::*;
use super::support::{require_all, require_text, suite};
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

fn add_alt_theme(state: &mut Value, accent: &str) {
    let mut flat = default_flat();
    flat["color.accent1"] = json!(accent);
    state["themes"]["theme_alt"] = json!({"id": "theme_alt", "name": "T2", "flat": flat});
}

fn has_change(rows: &[Value], key: &str) -> bool {
    rows.iter().any(|row| {
        row.get("changes")
            .and_then(|c| c.as_array())
            .map(|changes| changes.iter().any(|c| c.get("key").and_then(|k| k.as_str()) == Some(key)))
            .unwrap_or(false)
    })
}

fn strings(list: Option<&[String]>) -> Option<Vec<String>> {
    list.map(|items| items.to_vec())
}

#[test]
fn all_seven_modules_bind_namespace_and_expose_helpers() {
    for rel in MODULES {
        let source = suite(rel);
        require_text(&source, "window.GBSlidesMasters = window.GBSlidesMasters || {}", "namespace bind");
    }
    let state = suite("slides/modules/60_masters_state.js");
    require_all(&state, &[
        "M.tr = function", "M.load = function", "M.init = function", "M.save = function",
        "M.clone = function", "M.deckId = function", "M.storeKey = function",
        "M.defaultFlat = defaultFlat", "M.mutate = function", "M.setMasterToken = function",
        "M.undo = function", "M.redo = function", "M.canUndo = function", "M.canRedo = function",
        "M.theme = function", "M.layout = function", "M.slide = function", "M.slideKey = function",
    ], "state module API");
    let cascade = suite("slides/modules/61_masters_cascade.js");
    require_all(&cascade, &[
        "M.themeFor = function", "M.layoutFor = function", "M.resolve = function",
        "M.effectiveStyle = function", "M.setOverride = function", "M.clearOverride = function",
        "M.diffApply = function", "M.applyTheme = function", "M.applyLayout = function",
        "M.addLayout = function", "M.duplicateLayout = function", "M.renameLayout = function",
        "M.deleteLayout = function", "M.setLayoutField = function", "M.setPlaceholder = function",
        "M.fontAllowed = function", "M.colorAllowed = function", "M.checkInsert = function",
        "M.saveBrand = function", "M.saveTemplate = function", "M.deleteTemplate = function",
        "M.restoreTemplate = function",
    ], "cascade module API");
    let dialog = suite("slides/modules/62_masters_dialog.js");
    require_all(&dialog, &[
        "M.el = function", "M.labelled = function", "M.button = function", "M.textField = function",
        "M.selectField = function", "M.status = function", "M.openDialog = function",
    ], "dialog module API");
    require_all(&suite("slides/modules/63_masters_panels_a.js"), &[
        "M.tokenLabelKey = function", "M.sourceLabel = function", "M.buildThemePanel = function",
        "M.buildInheritPanel = function", "M.buildApplyPanel = function",
    ], "panels A API");
    require_all(&suite("slides/modules/64_masters_panels_b.js"), &[
        "M.buildLayoutPanel = function", "M.buildBrandPanel = function", "M.buildTemplatesPanel = function",
    ], "panels B API");
    require_all(&suite("slides/modules/64b_masters_review.js"), &[
        "M.review = Q.review", "M.reviewSummary = Q.summary", "M.applyReviewSuggestion = Q.applySuggestion",
    ], "review API");
    require_all(&suite("slides/modules/64c_masters_review_dom.js"), &[
        "M.reviewContent = function", "return { content: content, media: null };",
    ], "review DOM API");
    require_text(&suite("slides/modules/64_masters_panels_b.js"), "M.buildReviewPanel = function", "review panel");
    let empty = fresh();
    assert_eq!(empty["slides"], json!({}), "fresh deck has no rendered content");
}

#[test]
fn fresh_state_is_deterministic_with_one_complete_default_theme() {
    let a = fresh();
    let b = fresh();
    assert_eq!(a, b, "fresh() is deterministic");
    assert_eq!(a["version"], json!(1));
    assert!(a["master"]["name"].is_string(), "master record malformed");
    assert_eq!(a["themes"].as_object().map(|m| m.len()), Some(1));
    assert_eq!(a["layouts"].as_array().map(|l| l.len()), Some(3));
    assert_eq!(a["slides"].as_object().map(|s| s.len()), Some(0));
    let flat = &a["themes"]["theme_default"]["flat"];
    for key in TOKEN_KEYS {
        assert!(has_key(flat, key), "token missing: {key}");
    }
    assert_eq!(a["brand"]["locked"], json!(false));
    assert_eq!(a["brand"]["mode"], json!("warn"));
    assert_eq!(a["templates"], json!([]));
}

#[test]
fn set_master_token_updates_theme_and_reports_inheriting_slides() {
    let mut history = History::new(60);
    let mut state = history.state.clone();
    let before = theme(&state, "theme_default")
        .and_then(|t| t["flat"]["color.accent1"].as_str().map(str::to_string))
        .unwrap_or_default();
    history.checkpoint();
    let affected = set_master_token(&mut state, Some("theme_default"), "color.accent1", json!("#abcabc"));
    history.state = state.clone();
    assert!(affected.is_empty(), "empty deck has no affected slides");
    let after = theme(&state, "theme_default")
        .and_then(|t| t["flat"]["color.accent1"].as_str().map(str::to_string))
        .unwrap_or_default();
    assert_eq!(after, "#abcabc");
    assert_ne!(before, after);
    assert!(history.can_undo(), "mutation checkpointed");
    track(&mut history.state, "0", json!({}));
    assert_eq!(set_master_token(&mut history.state, Some("theme_default"), "font.minor", json!("M")), vec!["0"]);
}

#[test]
fn unknown_theme_or_token_write_is_noop_with_empty_affected_list() {
    let mut state = fresh();
    let snap = state.clone();
    assert!(set_master_token(&mut state, Some("__missing__"), "color.accent1", json!("#000000")).is_empty());
    assert_eq!(state, snap, "unknown theme mutated state");
    assert!(set_master_token(&mut state, Some("theme_default"), "__missing__", json!("x")).is_empty());
}

#[test]
fn layout_create_duplicate_rename_and_field_edit_are_deterministic() {
    let mut state = fresh();
    let created = add_layout(&mut state, "layout_1", "Appendix");
    assert_eq!(created["id"], json!("layout_1"));
    assert_eq!(state["layouts"].as_array().map(|l| l.len()), Some(4));
    let source = layout(&state, "layout_title").cloned().unwrap_or(Value::Null);
    let mut copy = duplicate_layout(&mut state, "layout_title", "layout_2").unwrap_or(Value::Null);
    assert_eq!(copy["id"], json!("layout_2"));
    assert_ne!(copy["name"], source["name"]);
    assert_eq!(copy["placeholders"], source["placeholders"]);
    copy["placeholders"]["title"]["x"] = json!(999);
    assert_ne!(layout(&state, "layout_title").map(|l| l["placeholders"]["title"]["x"].clone()), Some(json!(999)));
    rename_layout(&mut state, "layout_2", "Keynote");
    assert_eq!(layout(&state, "layout_2").map(|l| l["name"].clone()), Some(json!("Keynote")));
    assert_ne!(source["name"], json!("Keynote"));
    set_layout_field(&mut state, "layout_2", "background", json!("#010203"));
    assert_eq!(layout(&state, "layout_2").map(|l| l["background"].clone()), Some(json!("#010203")));
    assert!(delete_layout(&mut state, "layout_2"));
    assert_eq!(state["layouts"].as_array().map(|l| l.len()), Some(4));
}

#[test]
fn layout_deletion_guards_last_item_and_clears_slide_references() {
    let mut state = fresh();
    track(&mut state, "0", json!({"layoutId": "layout_body"}));
    assert!(delete_layout(&mut state, "layout_body"));
    assert_eq!(state["slides"]["0"]["layoutId"], Value::Null);
    let ids: Vec<String> = state["layouts"]
        .as_array()
        .map(|items| items.iter().filter_map(|l| l["id"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    for id in ids.iter().take(ids.len().saturating_sub(1)) {
        assert!(delete_layout(&mut state, id), "layout deletion failed");
    }
    assert_eq!(state["layouts"].as_array().map(|l| l.len()), Some(1));
    let remaining = state["layouts"][0]["id"].as_str().unwrap_or_default().to_string();
    assert!(!delete_layout(&mut state, &remaining), "last layout was deletable");
}

#[test]
fn set_placeholder_stores_detached_geometry_on_one_layout_only() {
    let mut state = fresh();
    let mut geo = json!({"x": 7, "y": 8, "w": 9, "h": 10});
    set_placeholder(&mut state, "layout_title", "title", geo.clone());
    geo["x"] = json!(999);
    assert_eq!(layout(&state, "layout_title").map(|l| l["placeholders"]["title"]["x"].clone()), Some(json!(7)));
    let body_has_custom = layout(&state, "layout_body")
        .and_then(|l| l["placeholders"].get("custom"))
        .is_some();
    assert!(!body_has_custom);
    set_placeholder(&mut state, "layout_body", "custom", json!({"x": 1, "y": 2, "w": 3, "h": 4}));
    assert!(layout(&state, "layout_body").and_then(|l| l["placeholders"].get("custom")).is_some());
    assert!(layout(&state, "layout_title").and_then(|l| l["placeholders"].get("custom")).is_none());
}

#[test]
fn all_nine_placeholder_roles_bind_to_real_theme_tokens() {
    assert_eq!(ROLES.len(), 9);
    let bindings = role_bindings();
    for role in ROLES {
        let binding = match bindings.get(role) {
            Some(value) => value,
            None => {
                assert!(false, "role has no token binding: {role}");
                continue;
            }
        };
        if let Some(map) = binding.as_object() {
            for (_prop, value) in map {
                let token = value.as_str().unwrap_or_default();
                assert!(TOKEN_KEYS.contains(&token), "role {role} binds unknown token: {token}");
            }
        }
    }
    assert!(!EFFECTS.is_empty(), "effect styles declared");
}

#[test]
fn fresh_layouts_carry_role_specific_geometry() {
    let state = fresh();
    let title = layout(&state, "layout_title").cloned().unwrap_or(Value::Null);
    let body = layout(&state, "layout_body").cloned().unwrap_or(Value::Null);
    assert!(title["placeholders"].get("title").is_some() && title["placeholders"].get("subtitle").is_some());
    assert!(title["placeholders"].get("body").is_none());
    assert!(body["placeholders"].get("body").is_some() && body["placeholders"].get("subtitle").is_none());
    for item in state["layouts"].as_array().cloned().unwrap_or_default() {
        if let Some(placeholders) = item["placeholders"].as_object() {
            for (role, geo) in placeholders {
                assert!(ROLES.contains(&role.as_str()), "unknown role {role}");
                for axis in ["x", "y", "w", "h"] {
                    assert!(geo.get(axis).and_then(|v| v.as_f64()).is_some(), "non-number geometry");
                }
                assert!(geo["w"].as_f64().unwrap_or(0.0) > 0.0 && geo["h"].as_f64().unwrap_or(0.0) > 0.0);
            }
        }
    }
}

#[test]
fn layout_theme_overrides_resolve_per_layout_below_slide_overrides() {
    let mut state = fresh();
    set_layout_field(&mut state, "layout_title", "themeOverrides", json!({"color.accent2": "#123456"}));
    track(&mut state, "0", json!({"layoutId": "layout_title"}));
    track(&mut state, "1", json!({"layoutId": "layout_body"}));
    let inherited = resolve(&state, "0", "color.accent2");
    assert_eq!(inherited["value"], json!("#123456"));
    assert_eq!(inherited["source"], json!("layout"));
    assert_eq!(inherited["explicit"], json!(false));
    assert_eq!(resolve(&state, "1", "color.accent2")["source"], json!("master"));
    set_override(&mut state, "0", "color.accent2", json!("#654321"));
    let over = resolve(&state, "0", "color.accent2");
    assert_eq!(over["value"], json!("#654321"));
    assert_eq!(over["source"], json!("slide"));
    assert_eq!(over["explicit"], json!(true));
    clear_override(&mut state, "0", "color.accent2");
    assert_eq!(resolve(&state, "0", "color.accent2")["source"], json!("layout"));
}

#[test]
fn resolve_follows_slide_layout_master_none_and_reports_source() {
    let mut state = fresh();
    add_alt_theme(&mut state, "#111111");
    set_layout_field(&mut state, "layout_title", "themeOverrides", json!({"color.accent3": "#aaaaaa"}));
    track(&mut state, "0", json!({
        "layoutId": "layout_title", "themeId": "theme_alt",
        "overrides": {"color.accent3": "#bbbbbb", "color.accent1": "#cccccc"}
    }));
    assert_eq!(resolve(&state, "0", "color.accent3")["source"], json!("slide"));
    assert_eq!(resolve(&state, "0", "color.accent1")["source"], json!("slide"));
    assert_eq!(resolve(&state, "0", "color.accent4")["source"], json!("master"));
    let missing = resolve(&state, "0", "__missing__");
    assert_eq!(missing["value"], Value::Null);
    assert_eq!(missing["source"], json!("none"));
    assert_eq!(missing["explicit"], json!(false));
    track(&mut state, "1", json!({"layoutId": "layout_body", "themeId": "theme_alt"}));
    assert_eq!(resolve(&state, "1", "color.accent3")["value"], default_flat()["color.accent3"]);
    let mut slide = json!({"themeId": "__missing__"});
    assert!(theme_for(&state, Some(&slide)).is_none());
    slide = json!({"layoutId": "__missing__"});
    assert!(layout_for(&state, Some(&slide)).is_none());
    assert_eq!(theme_for(&state, None), Some(state["themes"]["theme_default"].clone()));
}

#[test]
fn effective_style_covers_every_token_with_flags() {
    let mut state = fresh();
    track(&mut state, "0", json!({}));
    let eff = effective_style(&state, "0");
    assert_eq!(eff.as_object().map(|o| o.len()), Some(TOKEN_KEYS.len()));
    for key in TOKEN_KEYS {
        let entry = &eff[*key];
        assert!(entry.get("value").is_some() && entry.get("source").is_some() && entry.get("explicit").is_some());
        assert_eq!(entry["source"], json!("master"));
        assert_eq!(entry["explicit"], json!(false));
    }
    assert_eq!(eff, effective_style(&state, "0"));
}

#[test]
fn master_token_change_on_40_slide_deck_touches_only_inheriting_slides() {
    let mut state = fresh();
    add_alt_theme(&mut state, "#111111");
    for i in 0..35 {
        track(&mut state, &i.to_string(), json!({}));
    }
    for j in 35..39 {
        track(&mut state, &j.to_string(), json!({"overrides": {"color.accent1": "#eeeeee"}}));
    }
    track(&mut state, "39", json!({"themeId": "theme_alt"}));
    assert_eq!(state["slides"].as_object().map(|s| s.len()), Some(40));
    let affected = set_master_token(&mut state, Some("theme_default"), "color.accent1", json!("#222222"));
    assert_eq!(affected.len(), 35);
    assert_eq!(affected.first().map(String::as_str), Some("0"));
    assert_eq!(affected.last().map(String::as_str), Some("34"));
    assert_eq!(resolve(&state, "0", "color.accent1")["value"], json!("#222222"));
    for k in 35..39 {
        assert_eq!(resolve(&state, &k.to_string(), "color.accent1")["value"], json!("#eeeeee"));
    }
    assert_eq!(resolve(&state, "39", "color.accent1")["value"], json!("#111111"));
}

#[test]
fn clone_is_detached_and_tr_substitutes_both_parameter_forms() {
    let state = fresh();
    let mut copy = state.clone();
    copy["layouts"][0]["name"] = json!("changed");
    assert_ne!(state["layouts"][0]["name"], json!("changed"));
    assert_eq!(tr("A {n} B { $n }", &json!({"n": 7})), "A 7 B 7");
}

#[test]
fn diff_apply_is_pure_and_restricts_preview_to_selected_slides() {
    let mut state = fresh();
    add_alt_theme(&mut state, "#111111");
    track(&mut state, "0", json!({}));
    track(&mut state, "1", json!({}));
    track(&mut state, "2", json!({"overrides": {"color.accent1": "#eeeeee"}}));
    let snap = state.clone();
    let keys = vec!["1".to_string()];
    let rows = diff_apply(&state, strings(Some(keys.as_slice())).as_deref(), Some("theme_alt"), None);
    assert_eq!(state, snap, "diffApply mutated inspected state");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["slideKey"], json!("1"));
    assert!(has_change(&rows, "color.accent1"));
    let keys2 = vec!["2".to_string()];
    assert!(diff_apply(&state, strings(Some(keys2.as_slice())).as_deref(), Some("theme_alt"), None).is_empty());
}

#[test]
fn apply_theme_on_selection_preserves_overrides() {
    let mut state = fresh();
    add_alt_theme(&mut state, "#111111");
    track(&mut state, "0", json!({}));
    track(&mut state, "1", json!({"overrides": {"color.accent1": "#eeeeee"}}));
    let keys = vec!["0".to_string()];
    let rows = apply_theme(&mut state, Some(keys.as_slice()), "theme_alt");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["slideKey"], json!("0"));
    assert_eq!(state["slides"]["0"]["themeId"], json!("theme_alt"));
    assert_eq!(state["slides"]["1"]["themeId"], Value::Null);
    assert_eq!(resolve(&state, "0", "color.accent1")["value"], json!("#111111"));
    assert_eq!(resolve(&state, "1", "color.accent1")["value"], json!("#eeeeee"));
}

#[test]
fn uat_apply_theme_on_all_slides_preserves_every_override() {
    let mut state = fresh();
    add_alt_theme(&mut state, "#111111");
    for i in 0..6 {
        let opts = if i % 2 == 1 { json!({"overrides": {"color.accent1": "#eeeeee"}}) } else { json!({}) };
        track(&mut state, &i.to_string(), opts);
    }
    apply_theme(&mut state, None, "theme_alt");
    for j in 0..6 {
        let key = j.to_string();
        assert_eq!(state["slides"][key.as_str()]["themeId"], json!("theme_alt"));
        let expected = if j % 2 == 1 { "#eeeeee" } else { "#111111" };
        assert_eq!(resolve(&state, &key, "color.accent1")["value"], json!(expected));
    }
}

#[test]
fn apply_layout_previews_and_applies_without_dropping_overrides() {
    let mut state = fresh();
    set_layout_field(&mut state, "layout_title", "themeOverrides", json!({"color.accent4": "#222222"}));
    track(&mut state, "0", json!({}));
    track(&mut state, "1", json!({"overrides": {"color.accent4": "#333333"}}));
    let keys = vec!["0".to_string(), "1".to_string()];
    let rows = diff_apply(&state, Some(keys.as_slice()), None, Some("layout_title"));
    assert_eq!(rows.len(), 2);
    assert!(has_change(&rows, "layout") && has_change(&rows, "color.accent4"));
    let keys_one = vec!["0".to_string()];
    apply_layout(&mut state, Some(keys_one.as_slice()), "layout_title");
    assert_eq!(state["slides"]["0"]["layoutId"], json!("layout_title"));
    assert_eq!(state["slides"]["1"]["layoutId"], Value::Null);
    assert_eq!(resolve(&state, "1", "color.accent4")["value"], json!("#333333"));
    assert_eq!(resolve(&state, "0", "color.accent4")["value"], json!("#222222"));
}

#[test]
fn font_and_colour_checks_are_case_insensitive_and_allow_empty() {
    let state = fresh();
    let brand = &state["brand"];
    assert!(font_allowed(brand, "") && color_allowed(brand, ""));
    let font_upper = brand["fonts"][0].as_str().unwrap_or_default().to_uppercase();
    let color_upper = brand["palette"][0].as_str().unwrap_or_default().to_uppercase();
    assert!(font_allowed(brand, &font_upper));
    assert!(color_allowed(brand, &color_upper));
    assert!(!font_allowed(brand, "__offbrand__"));
    assert!(!color_allowed(brand, "#010203"));
}

#[test]
fn check_insert_honours_warn_and_block_modes_and_reports_reasons() {
    let mut state = fresh();
    let unlocked = check_insert(&state, "__offbrand__", "#010203");
    assert_eq!(unlocked["allowed"], json!(true));
    assert_eq!(unlocked["mode"], json!("none"));
    assert_eq!(unlocked["reasons"].as_array().map(|r| r.len()), Some(0));
    state["brand"]["locked"] = json!(true);
    state["brand"]["mode"] = json!("warn");
    let warn = check_insert(&state, "__offbrand__", "#010203");
    assert_eq!(warn["allowed"], json!(true));
    assert_eq!(warn["mode"], json!("warn"));
    assert_eq!(warn["reasons"].as_array().map(|r| r.len()), Some(2));
    state["brand"]["mode"] = json!("block");
    let block = check_insert(&state, "__offbrand__", "#010203");
    assert_eq!(block["allowed"], json!(false));
    assert_eq!(block["mode"], json!("block"));
    assert_eq!(block["reasons"][0]["kind"], json!("font"));
    assert_eq!(block["reasons"][1]["kind"], json!("color"));
    let brand_font = state["brand"]["fonts"][0].as_str().unwrap_or_default().to_string();
    let brand_color = state["brand"]["palette"][0].as_str().unwrap_or_default().to_string();
    assert_eq!(check_insert(&state, &brand_font, &brand_color)["allowed"], json!(true));
}
