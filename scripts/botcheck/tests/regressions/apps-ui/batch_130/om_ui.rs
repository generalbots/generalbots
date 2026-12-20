//! Rust port of `botui/ui/suite/tests/webtest-slides-om/11_om_ui.js`.
//! Media/model assertions run against Rust mirrors; DOM canvas/dialog runtime
//! assertions are pinned through the same static source checks and reported as
//! a VM/DOM execution gap.

use super::om_model::{bounds, move_objects};
use super::om_state::Om;
use super::support::{count_matches, forbid_match, forbid_text, require_all, require_match, require_text, suite};
use serde_json::{json, Value};

fn shape(id: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    let mut base = json!({
        "id": id, "type": "shape", "x": x, "y": y, "w": w, "h": h, "z": 1,
        "groupId": null, "locked": false, "hidden": false
    });
    if let Some(map) = extra.as_object() {
        for (name, value) in map {
            base[name.as_str()] = value.clone();
        }
    }
    base
}

fn seed(om: &mut Om, objects: Vec<Value>, groups: Vec<Value>, guides: Vec<Value>) {
    let s = om.slide_mut(Some(0));
    s["size"] = json!({"id": "16:9", "w": 960, "h": 540});
    s["objects"] = json!(objects);
    s["groups"] = json!(groups);
    s["guides"] = json!(guides);
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

#[test]
fn runtime_smart_guides_snap_and_honour_threshold() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("fixed", 100.0, 100.0, 100.0, 100.0, json!({})),
        shape("moving", 201.0, 190.0, 60.0, 60.0, json!({})),
    ], vec![], vec![]);
    let ids = strings(&["moving"]);
    let snapped = om.smart_guides(&ids, -3.0, 12.0, Some(6.0));
    assert_eq!(snapped["dx"], json!(-1.0));
    assert_eq!(snapped["dy"], json!(10.0));
    let guides = snapped["guides"].as_array().cloned().unwrap_or_default();
    assert!(guides.len() == 2 && guides[0]["at"] == json!(200.0) && guides[1]["at"] == json!(200.0));
    let loose = om.smart_guides(&ids, -3.0, 12.0, Some(1.0));
    assert_eq!(loose["dx"], json!(-3.0));
    assert_eq!(loose["guides"].as_array().map(|g| g.len()), Some(0));
    om.setting("smartGuides", json!(false));
    let off = om.smart_guides(&ids, -3.0, 12.0, Some(6.0));
    assert!(off["dx"] == json!(-3.0) && off["dy"] == json!(12.0) && off["guides"].as_array().map(|g| g.len()) == Some(0));
}

#[test]
fn runtime_connectors_follow_anchors_when_endpoint_moves() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 0.0, 0.0, 100.0, 50.0, json!({})),
        shape("b", 200.0, 0.0, 100.0, 50.0, json!({})),
    ], vec![], vec![]);
    let id = om.add_connector("a", "b", "right", "left", Some(&json!({"stroke": "<ink>"}))).unwrap_or_default();
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let con = &s["objects"][2];
    assert_eq!(con["id"], json!(id));
    assert!(con["from"]["anchor"] == json!("right") && con["to"]["anchor"] == json!("left"));
    assert!(con["x"] == json!(100.0) && con["y"] == json!(25.0) && con["w"] == json!(100.0) && con["h"] == json!(0.0));
    assert_eq!(con["stroke"], json!("<ink>"));
    let mut s = om.slide(Some(0)).unwrap_or(Value::Null);
    move_objects(&mut s, &strings(&["a"]), 10.0, 0.0);
    assert_eq!(s["objects"][2]["x"], json!(110.0));
    assert_eq!(s["objects"][2]["w"], json!(90.0));
}

#[test]
fn runtime_add_freeform_bounds_points_and_clones_array() {
    let mut om = Om::new();
    let mut points = vec![
        json!({"x": 50, "y": 60}),
        json!({"x": 150, "y": 120}),
        json!({"x": 100, "y": 30}),
    ];
    let id = om.add_freeform(&points, Some(&json!({"stroke": "<line>"}))).unwrap_or_default();
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let node = &s["objects"][0];
    assert!(node["type"] == json!("freeform") && node["id"] == json!(id));
    assert!(node["x"] == json!(50.0) && node["y"] == json!(30.0) && node["w"] == json!(100.0) && node["h"] == json!(90.0));
    points[0]["x"] = json!(999);
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(s["objects"][0]["points"][0]["x"], json!(50));
    assert_eq!(s["objects"][0]["stroke"], json!("<line>"));
    assert!(om.add_freeform(&[json!({"x": 0, "y": 0})], None).is_none());
}

#[test]
fn runtime_crop_mask_replace_reset_round_trip() {
    let mut om = Om::new();
    seed(&mut om, vec![shape("img", 10.0, 20.0, 100.0, 80.0, json!({"type": "image", "src": "<src>"}))], vec![], vec![]);
    assert!(om.crop("img", &json!({"w": 0.5, "h": 0.25, "shape": "circle"})));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let crop = &s["objects"][0]["crop"];
    assert!(crop["x"] == json!(0) && crop["y"] == json!(0) && crop["w"] == json!(0.5) && crop["h"] == json!(0.25));
    assert_eq!(crop["original"], json!({"x": 10.0, "y": 20.0, "w": 100.0, "h": 80.0, "src": "<src>"}));
    assert!(om.mask("img", "rounded"));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][0]["crop"]["shape"].clone()), Some(json!("rounded")));
    assert!(om.replace_image("img", "<next>"));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(s["objects"][0]["src"], json!("<next>"));
    assert_eq!(s["objects"][0]["crop"]["original"]["src"], json!("<next>"));
    assert!(om.reset_crop("img"));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["objects"][0]["crop"].is_null());
    assert!(s["objects"][0]["w"] == json!(100.0) && s["objects"][0]["src"] == json!("<next>"));
    assert!(!om.crop("missing", &json!({"w": 1})) && !om.reset_crop("img"));
}

#[test]
fn runtime_image_crop_patch_clamped_to_unit_interval() {
    let mut om = Om::new();
    seed(&mut om, vec![shape("img", 0.0, 0.0, 100.0, 80.0, json!({"type": "image"}))], vec![], vec![]);
    assert!(om.crop("img", &json!({"x": -2, "w": 5, "y": 0.25, "h": 0.5})));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let crop = &s["objects"][0]["crop"];
    assert_eq!(crop["x"], json!(0.0));
    assert_eq!(crop["w"], json!(1.0));
    assert_eq!(crop["y"], json!(0.25));
    assert_eq!(crop["h"], json!(0.5));
}

#[test]
fn runtime_hyperlink_alt_and_line_style_single_mutations() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 0.0, 0.0, 100.0, 50.0, json!({})),
        shape("b", 200.0, 0.0, 100.0, 50.0, json!({})),
    ], vec![], vec![]);
    assert!(om.hyperlink("a", "url", "<target>") && om.alt("a", "<desc>", true));
    assert!(om.set_line_style(&json!({"lineStyle": "dashed", "arrowEnd": true}), Some(&strings(&["a", "b"]))));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let a = &s["objects"][0];
    assert!(a["hyperlink"]["kind"] == json!("url") && a["hyperlink"]["target"] == json!("<target>"));
    assert!(a["alt"] == json!("<desc>") && a["decorative"] == json!(true));
    assert!(a["lineStyle"] == json!("dashed") && a["arrowEnd"] == json!(true) && s["objects"][1]["lineStyle"] == json!("dashed"));
    assert_eq!(om.undo_stack.len(), 3);
}

#[test]
fn runtime_set_slide_size_rescales_geometry_and_rejects_invalid() {
    let mut om = Om::new();
    seed(&mut om, vec![shape("a", 100.0, 50.0, 200.0, 100.0, json!({}))], vec![], vec![json!({"axis": "x", "at": 480})]);
    let result = om.set_slide_size(&json!("4:3"), Some(0)).unwrap_or(Value::Null);
    assert_eq!(result["scale"]["sx"], json!(0.75));
    assert_eq!(result["scale"]["sy"], json!(1.0));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["objects"][0]["x"] == json!(75.0) && s["objects"][0]["w"] == json!(150.0));
    assert_eq!(s["guides"][0]["at"], json!(360.0));
    assert!(om.set_slide_size(&json!({"w": "<bad>", "h": 1}), Some(0)).is_none());
    let custom = om.set_slide_size(&json!({"id": "custom", "w": 800, "h": 600}), Some(0)).unwrap_or(Value::Null);
    assert_eq!(custom["to"]["w"], json!(800));
}

#[test]
fn runtime_set_slide_size_keeps_normalized_crop_rectangles_intact() {
    let mut om = Om::new();
    seed(&mut om, vec![shape("img", 0.0, 0.0, 100.0, 80.0, json!({"type": "image", "src": "<src>"}))], vec![], vec![]);
    assert!(om.crop("img", &json!({"w": 1, "h": 1})));
    assert!(om.set_slide_size(&json!("4:3"), Some(0)).is_some());
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let crop = &s["objects"][0]["crop"];
    assert_eq!(crop["w"], json!(1.0));
    assert_eq!(crop["h"], json!(1.0));
    assert_eq!(crop["original"]["w"], json!(75.0));
}

#[test]
fn runtime_canvas_render_local_layers_selection_connectors_guides_source() {
    let src = suite("slides/modules/48_om_canvas.js");
    require_all(&src, &[
        "layer.setAttribute(\"role\", \"group\");",
        "layer.setAttribute(\"aria-label\", OM.t(\"slides-om-layer-aria\", \"Object layer (local only)\"));",
        "layer.classList.toggle(\"show-grid\", !!settings.grid);",
        "layer.classList.toggle(\"show-rulers\", !!settings.rulers);",
        "layer.classList.toggle(\"snap-grid\", !!settings.snap);",
        "box.classList.add(\"is-selected\");",
        "line.setAttribute(\"x1\", String(o._a.x));",
        "line.setAttribute(\"x2\", String(o._b.x));",
        "marker.setAttribute(\"id\", \"sl-om-arrow\");",
        "layer.appendChild(el(\"div\", \"sl-om-guides\"));",
        "layer.appendChild(el(\"div\", \"sl-om-objects\"));",
        "layer.appendChild(el(\"div\", \"sl-om-rubber\"));",
        "if (node.decorative) box.setAttribute(\"aria-hidden\", \"true\");",
    ], "canvas render markers");
    let mut om = Om::new();
    seed(&mut om, vec![shape("a", 10.0, 20.0, 100.0, 50.0, json!({"z": 2}))], vec![], vec![json!({"axis": "x", "at": 120})]);
    let before = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(bounds(&before, &strings(&["a"])).is_some());
    assert_eq!(om.slide(Some(0)).map(|s| s["guides"].as_array().map(|g| g.len())), Some(Some(1)));
}

#[test]
fn runtime_grid_setting_toggles_local_layer_classes_only() {
    let src = suite("slides/modules/48_om_canvas.js");
    require_all(&src, &[
        "layer.classList.toggle(\"show-grid\", !!settings.grid);",
        "layer.classList.toggle(\"show-rulers\", !!settings.rulers);",
        "layer.classList.toggle(\"snap-grid\", !!settings.snap);",
        "clearSmartGuides: function () { smart = []; }",
    ], "grid class toggles");
    let mut om = Om::new();
    seed(&mut om, vec![], vec![], vec![]);
    om.setting("grid", json!(true));
    assert_eq!(om.state["settings"]["grid"], json!(true));
    om.setting("grid", json!(false));
    assert_eq!(om.state["settings"]["grid"], json!(false));
    require_match(&src, "function render\\(\\)", "clearSmartGuides keeps rendering");
}

#[test]
fn runtime_canvas_keyboard_nudges_and_deletes_selection_source() {
    let src = suite("slides/modules/48_om_canvas.js");
    require_all(&src, &[
        "var step = event.shiftKey ? 1 : 10;",
        "if (key === \"ArrowLeft\") Ops.nudge(-step, 0);",
        "else if (key === \"ArrowRight\") Ops.nudge(step, 0);",
        "else if (key === \"ArrowUp\") Ops.nudge(0, -step);",
        "else if (key === \"ArrowDown\") Ops.nudge(0, step);",
        "else if (key === \"Delete\" || key === \"Backspace\") Ops.deleteSelected();",
        "if (!OM.selection.length) return;",
    ], "canvas keyboard contract");
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 100.0, 100.0, 100.0, 50.0, json!({})),
        shape("b", 500.0, 100.0, 100.0, 50.0, json!({})),
    ], vec![], vec![]);
    om.set_selection(&strings(&["a"]));
    assert!(om.nudge(10.0, 0.0));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][0]["x"].clone()), Some(json!(110.0)));
    assert!(om.nudge(0.0, 1.0));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][0]["y"].clone()), Some(json!(101.0)));
    assert_eq!(om.delete_selected(), 1);
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["objects"].as_array().map(|a| a.len()) == Some(1) && s["objects"][0]["id"] == json!("b"));
}

#[test]
fn runtime_rubber_band_selection_overlap_source_contract() {
    let src = suite("slides/modules/48_om_canvas.js");
    require_all(&src, &[
        "function beginRubber(event) {",
        "var box = { x: Math.min(start.x, end.x), y: Math.min(start.y, end.y),",
        "w: Math.abs(end.x - start.x), h: Math.abs(end.y - start.y) };",
        "if (box.w < 3 || box.h < 3) return;",
        "if (r.x < box.x + box.w && r.x + r.w > box.x && r.y < box.y + box.h && r.y + r.h > box.y) {",
        "OM.add(node.id);",
        "if (event.target && event.target.closest && event.target.closest(\".sl-om-layer\")) beginRubber(event);",
    ], "rubber band contract");
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 10.0, 10.0, 50.0, 50.0, json!({})),
        shape("b", 100.0, 100.0, 50.0, 50.0, json!({})),
        shape("c", 300.0, 300.0, 50.0, 50.0, json!({})),
    ], vec![], vec![]);
    om.set_selection(&strings(&[]));
    for id in ["a", "b"] {
        om.add_selected(id);
    }
    assert_eq!(om.selection.join(","), "a,b");
}

#[test]
fn runtime_dialog_opens_with_a11y_roles_polite_status_no_prompts() {
    let src = suite("slides/modules/49_om_dialog.js");
    require_all(&src, &[
        "box.setAttribute(\"role\", \"dialog\");",
        "box.setAttribute(\"aria-modal\", \"true\");",
        "badge.setAttribute(\"role\", \"status\");",
        "badge.setAttribute(\"aria-live\", \"polite\");",
        "live.setAttribute(\"role\", \"status\");",
        "live.setAttribute(\"aria-live\", \"polite\");",
        "focusTrap: !!panel.overlay,",
        "restoresFocus: !!lastFocus,",
        "localBadge: !!panel.box.querySelector(\".sl-om-local-badge\")",
        "label(titleKey, titleFallback)",
        "\"slides-om-title\"",
        "isOpen: function () { return !!panel; },",
    ], "dialog a11y contract");
    forbid_match(&src, "\\b(alert|confirm|prompt)\\s*\\(", "dialog uses a native prompt");
}

#[test]
fn runtime_media_buttons_call_shipped_ops_and_clamp_crop() {
    let shell = suite("slides/modules/49_om_dialog.js");
    require_all(&shell, &[
        "controls.group = button(\"slides-om-group\", \"Group\", function () {",
        "var count = Ops.group(OM.selection.slice());",
        "var live = el(\"div\", \"sl-om-status\");",
        "live.setAttribute(\"aria-live\", \"polite\");",
    ], "dialog group control and status");
    let media = suite("slides/modules/49_om_dialog_media.js");
    require_all(&media, &[
        "var width = numberInput(\"slides-om-crop-width\", \"Crop width\");",
        "Ops.crop(OM.selection[0], { w: Math.min(1, OM.num(width.value, 1)), h: Math.min(1, OM.num(height.value, 1)) });",
        "UI.sections.objects = objectsSection;",
        "UI.sections.size = sizeSection;",
    ], "media dialog controls");
    let mut om = Om::new();
    seed(&mut om, vec![shape("img", 0.0, 0.0, 100.0, 80.0, json!({"type": "image"}))], vec![], vec![]);
    om.set_selection(&strings(&["img"]));
    assert!(om.crop("img", &json!({"w": 1.0})));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][0]["crop"]["w"].clone()), Some(json!(1.0)));
}

#[test]
fn runtime_toolbar_and_dialog_scoped_shortcuts_source_contract() {
    let init = suite("slides/modules/50_om_init.js");
    require_all(&init, &[
        "var button = document.getElementById(\"slObjectModelBtn\");",
        "if (!Dialog.isOpen()) return;",
        "if ((event.ctrlKey || event.metaKey) && !event.altKey && key === \"z\") {",
        "event.stopImmediatePropagation();",
        "if (event.shiftKey) OM.redo(); else OM.undo();",
        "if ((event.ctrlKey || event.metaKey) && !event.altKey && key === \"y\") {",
        "OM.redo();",
        "if ((event.ctrlKey || event.metaKey) && key === \"a\") {",
        "OM.selectAll();",
        "if (!window.__omInitKeyBound) {",
        "OM.init();",
    ], "init shortcut contract");
    let dialog = suite("slides/modules/49_om_dialog.js");
    require_all(&dialog, &[
        "isOpen: function () { return !!panel; },",
        "close: function () { if (panel) panel.dismiss(false); },",
    ], "dialog open/close contract");
    let mut om = Om::new();
    om.add_shape("shape", Some(10.0), Some(10.0));
    assert!(om.undo());
    assert_eq!(om.slide(Some(0)).and_then(|s| s["objects"].as_array().map(|a| a.len())), Some(0));
    assert!(om.redo());
    assert_eq!(om.slide(Some(0)).and_then(|s| s["objects"].as_array().map(|a| a.len())), Some(1));
    om.select_all(0);
    assert_eq!(om.selection.len(), 1);
}

#[test]
fn static_pure_om_modules_dom_free_and_checkpointed() {
    for rel in ["slides/modules/46_om_state.js", "slides/modules/47_om_ops.js", "slides/modules/47_om_ops_media.js"] {
        let src = suite(rel);
        assert!(!src.contains("fetch(") && !src.contains("XMLHttpRequest"), "{rel} network I/O");
        assert!(!src.contains("innerHTML") && !src.contains("eval("), "{rel} markup/eval");
        assert!(!src.contains("window.alert"), "{rel} native prompt");
        if rel.contains("46_") {
            continue;
        }
        assert!(!src.contains("document") && !src.contains("localStorage"), "{rel} DOM-free");
        let mutations = count_matches(&src, "OM.mutate(");
        assert!(mutations >= 8, "{rel} has only {mutations} checkpoint mutations");
    }
    require_text(&suite("slides/modules/46_om_state.js"), "\"slides:object-model:v1:\"", "deck-local store prefix");
}

#[test]
fn static_canvas_keeps_local_only_sl_om_classes() {
    let src = suite("slides/modules/48_om_canvas.js");
    for needle in ["sl-om-layer", "sl-om-node", "sl-om-connectors", "sl-om-guides", "sl-om-rubber", "data-om-id", "aria-hidden"] {
        assert!(src.contains(&format!("\"{needle}")) || src.contains(&format!("\"{needle}\"")), "canvas marker missing: {needle}");
    }
    forbid_text(&src, "\"sl-element\"", "canvas server element class");
    assert!(!src.contains("fetch(") && !src.contains("persistElement"), "canvas writes server");
    require_text(&src, "\"slides-om-local-only\"", "local-only badge key");
}

#[test]
fn static_dialog_shell_a11y_data_i18n_no_prompts() {
    let shell = suite("slides/modules/49_om_dialog.js");
    for needle in [
        "\"role\", \"dialog\"", "\"aria-modal\"", "\"role\", \"status\"", "\"aria-live\", \"polite\"",
        "\"Escape\"", "\"Tab\"", "previous.focus", "\"data-i18n\"",
    ] {
        require_text(&shell, needle, "dialog a11y marker");
    }
    forbid_match(&shell, "\\b(alert|confirm|prompt)\\s*\\(", "dialog native prompt");
    let media = suite("slides/modules/49_om_dialog_media.js");
    assert!(media.contains("\"data-i18n-aria-label\"") && media.contains("\"data-i18n-placeholder\""), "media i18n slots");
    assert!(media.contains("UI.sections.objects") && media.contains("UI.sections.size"), "media sections registered");
}

#[test]
fn static_init_shortcuts_scoped_to_open_dialog() {
    let src = suite("slides/modules/50_om_init.js");
    require_text(&src, "Dialog.isOpen()", "shortcut guard");
    assert!(src.contains("stopImmediatePropagation") && src.contains("__omInitKeyBound"), "shortcut capture/one-time binding");
    require_text(&src, "\"slObjectModelBtn\"", "toolbar binding");
    require_text(&src, "OM.init()", "boot init");
}
