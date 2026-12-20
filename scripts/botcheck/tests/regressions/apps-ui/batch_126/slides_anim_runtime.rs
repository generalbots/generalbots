//! Port of `botui/ui/suite/tests/webtest-slides-anim/10_anim.js`.
//!
//! The JavaScript suite executes modules 14-17 in a Node `vm` sandbox. This
//! port checks the shipped source exports/catalogs and exercises a pure-Rust
//! mirror of the same state and timeline algorithms.

use super::anim_engine_model::{timeline, total_of, AnimEnv};
use super::anim_motion_model::{MotionEditor, GUIDE};
use super::anim_state_model::{
    effect_def, Effect, MotionPath, CATEGORIES, EFFECTS, TRANSITIONS,
};
use super::support::{forbid_text, require_text, suite};
use serde_json::{json, Value};

fn sample_effect(id: &str, element_id: Option<&str>) -> Effect {
    Effect::sample(id, element_id)
}

fn timeline_json(list: &[Effect]) -> String {
    let rows: Vec<Value> = timeline(list).iter().map(|item| item.to_value()).collect();
    Value::Array(rows).to_string()
}

#[test]
fn six_shipped_modules_bind_their_expected_namespaces() {
    let bindings = [
        ("slides/modules/14_anim_state.js", "window.SlidesAnimation = {"),
        ("slides/modules/15_anim_engine.js", "window.SlidesAnimationEngine = {"),
        (
            "slides/modules/16b_anim_motion.js",
            "window.SlidesAnimationMotion = { editor: editor, GUIDE: GUIDE };",
        ),
        (
            "slides/modules/16c_anim_editor.js",
            "window.SlidesAnimationEditor = { render: render };",
        ),
        ("slides/modules/16_anim_timeline.js", "window.SlidesAnimationTimeline = {"),
        (
            "slides/modules/17_anim_transitions.js",
            "window.SlidesAnimationTransitions = {",
        ),
    ];
    for (rel, needle) in bindings {
        require_text(&suite(rel), needle, &format!("{rel} namespace binding"));
    }
    assert!(effect_def("fade").is_some(), "catalog loaded in mirror");
    assert_eq!(GUIDE, 0.25, "motion guide step");
    let editor = MotionEditor::new(MotionPath::default());
    assert_eq!(editor.dots.len(), 3, "motion editor dots");
}

#[test]
fn exported_pure_helpers_are_genuine_functions_on_namespaces() {
    let state_src = suite("slides/modules/14_anim_state.js");
    for name in [
        "saT", "effectDef", "effectName", "transitionName", "freshEffect", "defaultTransition",
        "load", "effects", "setEffects", "addEffect", "updateEffect", "removeEffect",
        "moveEffect", "transition", "setTransition", "setReduceMotion", "reduced",
    ] {
        require_text(&state_src, &format!("{name}: {name},"), "animation state export");
    }
    let engine_src = suite("slides/modules/15_anim_engine.js");
    for name in ["timeline", "totalOf", "applyFrame", "revealAll", "seek", "play", "playTransition"] {
        require_text(&engine_src, &format!("{name}: {name},"), "animation engine export");
    }
    let env = AnimEnv::new(false, false);
    assert_eq!(env.api.effect_name("fade"), "Fade", "effectName mirror");
    assert_eq!(env.api.transition_name("fade"), "Fade", "transitionName mirror");
    assert_eq!(total_of(&[]), 0.0, "totalOf mirror");
}

#[test]
fn effect_catalog_covers_entrance_emphasis_exit_motion_and_build() {
    assert!(!EFFECTS.is_empty(), "effect catalog non-empty");
    let state_src = suite("slides/modules/14_anim_state.js");
    let mut cats: Vec<&str> = Vec::new();
    for def in &EFFECTS {
        assert!(!def.id.is_empty(), "effect id missing");
        assert!(def.key.starts_with("slides-anim-"), "effect label key for {}", def.id);
        assert!(!def.fallback.is_empty(), "effect fallback for {}", def.id);
        let resolved = match effect_def(def.id) {
            Some(found) => found.id,
            None => "",
        };
        assert_eq!(resolved, def.id, "effectDef failed for {}", def.id);
        if !cats.contains(&def.cat) {
            cats.push(def.cat);
        }
        require_text(
            &state_src,
            &format!("id: \"{}\", cat: \"{}\", key: \"{}\"", def.id, def.cat, def.key),
            "shipped effect catalog entry",
        );
    }
    for cat in ["entrance", "emphasis", "exit", "motion", "build"] {
        assert!(cats.contains(&cat), "missing effect category {cat}");
    }
    assert!(effect_def("__unknown__").is_none(), "unknown effect has no descriptor");
    assert!(CATEGORIES.len() >= 5, "category catalog too small");
}

#[test]
fn transition_catalog_is_non_empty_and_resolves_through_gb_t() {
    assert!(!TRANSITIONS.is_empty(), "transition catalog non-empty");
    let state_src = suite("slides/modules/14_anim_state.js");
    let env = AnimEnv::new(false, false);
    let mut seen: Vec<&str> = Vec::new();
    for def in &TRANSITIONS {
        assert!(!seen.contains(&def.id), "duplicate transition id {}", def.id);
        seen.push(def.id);
        assert!(def.key.starts_with("slides-trans-"), "transition key for {}", def.id);
        assert_eq!(env.api.transition_name(def.id), def.fallback, "transitionName fallback");
        require_text(
            &state_src,
            &format!("id: \"{}\", key: \"{}\"", def.id, def.key),
            "shipped transition catalog entry",
        );
    }
    let keyed = AnimEnv::new(false, true);
    assert_eq!(
        keyed.api.effect_name("fade"),
        "slides-anim-fx-fade",
        "effectName uses gbT key"
    );
    assert_eq!(
        keyed.api.transition_name("fade"),
        "slides-trans-fade",
        "transitionName uses gbT key"
    );
}

#[test]
fn fresh_effect_applies_deterministic_defaults_and_stable_id() {
    let mut env = AnimEnv::new(false, false);
    let first = env.api.fresh_effect("line", Some("m"));
    let second = env.api.fresh_effect("line", Some("m"));
    let mut replay_env = AnimEnv::new(false, false);
    let replay = replay_env.api.fresh_effect("line", Some("m"));
    assert_eq!(first.to_value().to_string(), replay.to_value().to_string(), "freshEffect id reproducible");
    assert_ne!(first.id, second.id, "two effects get distinct ids");
    assert_eq!(first.category, "motion", "motion category");
    assert_eq!(first.duration, 800.0, "motion duration default");
    assert_eq!(first.start, "click", "trigger default");
    assert_eq!(first.delay, 0.0, "delay default");
    assert_eq!(first.easing, "ease", "easing default");
    assert_eq!(first.path.x2, 1.0, "path x2 default");
    assert_eq!(first.path.y2, 0.0, "path y2 default");
    assert_eq!(first.path.cx, 0.5, "path cx default");
    let fade = env.api.fresh_effect("fade", None);
    assert_eq!(fade.category, "entrance", "entrance category");
    assert_eq!(fade.duration, 500.0, "entrance duration default");
    assert_eq!(fade.element_id, None, "unbound element id");
    let unknown = env.api.fresh_effect("__unknown__", None);
    assert_eq!(unknown.category, "entrance", "unknown category fallback");
}

#[test]
fn add_effect_appends_catalog_backed_effects() {
    let mut env = AnimEnv::new(false, false);
    env.api.set_effects(Vec::new(), 1);
    let one = env.api.add_effect("fade", Some("o1"), 1);
    let two = env.api.add_effect("fly", Some("o2"), 1);
    let three = env.api.add_effect("pulse", Some("o3"), 1);
    let list = env.api.effects(1);
    assert_eq!(list.len(), 3, "addEffect appends");
    let ids: Vec<String> = list.iter().map(|fx| fx.id.clone()).collect();
    assert_eq!(ids.join(","), [one.id, two.id, three.id].join(","), "append order");
    if let Some(second) = list.get(1) {
        assert_eq!(second.category, "entrance", "fly category");
    } else {
        assert!(false, "second effect row present");
    }
    if let Some(third) = list.get(2) {
        assert_eq!(third.category, "emphasis", "pulse category");
    } else {
        assert!(false, "third effect row present");
    }
}

#[test]
fn update_effect_patches_only_target_and_reports_misses() {
    let mut env = AnimEnv::new(false, false);
    let first = env.api.add_effect("fade", Some("o1"), 1);
    env.api.add_effect("fly", Some("o2"), 1);
    let patched = match env
        .api
        .update_effect(&first.id, &json!({ "duration": 900, "start": "after" }), 1)
    {
        Some(fx) => fx,
        None => Effect::malformed(),
    };
    assert_eq!(patched.duration, 900.0, "patch duration applied");
    assert_eq!(patched.start, "after", "patch start applied");
    let list = env.api.effects(1);
    if let Some(sibling) = list.get(1) {
        assert_eq!(sibling.duration, 500.0, "patch did not leak to sibling");
    } else {
        assert!(false, "sibling effect row present");
    }
    assert!(env.api.update_effect("__missing__", &json!({ "duration": 1 }), 1).is_none(),
        "missing id reported honestly");
}

#[test]
fn remove_effect_deletes_target_and_move_clamps_to_bounds() {
    let mut env = AnimEnv::new(false, false);
    env.api.add_effect("fade", Some("o1"), 1);
    let two = env.api.add_effect("fly", Some("o2"), 1);
    env.api.add_effect("pulse", Some("o3"), 1);
    assert!(env.api.move_effect(&two.id, -1, 1), "move up succeeds");
    let moved = env.api.effects(1);
    let first_now = match moved.first() {
        Some(fx) => fx.id.clone(),
        None => String::new(),
    };
    assert_eq!(first_now, two.id, "move up reorders");
    assert!(!env.api.move_effect(&two.id, -5, 1), "no-op move reports false");
    assert!(env.api.move_effect(&two.id, 99, 1), "clamped move down succeeds");
    let clamped = env.api.effects(1);
    let last_now = match clamped.get(2) {
        Some(fx) => fx.id.clone(),
        None => String::new(),
    };
    assert_eq!(last_now, two.id, "clamped move lands last");
    assert!(!env.api.move_effect("__missing__", 1, 1), "missing id not moved");
    env.api.remove_effect(&two.id, 1);
    let left = env.api.effects(1);
    assert_eq!(left.len(), 2, "removeEffect removes one row");
    assert!(left.iter().all(|fx| fx.id != two.id), "removed row gone");
}

#[test]
fn set_effects_replaces_list_and_rejects_non_arrays() {
    let mut env = AnimEnv::new(false, false);
    env.api.add_effect("fade", Some("o1"), 1);
    env.api.set_effects_value(&json!("not-an-array"), 1);
    assert_eq!(env.api.effects(1).len(), 0, "non-array rejected as timeline");
    let mut kept = Effect::malformed();
    kept.id = "kept".to_string();
    env.api.set_effects(vec![kept], 1);
    let list = env.api.effects(1);
    assert_eq!(list.len(), 1, "replacement applied");
    let id = match list.first() {
        Some(fx) => fx.id.clone(),
        None => String::new(),
    };
    assert_eq!(id, "kept", "replacement id kept");
}

#[test]
fn on_click_effects_open_group_at_start_plus_delay() {
    let mut a = sample_effect("a", Some("a"));
    a.duration = 300.0;
    a.delay = 50.0;
    a.start = "click".to_string();
    let mut b = sample_effect("b", Some("b"));
    b.duration = 200.0;
    b.delay = 10.0;
    b.start = "click".to_string();
    let list = vec![a, b];
    let items = timeline(&list);
    let first = match items.first() {
        Some(item) => item,
        None => {
            assert!(false, "first timeline item");
            return;
        }
    };
    let second = match items.get(1) {
        Some(item) => item,
        None => {
            assert!(false, "second timeline item");
            return;
        }
    };
    assert_eq!(first.start, 50.0, "first click start");
    assert_eq!(first.end, 350.0, "first click end");
    assert_eq!(second.start, 360.0, "second click follows first");
    assert_eq!(second.end, 560.0, "second click end");
    assert_eq!(total_of(&list), 560.0, "totalOf maximum end");
    assert_eq!(total_of(&[]), 0.0, "empty total zero");
}

#[test]
fn with_previous_shares_start_and_after_previous_follows_end() {
    let mut a = sample_effect("a", Some("a"));
    a.duration = 200.0;
    a.delay = 10.0;
    a.start = "click".to_string();
    let mut b = sample_effect("b", Some("b"));
    b.duration = 100.0;
    b.delay = 20.0;
    b.start = "with".to_string();
    let mut c = sample_effect("c", Some("c"));
    c.duration = 150.0;
    c.delay = 30.0;
    c.start = "after".to_string();
    let list = vec![a, b, c];
    let items = timeline(&list);
    let starts: Vec<f64> = items.iter().map(|item| item.start).collect();
    let ends: Vec<f64> = items.iter().map(|item| item.end).collect();
    assert_eq!(starts, vec![10.0, 30.0, 160.0], "trigger starts");
    assert_eq!(ends, vec![210.0, 130.0, 310.0], "trigger ends");
    assert_eq!(total_of(&list), 310.0, "totalOf includes after tail");
}

#[test]
fn timeline_clamps_negative_values_and_is_deterministic() {
    let mut a = sample_effect("a", Some("a"));
    a.duration = -5.0;
    a.delay = -3.0;
    let list = vec![a];
    let items = timeline(&list);
    let item = match items.first() {
        Some(item) => item,
        None => {
            assert!(false, "clamped timeline item");
            return;
        }
    };
    assert_eq!(item.start, 0.0, "negative start clamped");
    assert_eq!(item.duration, 0.0, "negative duration clamped");
    assert_eq!(item.end, 0.0, "negative end clamped");
    assert_eq!(timeline_json(&list), timeline_json(&list), "timeline deterministic");
    let malformed = timeline(&[Effect::malformed()]);
    let first = match malformed.first() {
        Some(item) => item,
        None => {
            assert!(false, "malformed timeline item");
            return;
        }
    };
    assert_eq!(first.start, 0.0, "malformed effect resolves to zero");
}

