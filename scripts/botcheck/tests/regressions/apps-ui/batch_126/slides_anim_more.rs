//! Port of `botui/ui/suite/tests/webtest-slides-anim/11_anim_more.js`.
//!
//! Engine, DOM-node reactions, transitions, reduce-motion and static source
//! contracts are reproduced against a pure-Rust mirror plus the shipped files.

use super::anim_engine_model::{total_of, AnimEnv, PlayOutcome, PlayTarget};
use super::anim_motion_model::MotionEditor;
use super::anim_state_model::{Effect, MotionPath, Transition};
use super::support::{forbid_match, forbid_text, regex, require_text, suite};
use serde_json::{json, Value};

const MODULE_RELS: [&str; 6] = [
    "slides/modules/14_anim_state.js",
    "slides/modules/15_anim_engine.js",
    "slides/modules/16b_anim_motion.js",
    "slides/modules/16c_anim_editor.js",
    "slides/modules/16_anim_timeline.js",
    "slides/modules/17_anim_transitions.js",
];

fn sample(id: &str, element_id: &str, kind: &str, category: &str, duration: f64) -> Effect {
    let mut fx = Effect::sample(id, Some(element_id));
    fx.effect = kind.to_string();
    fx.category = category.to_string();
    fx.duration = duration;
    fx
}

fn style_value(env: &AnimEnv, id: &str, key: &str) -> Option<String> {
    env.node(id)?.style_get(key)
}

fn opacity(env: &AnimEnv, id: &str) -> Option<f64> {
    let raw = style_value(env, id, "opacity")?;
    match raw.parse::<f64>() {
        Ok(value) => Some(value),
        Err(_) => None,
    }
}


#[test]
fn seek_applies_initial_progress_and_final_states() {
    let mut env = AnimEnv::new(false, false);
    env.stage(&["enter", "exit"]);
    let mut exit = sample("fade-out", "exit", "fade-out", "exit", 200.0);
    exit.start = "after".to_string();
    let list = vec![sample("fade", "enter", "fade", "entrance", 200.0), exit];
    assert_eq!(total_of(&list), 400.0, "two-step build total");
    env.seek(100.0, Some(list.clone()));
    assert_eq!(env.time(), 100.0, "seek publishes time");
    assert_eq!(env.total(), 400.0, "seek publishes total");
    let enter_opacity = match opacity(&env, "enter") {
        Some(value) => value,
        None => {
            assert!(false, "entrance opacity mid-progress");
            return;
        }
    };
    assert!(enter_opacity > 0.0 && enter_opacity < 1.0, "entrance mid-progress");
    assert!(style_value(&env, "exit", "opacity").is_none(), "not-yet-started exit unforced");
    env.seek(250.0, Some(list.clone()));
    let exit_opacity = match opacity(&env, "exit") {
        Some(value) => value,
        None => {
            assert!(false, "exit opacity mid-progress");
            return;
        }
    };
    assert!(exit_opacity > 0.0 && exit_opacity < 1.0, "exit mid-progress");
    env.seek(999.0, Some(list));
    assert_eq!(env.time(), 400.0, "seek clamps to total");
    assert_eq!(style_value(&env, "exit", "opacity").as_deref(), Some("0"), "exit final state");
    assert!(env.failed().is_empty(), "no failed effects");
}

#[test]
fn motion_path_generation_is_deterministic_and_settles_at_endpoint() {
    let mut env = AnimEnv::new(false, false);
    env.stage(&["mover"]);
    let mut fx = sample("line", "mover", "line", "motion", 400.0);
    fx.path = MotionPath { x1: 0.0, y1: 0.0, cx: 0.5, cy: 0.0, x2: 1.0, y2: 0.0 };
    let list = vec![fx];
    env.seek(200.0, Some(list.clone()));
    let first = style_value(&env, "mover", "transform");
    env.seek(200.0, Some(list.clone()));
    assert_eq!(first, style_value(&env, "mover", "transform"), "path point deterministic");
    assert_eq!(first.as_deref(), Some("translate(50px,0px)"), "quadratic midpoint");
    env.reveal_all(Some(list));
    assert_eq!(
        style_value(&env, "mover", "transform").as_deref(),
        Some("translate(100px,0px)"),
        "path endpoint applied"
    );
}

#[test]
fn broken_effect_is_reported_while_healthy_effect_reaches_state() {
    let mut env = AnimEnv::new(false, false);
    env.stage(&["bad", "good"]);
    if let Some(node) = env.node_mut("bad") {
        node.set_attribute("style", "opacity: 1;");
        node.ignore_style_attr = true;
        node.opacity_override = Some("1".to_string());
        node.fail_opacity_set = true;
    }
    let mut broken = sample("broken", "bad", "fade", "entrance", 100.0);
    broken.start = "click".to_string();
    let mut healthy = sample("healthy", "good", "fade", "entrance", 100.0);
    healthy.start = "with".to_string();
    let list = vec![broken, healthy];
    env.seek(50.0, Some(list.clone()));
    assert!(env.failed().iter().any(|id| id == "broken"), "broken effect recorded");
    let good_opacity = match opacity(&env, "good") {
        Some(value) => value,
        None => 0.0,
    };
    assert!(good_opacity > 0.0, "healthy effect not blocked");
    env.reveal_all(Some(list));
    assert_eq!(
        style_value(&env, "bad", "opacity").as_deref(),
        Some("1"),
        "broken element remains visible/restored"
    );
}

#[test]
fn reveal_all_shows_every_build_paragraph_immediately() {
    let mut env = AnimEnv::new(false, false);
    env.stage(&["build"]);
    env.paragraphs_on("build", 3);
    let list = vec![sample("paragraph", "build", "paragraph", "build", 300.0)];
    env.seek(0.0, Some(list.clone()));
    if let Some(node) = env.node("build") {
        assert!(node.paragraphs.iter().all(|item| item.as_deref() == Some("0")), "build starts hidden");
    } else {
        assert!(false, "build node present");
    }
    env.reveal_all(Some(list));
    if let Some(node) = env.node("build") {
        assert!(node.paragraphs.iter().all(|item| item.as_deref() == Some("1")), "build reveals all");
    } else {
        assert!(false, "build node present after reveal");
    }
}

#[test]
fn reduced_play_skips_frame_loop_and_settles_final_states() {
    let mut env = AnimEnv::new(false, false);
    env.stage(&["x"]);
    env.api.set_reduce_motion(true);
    let list = vec![sample("fade-out", "x", "fade-out", "exit", 500.0)];
    let outcome = env.play(list, true);
    assert_eq!(outcome, PlayOutcome::Immediate, "play returns resolved promise");
    assert_eq!(env.raf_requests(), 0, "no frame requested in reduced mode");
    assert_eq!(
        style_value(&env, "x", "opacity").as_deref(),
        Some("0"),
        "reduced mode shows final state"
    );
}

#[test]
fn normal_play_advances_scrubber_through_frames_to_final_state() {
    let mut env = AnimEnv::new(false, false);
    env.stage(&["y"]);
    let list = vec![sample("fade-out", "y", "fade-out", "exit", 100.0)];
    let outcome = env.play(list, false);
    assert_eq!(outcome, PlayOutcome::Pending, "play returns pending promise");
    assert_eq!(env.pending_frames(), 1, "play requests a frame");
    env.run_frame(0.0);
    assert_eq!(env.pending_frames(), 1, "first tick schedules follow-up");
    assert_eq!(env.time(), 0.0, "first tick time zero");
    env.run_frame(200.0);
    assert_eq!(
        style_value(&env, "y", "opacity").as_deref(),
        Some("0"),
        "play settles at end"
    );
    assert!(!env.playing(), "play leaves engine stopped");
}

#[test]
fn reduce_motion_flag_and_media_query_are_honored_and_serialized() {
    let env = AnimEnv::new(false, false);
    assert!(!env.api.reduced(), "default reduce-motion off");
    let env_media = AnimEnv::new(true, false);
    assert!(env_media.api.reduced(), "prefers-reduced-motion honored");
    let mut env = AnimEnv::new(false, false);
    env.api.set_reduce_motion(true);
    assert!(env.api.reduced(), "deck flag enables reduced motion");
    assert!(env.api.load().reduce_motion, "reduce flag round-trips storage");
    env.api.set_reduce_motion(false);
    assert!(!env.api.reduced(), "deck flag disables reduced motion");
}

#[test]
fn default_transition_is_well_formed_and_overridable_per_slide() {
    let mut env = AnimEnv::new(false, false);
    let def = env.api.default_transition();
    assert_eq!(def.kind, "fade", "default transition type");
    assert_eq!(def.duration, 500.0, "default transition duration");
    assert_eq!(def.advance, "click", "default transition advance");
    let mut cfg = Transition::config("wipe", 900.0);
    cfg.direction = "right".to_string();
    cfg.advance = "time".to_string();
    cfg.seconds = 7.0;
    env.api.set_transition(cfg, 0, false);
    let override0 = env.api.transition(0, true);
    if let Some(row) = override0 {
        assert_eq!(row.kind, "wipe", "override type applied");
        assert_eq!(row.duration, 900.0, "override duration applied");
    } else {
        assert!(false, "slide override present");
    }
    let inherited = env.api.transition(1, true);
    if let Some(row) = inherited {
        assert_eq!(row.kind, "fade", "unrelated slide inherits default");
    } else {
        assert!(false, "inherited transition present");
    }
    assert!(env.api.transition(1, false).is_none(), "inherit=false returns none");
}

#[test]
fn apply_to_all_resets_overrides_and_survives_serialization() {
    let mut env = AnimEnv::new(false, false);
    env.api.set_transition(Transition::config("wipe", 700.0), 0, false);
    env.api.set_transition(Transition::config("push", 100.0), 2, true);
    let transition0 = env.api.transition(0, true);
    if let Some(row) = transition0 {
        assert_eq!(row.kind, "push", "apply-to-all updates default");
    } else {
        assert!(false, "default transition present after apply-to-all");
    }
    assert_eq!(env.api.state.slides.len(), 0, "apply-to-all clears stale slide overrides");
    let loaded = env.api.load();
    assert_eq!(loaded.default_transition.kind, "push", "transition round-trips storage");
}

#[test]
fn play_transition_never_throws_and_noops_when_reduced_or_unsupported() {
    let mut env = AnimEnv::new(false, false);
    let mut target = PlayTarget::new();
    let fade = Transition::config("fade", 100.0);
    let none = Transition::config("none", 100.0);
    env.api.set_reduce_motion(true);
    env.play_transition(Some(&mut target), Some(&fade));
    assert_eq!(target.animate_calls, 0, "reduced mode skips transition");
    env.api.set_reduce_motion(false);
    env.play_transition(None, Some(&fade));
    env.play_transition(Some(&mut target), Some(&none));
    assert_eq!(target.animate_calls, 0, "none transition does not animate");
    env.play_transition(Some(&mut target), Some(&fade));
    assert_eq!(target.animate_calls, 1, "supported transition animates");
    let mut throwing = PlayTarget::throwing();
    env.play_transition(Some(&mut throwing), Some(&fade));
    assert_eq!(throwing.animate_calls, 0, "throwing animate is caught");
}

#[test]
fn identical_authoring_sequences_serialize_identical_deck_json() {
    fn build() -> String {
        let mut env = AnimEnv::new(false, false);
        let api = &mut env.api;
        api.set_effects(Vec::new(), 1);
        api.add_effect("fade", Some("o1"), 1);
        api.add_effect("fly", Some("o2"), 1);
        let second_id = match api.effects(1).get(1) {
            Some(fx) => fx.id.clone(),
            None => String::new(),
        };
        api.move_effect(&second_id, -1, 1);
        api.set_transition(Transition::config("wipe", 700.0), 1, false);
        api.set_reduce_motion(true);
        api.state_json()
    }
    let first = build();
    assert_eq!(first, build(), "deck serialization reproducible");
    let parsed: Value = match serde_json::from_str(&first) {
        Ok(value) => value,
        Err(_) => json!({}),
    };
    let slide1 = parsed.get("slides").and_then(|slides| slides.get("1"));
    let effects = slide1.and_then(|slide| slide.get("effects")).and_then(Value::as_array);
    let effects = match effects {
        Some(rows) => rows,
        None => {
            assert!(false, "serialized timeline has effects");
            return;
        }
    };
    assert_eq!(effects.len(), 2, "serialized timeline keeps effects");
    let first_start = effects
        .first()
        .and_then(|fx| fx.get("start"))
        .and_then(Value::as_str);
    assert_eq!(first_start, Some("click"), "reordered effect serialized");
    assert_eq!(
        parsed.get("reduceMotion").and_then(Value::as_bool),
        Some(true),
        "reduce flag serialized"
    );
}

#[test]
fn static_motion_editor_snaps_to_guides_and_clamps() {
    let source = suite("slides/modules/16b_anim_motion.js");
    require_text(&source, "var GUIDE = 0.25", "guide step present");
    require_text(&source, "Math.round(v / GUIDE) * GUIDE", "snap uses guide step");
    require_text(&source, "Math.max(0, Math.min(1, v))", "clamp to 0..1 present");
}

#[test]
fn motion_editor_exposes_points_and_snaps_keyboard_edits() {
    let mut env = AnimEnv::new(false, false);
    let mut fx = env.api.fresh_effect("line", Some("m"));
    let mut changes: Vec<MotionPath> = Vec::new();
    let mut editor = MotionEditor::new(fx.path.clone());
    assert_eq!(editor.points, fx.path, "editor exposes working path");
    let dot = match editor.dot("control") {
        Some(dot) => dot,
        None => {
            assert!(false, "control dot present");
            return;
        }
    };
    assert_eq!(dot.keydown_handlers, 1, "control point has one keydown handler");
    if editor.keydown("control", "ArrowRight", true) {
        fx.path = editor.points.clone();
        changes.push(editor.points.clone());
    }
    assert_eq!(fx.path.cx, 0.75, "snapped keyboard step");
    assert_eq!(changes.len(), 1, "onChange reported once");
    if let Some(point) = changes.first() {
        assert_eq!(point.cx, 0.75, "onChange reports snapped point");
    }
    if editor.keydown("control", "ArrowRight", true) {
        fx.path = editor.points.clone();
        changes.push(editor.points.clone());
    }
    assert_eq!(fx.path.cx, 1.0, "point clamps at canvas edge");
}

#[test]
fn static_editor_catalogs_expose_triggers_and_fields() {
    let source = suite("slides/modules/16c_anim_editor.js");
    for key in [
        "slides-anim-start-click",
        "slides-anim-start-with",
        "slides-anim-start-after",
    ] {
        require_text(&source, &format!("\"{key}\""), "trigger option key");
    }
    for key in [
        "slides-anim-duration",
        "slides-anim-delay",
        "slides-anim-easing",
        "slides-anim-direction",
    ] {
        require_text(&source, &format!("\"{key}\""), "editor field key");
    }
    require_text(&source, "M.editor(fx", "motion editor reachable from effect editor");
    require_text(&source, "E.play([fx])", "single-effect preview reachable");
}

#[test]
fn static_timeline_and_transition_panels_keep_a11y_markers_and_api_calls() {
    let panel = suite("slides/modules/16_anim_timeline.js");
    require_text(&panel, "role\", \"dialog\"", "timeline dialog role");
    require_text(&panel, "role\", \"status\"", "timeline status role");
    require_text(&panel, "aria-live\", \"polite\"", "timeline polite live region");
    require_text(&panel, "A.moveEffect", "reorder wired to moveEffect");
    require_text(&panel, "A.setEffects(reordered)", "drag reorder wired to setEffects");
    let gallery = suite("slides/modules/17_anim_transitions.js");
    require_text(&gallery, "A.TRANSITIONS", "gallery driven by transition catalog");
    require_text(&gallery, "E.playTransition", "preview wired to engine");
    require_text(&gallery, "role\", \"status\"", "transition status role");
    require_text(&gallery, "aria-live\", \"polite\"", "transition polite live region");
    forbid_text(&gallery, "confirm(", "no blocking confirm dialog");
    forbid_text(&gallery, "prompt(", "no blocking prompt dialog");
    forbid_text(&gallery, "alert(", "no blocking alert dialog");
}

#[test]
fn static_engine_applies_guarded_non_blocking_frames() {
    let source = suite("slides/modules/15_anim_engine.js");
    require_text(&source, "applyPatch(element", "frames applied as inline styles");
    require_text(&source, "failedIds.push", "effect failures recorded");
    require_text(&source, "revealAll(currentList)", "final states guaranteed after failure");
    require_text(&source, "catch (e)", "effect application wrapped against errors");
}

#[test]
fn static_shipped_animation_modules_have_no_cdn_eval_or_raw_html() {
    for rel in MODULE_RELS {
        let source = suite(rel);
        forbid_match(
            &source,
            r"(?i)unpkg|jsdelivr|cdnjs|https://",
            &format!("{rel} external URL"),
        );
        forbid_text(&source, "eval(", &format!("{rel} eval"));
        forbid_text(&source, "innerHTML", &format!("{rel} innerHTML"));
        if let Some(rx) = regex(r#"http://[^"'\s]+"#, "animation URL scan") {
            for found in rx.find_iter(&source) {
                assert_eq!(
                    found.as_str(),
                    "http://www.w3.org/2000/svg",
                    "{rel} has non-SVG URL: {}",
                    found.as_str()
                );
            }
        }
    }
}

