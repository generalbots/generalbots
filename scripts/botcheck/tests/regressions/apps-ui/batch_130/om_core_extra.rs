//! Alignment, distribution, sizing, lock cascade and uid tests from
//! `botui/ui/suite/tests/webtest-slides-om/10_om.js`.

use super::om_core::{group, ids_of, positions, seed, shape, strings};
use super::om_model::top_level;
use super::om_state::Om;
use serde_json::{json, Value};

#[test]
fn runtime_zorder_forward_backward_single_step() {
    fn three() -> Om {
        let mut om = Om::new();
        seed(&mut om, vec![
            shape("a", 0.0, 0.0, 10.0, 10.0, json!({"z": 1})),
            shape("b", 0.0, 0.0, 10.0, 10.0, json!({"z": 2})),
            shape("c", 0.0, 0.0, 10.0, 10.0, json!({"z": 3})),
        ], vec![], vec![]);
        om
    }
    let mut om = three();
    om.z_order("forward", Some(&strings(&["b"])));
    assert_eq!(ids_of(&top_level(&om.slide(Some(0)).unwrap_or(Value::Null))), "a,c,b");
    let mut om = three();
    om.z_order("backward", Some(&strings(&["b"])));
    let slide = om.slide(Some(0)).unwrap_or(Value::Null);
    assert_eq!(ids_of(&top_level(&slide)), "b,a,c");
    assert!(top_level(&slide).iter().enumerate().all(|(i, n)| n["z"].as_f64() == Some((i + 1) as f64)));
}

#[test]
fn runtime_align_modes_use_selection_bounds() {
    fn aligned(mode: &str) -> String {
        let mut om = Om::new();
        seed(&mut om, vec![
            shape("a", 100.0, 100.0, 100.0, 50.0, json!({})),
            shape("b", 300.0, 220.0, 60.0, 80.0, json!({})),
        ], vec![], vec![]);
        om.align(mode, Some(&strings(&["a", "b"])));
        let slide = om.slide(Some(0)).unwrap_or(Value::Null);
        positions(slide["objects"].as_array().map(Vec::as_slice).unwrap_or(&[]))
    }
    assert_eq!(aligned("left"), "100:100,100:220");
    assert_eq!(aligned("hcenter"), "180:100,200:220");
    assert_eq!(aligned("right"), "260:100,300:220");
    assert_eq!(aligned("top"), "100:100,300:100");
    assert_eq!(aligned("vcenter"), "100:175,300:160");
    assert_eq!(aligned("bottom"), "100:250,300:220");
}

#[test]
fn runtime_single_selected_object_aligns_to_slide_not_itself() {
    let mut om = Om::new();
    seed(&mut om, vec![shape("a", 100.0, 100.0, 100.0, 50.0, json!({}))], vec![], vec![]);
    om.align("hcenter", Some(&strings(&["a"])));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][0]["x"].clone()), Some(json!(430.0)));
    om.align("bottom", Some(&strings(&["a"])));
    assert_eq!(om.slide(Some(0)).map(|s| s["objects"][0]["y"].clone()), Some(json!(490.0)));
}

#[test]
fn runtime_distribute_keeps_endpoints_space_evenly_inside_slide() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 0.0, 0.0, 100.0, 20.0, json!({})),
        shape("b", 200.0, 100.0, 100.0, 20.0, json!({})),
        shape("c", 500.0, 300.0, 100.0, 20.0, json!({})),
    ], vec![], vec![]);
    om.distribute("h", Some(&strings(&["c", "a", "b"])));
    assert_eq!(positions(om.slide(Some(0)).unwrap_or(Value::Null)["objects"].as_array().map(Vec::as_slice).unwrap_or(&[])), "0:0,250:100,500:300");
    om.distribute("v", Some(&strings(&["a", "b", "c"])));
    assert_eq!(positions(om.slide(Some(0)).unwrap_or(Value::Null)["objects"].as_array().map(Vec::as_slice).unwrap_or(&[])), "0:0,250:150,500:300");
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 50.0, 50.0, 100.0, 20.0, json!({})),
        shape("b", 700.0, 400.0, 100.0, 20.0, json!({})),
    ], vec![], vec![]);
    om.space_evenly("h", Some(&strings(&["a", "b"])));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["objects"][0]["x"] == json!(0.0) && s["objects"][1]["x"] == json!(860.0));
    assert!(!om.distribute("h", Some(&strings(&["a"]))) && !om.space_evenly("h", Some(&[])));
}

#[test]
fn runtime_equal_size_scales_width_height_both_and_freeform_points() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 0.0, 0.0, 100.0, 40.0, json!({})),
        shape("b", 200.0, 200.0, 200.0, 80.0, json!({})),
        shape("p", 400.0, 0.0, 60.0, 60.0, json!({"type": "freeform", "points": [{"x": 400, "y": 0}, {"x": 460, "y": 60}]})),
    ], vec![], vec![]);
    om.equal_size("w", Some(&strings(&["a", "b", "p"])));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["objects"][0]["w"] == json!(200.0) && s["objects"][1]["w"] == json!(200.0) && s["objects"][2]["w"] == json!(200.0));
    om.equal_size("h", Some(&strings(&["a", "b"])));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["objects"][0]["h"] == json!(80.0) && s["objects"][1]["h"] == json!(80.0));
}

#[test]
fn runtime_equal_size_scales_freeform_points_around_shape_origin() {
    let mut om = Om::new();
    seed(&mut om, vec![
        shape("a", 0.0, 0.0, 100.0, 60.0, json!({})),
        shape("p", 400.0, 0.0, 50.0, 60.0, json!({"type": "freeform", "points": [{"x": 400, "y": 0}, {"x": 450, "y": 60}]})),
    ], vec![], vec![]);
    om.equal_size("w", Some(&strings(&["a", "p"])));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    let p = &s["objects"][1];
    assert_eq!(p["points"][0]["x"], json!(400.0));
    assert_eq!(p["points"][1]["x"], json!(500.0));
    assert_eq!(p["points"][0]["y"], json!(0.0));
}

#[test]
fn runtime_lock_hide_cascades_to_group_descendants() {
    let mut om = Om::new();
    seed(
        &mut om,
        vec![shape("child", 10.0, 10.0, 20.0, 20.0, json!({"groupId": "g"}))],
        vec![group("g", &["child"], 1.0, json!({}))],
        vec![],
    );
    om.lock_hide("locked", true, Some(&strings(&["g"])));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["groups"][0]["locked"] == json!(true) && s["objects"][0]["locked"] == json!(true));
    om.lock_hide("hidden", false, Some(&strings(&["g"])));
    let s = om.slide(Some(0)).unwrap_or(Value::Null);
    assert!(s["groups"][0]["hidden"] == json!(false) && s["objects"][0]["hidden"] == json!(false));
}

#[test]
fn runtime_deterministic_clock_uid_stub_produces_repeatable_ids() {
    let mut om = Om::new();
    let first = om.add_shape("shape", None, None);
    om.reset();
    let second = om.add_shape("shape", None, None);
    assert_eq!(first, second);
    assert_ne!(om.add_shape("shape", None, None), second);
}
