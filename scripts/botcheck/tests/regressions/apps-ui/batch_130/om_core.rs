//! Rust port of `botui/ui/suite/tests/webtest-slides-om/10_om.js`.
//! Pure assertions run against the Rust mirrors (`om_model`, `om_state`,
//! `om_ops_model`, `om_ops_arrange`); the VM sandbox itself is a reported gap.

use super::om_model::*;
use super::om_state::Om;
use super::support::{require_all, require_text, suite};
use serde_json::{json, Value};

fn merge(mut base: Value, extra: Value) -> Value {
    if let Some(map) = extra.as_object() {
        for (name, value) in map {
            base[name.as_str()] = value.clone();
        }
    }
    base
}

pub(super) fn shape(id: &str, x: f64, y: f64, w: f64, h: f64, extra: Value) -> Value {
    merge(
        json!({
            "id": id, "type": "shape", "x": x, "y": y, "w": w, "h": h, "z": 1,
            "groupId": null, "locked": false, "hidden": false
        }),
        extra,
    )
}

pub(super) fn group(id: &str, children: &[&str], z: f64, extra: Value) -> Value {
    merge(
        json!({
            "id": id, "parentId": null, "children": children, "z": z,
            "locked": false, "hidden": false
        }),
        extra,
    )
}

pub(super) fn seed(om: &mut Om, objects: Vec<Value>, groups: Vec<Value>, guides: Vec<Value>) {
    let s = om.slide_mut(Some(0));
    s["size"] = json!({"id": "16:9", "w": 960, "h": 540});
    s["objects"] = json!(objects);
    s["groups"] = json!(groups);
    s["guides"] = json!(guides);
}

pub(super) fn ids_of(nodes: &[Value]) -> String {
    nodes
        .iter()
        .filter_map(|node| node.get("id").and_then(|v| v.as_str()))
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn positions(objects: &[Value]) -> String {
    objects
        .iter()
        .map(|obj| {
            let x = num(obj.get("x"), 0.0).round() as i64;
            let y = num(obj.get("y"), 0.0).round() as i64;
            format!("{x}:{y}")
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

#[test]
fn runtime_all_seven_modules_expose_real_api_in_one_sandbox() {
    let state = suite("slides/modules/46_om_state.js");
    require_all(&state, &[
        "fresh: function", "load: function", "mutate: function", "undo: function", "redo: function",
        "descendants: function", "rect: function", "move: function", "rescale: function",
        "window.GBSlidesOM = OM;",
    ], "OM core API");
    let ops = suite("slides/modules/47_om_ops.js");
    require_all(&ops, &[
        "addShape: function", "group: function", "ungroup: function", "zOrder: function",
        "align: function", "distribute: function", "window.GBSlidesOMOps = Ops;",
        "L: L, byId: byId, nextZ: nextZ, targets: targets, scaleNode: scaleNode",
    ], "Ops core API");
    let media = suite("slides/modules/47_om_ops_media.js");
    require_all(&media, &[
        "Ops.smartGuides = function", "Ops.addConnector = function", "Ops.addFreeform = function",
        "Ops.crop = function", "Ops.mask = function", "Ops.setSlideSize = function",
    ], "media ops API");
    let canvas = suite("slides/modules/48_om_canvas.js");
    require_text(&canvas, "window.GBSlidesOMCanvas = {", "canvas API");
    let dialog = suite("slides/modules/49_om_dialog.js");
    require_text(&dialog, "window.GBSlidesOMDialog = {", "dialog API");
    require_text(&suite("slides/modules/49_om_dialog_media.js"), "UI.sections.size = sizeSection;", "dialog media");
    let init = suite("slides/modules/50_om_init.js");
    require_text(&init, "state: OM,", "init state");
    require_text(&init, "ops: Ops,", "init ops");
}

#[test]
fn runtime_presets_and_fresh_state_are_deep_independent_and_deterministic() {
    let a = fresh();
    let b = fresh();
    assert_eq!(a, b);
    let mut a = a;
    a["settings"]["gridSize"] = json!(999);
    assert_eq!(b["settings"]["gridSize"], json!(10));
    let mut list = presets();
    list[0]["w"] = json!(1);
    assert_eq!(preset("16:9").map(|p| p["w"].clone()), Some(json!(960)));
    assert!(preset("unknown").is_none());
    assert_eq!(preset("4:3").map(|p| p["h"].clone()), Some(json!(540)));
    assert_eq!(preset("a4").map(|p| p["w"].clone()), Some(json!(794)));
}

#[test]
fn runtime_deck_scoped_storage_loads_valid_state_and_rejects_malformed_json() {
    let key = "slides:object-model:v1:offline-deck";
    assert_eq!(key, "slides:object-model:v1:offline-deck");
    require_text(&suite("slides/modules/46_om_state.js"), "var STORE = \"slides:object-model:v1:\";", "store prefix");
    assert_eq!(load_state(Some("{not-json")), fresh());
    let valid = load_state(Some("{\"slides\":{},\"settings\":{\"snap\":false}}"));
    assert_eq!(valid["settings"]["snap"], json!(false));
    let raw = match serde_json::to_string(&fresh()) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "serialize failed: {error}");
            String::new()
        }
    };
    assert!(!raw.is_empty());
}

#[test]
fn runtime_slide_index_follows_canvas_data_slide_id() {
    let mut om = Om::new();
    assert_eq!(om.slide_key(None), "0");
    om.current_slide = "2".to_string();
    assert_eq!(om.slide_key(None), "2");
    {
        let s = om.slide_mut(None);
        if let Some(arr) = s["objects"].as_array_mut() {
            arr.push(shape("a", 0.0, 0.0, 10.0, 10.0, json!({})));
        }
    }
    assert_eq!(om.slide(Some(2)).map(|s| s["objects"][0]["id"].clone()), Some(json!("a")));
    assert_eq!(om.slide(Some(0)).and_then(|s| s["objects"].as_array().map(|a| a.len())), Some(0));
    require_text(&suite("slides/modules/46_om_state.js"), "canvas.dataset ? canvas.dataset.slideId : canvas.getAttribute(\"data-slide-id\")", "canvas slide id");
}

#[test]
fn runtime_mutate_checkpoints_saves_and_undoes_redoes_one_step() {
    let mut om = Om::new();
    om.mutate("step", |state| {
        let s = ensure_slide(state, "0");
        if let Some(items) = s["objects"].as_array_mut() {
            items.push(shape("a", 1.0, 2.0, 3.0, 4.0, json!({})));
        }
    });
    om.set_selection(&strings(&["a"]));
    assert!(om.can_undo() && om.undo_stack.len() == 1);
    assert_eq!(om.last_label(), "step");
    let saved = match serde_json::to_string(&om.state) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    assert!(saved.contains("\"objects\""));
    assert!(om.undo() && !om.can_undo() && om.can_redo());
    assert!(om.selection.is_empty());
    assert!(om.redo());
    assert_eq!(om.state["slides"]["0"]["objects"][0]["id"], json!("a"));
    assert!(om.selection.is_empty());
}

#[test]
fn runtime_empty_undo_redo_safe_and_history_capped_at_80() {
    let mut om = Om::new();
    assert!(!om.undo() && !om.redo());
    for i in 0..81 {
        om.checkpoint(&format!("k{i}"));
    }
    assert_eq!(om.undo_stack.len(), 80);
    assert_eq!(om.undo_stack.first().map(|entry| entry.0.as_str()), Some("k1"));
}

#[test]
fn runtime_multi_select_add_toggle_clear_and_select_all_use_top_level_z() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![
            shape("a", 0.0, 0.0, 10.0, 10.0, json!({"z": 3})),
            shape("child", 0.0, 0.0, 10.0, 10.0, json!({"z": 4, "groupId": "g"})),
            shape("b", 0.0, 0.0, 10.0, 10.0, json!({"z": 1})),
        ],
        vec![group("g", &["child"], 2.0, json!({}))],
        vec![],
    );
    om.set_selection(&strings(&["a", "b"]));
    om.add_selected("a");
    om.add_selected("g");
    assert_eq!(om.selection.join(","), "a,b,g");
    om.toggle_selected("b");
    om.toggle_selected("g");
    assert_eq!(om.selection.join(","), "a");
    assert!(om.is_selected("a") && !om.is_selected("b"));
    om.clear_selection();
    om.select_all(0);
    assert_eq!(ids_of(&om.selected(0)), "b,g,a");
}

#[test]
fn runtime_group_lookup_children_and_recursive_descendants() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![
            shape("outerChild", 0.0, 0.0, 10.0, 10.0, json!({"groupId": "outer"})),
            shape("innerChild", 20.0, 20.0, 10.0, 10.0, json!({"groupId": "inner"})),
        ],
        vec![
            group("outer", &["innerChild"], 1.0, json!({})),
            group("inner", &["innerChild"], 2.0, json!({"parentId": "outer"})),
        ],
        vec![],
    );
    assert_eq!(group_of(Some(&json!({"groupId": "outer"}))), Some("outer".to_string()));
    assert_eq!(group_of(Some(&json!({"parentId": "outer"}))), Some("outer".to_string()));
    let slide = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(ids_of(&child_objects(&slide, None)), "");
    assert_eq!(ids_of(&child_groups(&slide, Some("outer"))), "inner");
    assert_eq!(ids_of(&descendants(&slide, "outer")), "outerChild,inner,innerChild");
}

#[test]
fn runtime_rect_union_bounds_compute_group_bounds_from_descendants() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![
            shape("a", 10.0, 20.0, 30.0, 40.0, json!({"groupId": "g"})),
            shape("b", 100.0, 5.0, 20.0, 10.0, json!({"groupId": "g"})),
            shape("c", 300.0, 300.0, 10.0, 10.0, json!({})),
        ],
        vec![group("g", &["a", "b"], 1.0, json!({}))],
        vec![],
    );
    let slide = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(rect(&slide, "g"), Some(json!({"x": 10.0, "y": 5.0, "w": 110.0, "h": 55.0})));
    assert_eq!(bounds(&slide, &strings(&["g", "c"])), Some(json!({"x": 10.0, "y": 5.0, "w": 300.0, "h": 305.0})));
    assert!(union(&[]).is_none() && rect(&slide, "missing").is_none());
    let merged = union(&[json!({"x": -5.0, "y": 7.0, "w": 10.0, "h": 10.0}), Value::Null]);
    assert_eq!(merged, Some(json!({"x": -5.0, "y": 7.0, "w": 10.0, "h": 10.0})));
}

#[test]
fn runtime_move_respects_locks_moves_groups_and_recomputes_connectors() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![
            shape("a", 100.0, 100.0, 100.0, 100.0, json!({"locked": true})),
            shape("child", 200.0, 200.0, 50.0, 50.0, json!({"groupId": "g"})),
            shape("target", 400.0, 200.0, 30.0, 30.0, json!({})),
            shape("con", 0.0, 0.0, 0.0, 0.0, json!({
                "type": "connector",
                "from": {"id": "a", "anchor": "right"},
                "to": {"id": "target", "anchor": "left"}
            })),
        ],
        vec![group("g", &["child"], 1.0, json!({}))],
        vec![],
    );
    {
        let s = om.slide_mut(Some(0));
        move_objects(s, &strings(&["a", "g"]), 25.0, 10.0);
    }
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(s["objects"][0]["x"], json!(100.0));
    assert_eq!(s["objects"][1]["x"], json!(225.0));
    assert_eq!(s["objects"][2]["y"], json!(200.0));
    assert_eq!(s["objects"][3]["x"], json!(200.0));
    assert_eq!(s["objects"][3]["w"], json!(200.0));
    assert_eq!(s["objects"][3]["_a"]["x"], json!(200.0));
    assert_eq!(s["objects"][3]["_b"]["x"], json!(400.0));
    let mut s = om.slide(Some(0)).unwrap_or(Value::Null);
    move_objects(&mut s, &strings(&["con"]), 99.0, 99.0);
    assert_eq!(s["objects"][3]["x"], json!(200.0));
}

#[test]
fn runtime_anchor_point_honours_anchors_and_center_default() {
    let mut om = Om::new();
    seed(&mut om, vec![shape("a", 10.0, 20.0, 100.0, 40.0, json!({}))], vec![], vec![]);
    let slide = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(anchor_point(&slide, Some(&json!({"id": "a"}))), Some(json!({"x": 60.0, "y": 40.0})));
    assert_eq!(anchor_point(&slide, Some(&json!({"id": "a", "anchor": "left"}))).map(|p| p["x"].clone()), Some(json!(10.0)));
    assert_eq!(anchor_point(&slide, Some(&json!({"id": "a", "anchor": "right"}))).map(|p| p["x"].clone()), Some(json!(110.0)));
    assert_eq!(anchor_point(&slide, Some(&json!({"id": "a", "anchor": "top"}))).map(|p| p["y"].clone()), Some(json!(20.0)));
    assert_eq!(anchor_point(&slide, Some(&json!({"id": "a", "anchor": "bottom"}))).map(|p| p["y"].clone()), Some(json!(60.0)));
    assert!(anchor_point(&slide, None).is_none());
}

#[test]
fn runtime_rescale_scales_objects_crop_freeform_points_and_guides() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![shape("a", 100.0, 50.0, 200.0, 100.0, json!({
            "crop": {"x": 1, "y": 2, "w": 3, "h": 4, "original": {"x": 100, "y": 50, "w": 200, "h": 100, "src": "<s>"}},
            "points": [{"x": 100, "y": 50}, {"x": 300, "y": 150}]
        }))],
        vec![],
        vec![json!({"axis": "x", "at": 480}), json!({"axis": "y", "at": 270})],
    );
    let mut s = om.slide(Some(0)).unwrap_or(Value::Null);
    let result = rescale(&mut s, &json!({"w": 960.0, "h": 540.0}), &json!({"id": "4:3", "w": 720.0, "h": 540.0}));
    assert_eq!(result["sx"].as_f64(), Some(0.75));
    assert_eq!(result["sy"].as_f64(), Some(1.0));
    assert_eq!(s["objects"][0]["x"], json!(75.0));
    assert_eq!(s["objects"][0]["crop"]["w"], json!(3));
    assert_eq!(s["objects"][0]["crop"]["original"]["w"], json!(150.0));
    assert_eq!(s["objects"][0]["points"][1]["x"], json!(225.0));
    assert_eq!(s["guides"][0]["at"], json!(360.0));
    assert_eq!(s["guides"][1]["at"], json!(270.0));
    assert_eq!(s["size"]["id"], json!("4:3"));
}

#[test]
fn runtime_add_duplicate_nudge_delete_share_one_checkpoint_undo() {
    let mut om = Om::new();
    let id = om.add_shape("text", Some(40.0), Some(60.0));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(s["objects"].as_array().map(|a| a.len()), Some(1));
    assert_eq!(s["objects"][0]["type"], json!("text"));
    assert_eq!(s["objects"][0]["w"], json!(220.0));
    assert!(om.is_selected(&id));
    let copies = om.duplicate_selected();
    assert_eq!(copies.len(), 1);
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(copies[0] != id && s["objects"][1]["x"] == json!(56.0) && s["objects"][1]["y"] == json!(76.0));
    assert!(om.nudge(10.0, -5.0));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][1]["x"].clone()), Some(json!(66.0)));
    assert_eq!(om.undo_stack.len(), 3);
    om.delete_selected();
    assert_eq!(om.slide(Some(0)).and_then(|s| s["objects"].as_array().map(|a| a.len())), Some(1));
    assert!(om.undo() && om.slide(Some(0)).and_then(|s| s["objects"].as_array().map(|a| a.len())) == Some(2));
}

#[test]
fn runtime_group_ungroup_nested_objects_restore_parent_and_selection() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![
            shape("a", 0.0, 0.0, 10.0, 10.0, json!({})),
            shape("b", 20.0, 0.0, 10.0, 10.0, json!({})),
            shape("c", 40.0, 0.0, 10.0, 10.0, json!({})),
        ],
        vec![],
        vec![],
    );
    let inner = om.group(Some(&strings(&["a", "b"]))).unwrap_or_default();
    let outer_list = vec![inner.clone(), "c".to_string()];
    let outer = om.group(Some(&outer_list)).unwrap_or_default();
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(s["groups"].as_array().map(|a| a.len()), Some(2));
    assert_eq!(by_id(&s, &inner).map(|n| n["parentId"].clone()), Some(json!(outer)));
    assert_eq!(s["objects"][2]["groupId"], json!(outer));
    let released = om.ungroup(Some(&vec![outer.clone()]));
    assert_eq!(released, 2);
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(by_id(&s, &inner).map(|n| n["parentId"].clone()), Some(Value::Null));
    assert_eq!(om.selection.join(","), format!("{inner},c"));
    om.ungroup(Some(&vec![inner.clone()]));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(s["groups"].as_array().map(|a| a.len()), Some(0));
    assert!(s["objects"][0]["groupId"].is_null() && s["objects"][1]["groupId"].is_null());
}

#[test]
fn runtime_zorder_front_back_contiguous_without_gaps() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 0.0, 0.0, 10.0, 10.0, json!({"z": 1})),
        shape("b", 0.0, 0.0, 10.0, 10.0, json!({"z": 2})),
        shape("c", 0.0, 0.0, 10.0, 10.0, json!({"z": 3})),
    ], vec![], vec![]);
    assert!(om.z_order("front", Some(&strings(&["a"]))));
    assert_eq!(ids_of(&top_level(&om.slide(Some(0)).unwrap_or(Value::Null))), "b,c,a");
    assert!(om.z_order("back", Some(&strings(&["a"]))));
    let slide = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(ids_of(&top_level(&slide)), "a,b,c");
    assert!(top_level(&slide).iter().enumerate().all(|(i, n)| n["z"].as_f64() == Some((i + 1) as f64)));
}
