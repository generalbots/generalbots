//! Assertions for #3410 slides animation persistence.

use std::collections::BTreeMap;
use serde_json::{json, Value};
use super::common::{check, regex, suite_file};
use super::t3410_mapping::*;
use super::t3410_state::*;

#[test]
fn issue_3410_animation_transition_mapping() {
    let effect = to_server_animation(&AnimEffect {
        id: "fx1".to_string(),
        element_id: Some("el1".to_string()),
        effect: "wipe".to_string(),
        category: "entrance".to_string(),
        duration_ms: 1500.0,
        delay_ms: 250.0,
        easing: "ease".to_string(),
        start: "after".to_string(),
        direction: "up".to_string(),
        levels: Vec::new(),
    });
    check(effect.animation_type == "wipe", "the effect id is stored as animation_type");
    check(effect.trigger == "after_previous", "the playback trigger is mapped to deck vocabulary");
    check(effect.duration == 1.5 && effect.delay == 0.25, "durations move from ms to seconds");
    check(effect.direction.as_deref() == Some("up"), "the direction survives");

    let restored = from_server_animation(
        &json!({"animation_type": "zoom", "trigger": "with_previous", "duration": 2, "delay": 0.5, "direction": "down"}),
        "el1",
        0,
    );
    check(restored.effect == "zoom" && restored.element_id.as_deref() == Some("el1"), "an effect keeps its element id");
    check(restored.duration_ms == 2000.0 && restored.delay_ms == 500.0, "stored seconds return as editor milliseconds");
    check(restored.start == "with", "the stored trigger returns to the editor vocabulary");
    check(restored.category == "entrance", "the effect category is restored from the catalog");

    let transition = to_server_transition(&Transition {
        kind: "push".to_string(),
        duration: 700.0,
        direction: "right".to_string(),
        easing: "ease-in".to_string(),
        advance: "time".to_string(),
        seconds: 4.0,
    });
    check(transition.transition_type == "push" && transition.duration == 700.0, "transition type/duration are mapped");
    check(
        !transition.advance_on_click && transition.advance_after_time == Some(4.0),
        "auto-advance is stored on TransitionConfig",
    );
    let back = from_server_transition(&json!({
        "transition_type": "wipe", "duration": 900, "direction": "left", "easing": "ease-out",
        "advance_on_click": false, "advance_after_time": 6
    }));
    check(back.kind == "wipe" && back.duration == 900.0, "a stored transition restores type/duration");
    check(back.advance == "time" && back.seconds == 6.0, "a stored auto-advance restores");

    check(!has_deck_animation_data(&json!({"slides": []})), "a deck without animation data is detected");
    check(
        has_deck_animation_data(&json!({"slides": [{"elements": [{"animations": [{"animation_type": "fade"}]}]}]})),
        "element animations count as deck animation data",
    );
    check(
        has_deck_animation_data(&json!({"slides": [{"transition_config": {"transition_type": "fade"}}]})),
        "a slide transition counts as deck animation data",
    );
}

#[test]
fn issue_3410_hydrate_undo_redo_and_persist() {
    let mut anim = SlidesAnimation::new();
    anim.hydrate(&json!({
        "id": "deck1",
        "slides": [{
            "elements": [{"id": "el1", "animations": [{ "animation_type": "wipe", "trigger": "on_click", "duration": 0.8, "delay": 0 }]}],
            "transition_config": {"transition_type": "push", "duration": 600, "direction": "left", "advance_on_click": true}
        }]
    }));
    let Some(slide) = anim.slides.get("0") else {
        assert!(false, "slide 0 hydrated");
        return;
    };
    check(slide.effects.len() == 1 && slide.effects[0].effect == "wipe", "hydrate restores the ordered effect list");
    let Some(transition) = &slide.transition else {
        assert!(false, "slide transition hydrated");
        return;
    };
    check(transition.kind == "push" && transition.duration == 600.0, "hydrate restores transition timing");

    anim.add_effect("fade", "el1");
    check(anim.undo() && anim.effects().len() == 1, "undo removes the last animation change");
    check(anim.redo() && anim.effects().len() == 2, "redo restores it");
    anim.requests.clear();
    anim.persist_now();
    let request = anim
        .requests
        .iter()
        .find(|request| {
            request.url == "/api/slides/element/update"
                && request.body.get("action").and_then(Value::as_str) == Some("set_animations")
        });
    let Some(request) = request else {
        assert!(false, "persisting effects posts the deck element update");
        return;
    };
    check(request.body["presentation_id"] == json!("deck1"), "the deck id is part of the save");
    check(request.body["element_id"] == json!("el1"), "the animation is attached to its element");
    let animations = request.body["animations"].as_array().cloned().unwrap_or_default();
    check(animations.len() == 2, "the whole ordered list is replaced, not appended");
    check(
        animations[0]["animation_type"] == json!("wipe") && animations[1]["animation_type"] == json!("fade"),
        "the playback order survives the save",
    );
    let key = "slides:anim:v1:deck1";
    check(
        anim.store.get(key).map(|value| value.contains("wipe")).unwrap_or(false),
        "the unsaved draft stays recoverable in localStorage",
    );
    check(anim.status == "saved", "the persistence status becomes saved after the server accepts it");
}

#[test]
fn issue_3410_export_discloses_animation_omission() {
    let mut with_slides = BTreeMap::new();
    with_slides.insert(
        "0".to_string(),
        SlideData {
            effects: vec![SlidesAnimation::fresh_effect("wipe", None)],
            transition: None,
        },
    );
    let with_effects = run_export(&with_slides, "pdf");
    let Some(disclosure) = with_effects.first() else {
        assert!(false, "a non-PPTX export disclosure was emitted");
        return;
    };
    check(disclosure.kind == "toast" && disclosure.level.as_deref() == Some("warn"),
        "an animated deck warns before a non-PPTX export download");
    let message = disclosure.message.clone().unwrap_or_default();
    check(
        message.contains("included in PPTX") && message.contains("does not include them"),
        "the export warning names the formats that omit effects",
    );
    check(
        with_effects.len() > 1 && with_effects[1].kind == "fetch",
        "the warning is shown before the export request is sent",
    );
    let pptx_effects = run_export(&with_slides, "pptx");
    check(
        !pptx_effects.iter().any(|event| event.kind == "toast")
            && pptx_effects.iter().any(|event| event.kind == "fetch"),
        "PPTX export carries native timing without the omission warning",
    );
    let without_effects = run_export(&BTreeMap::new(), "pdf");
    check(
        !without_effects.iter().any(|event| event.kind == "toast"),
        "a deck without animation data gets no misleading export warning",
    );
}

#[test]
fn issue_3410_panel_source_contracts() {
    let timeline = suite_file("slides/modules/16_anim_timeline.js");
    let transitions = suite_file("slides/modules/17_anim_transitions.js");
    let motion = suite_file("slides/modules/16b_anim_motion.js");
    let css = suite_file("slides/slides-animation.css");
    let toolbar = suite_file("slides/modules/08_toolbar.js");
    check(
        timeline.contains("ev.key === \"Escape\"") && transitions.contains("ev.key === \"Escape\""),
        "both animation panels close with the keyboard",
    );
    let undo = r#"(ev.ctrlKey || ev.metaKey) && String(ev.key).toLowerCase() === "z""#;
    check(
        timeline.contains(undo) && transitions.contains(undo),
        "both animation panels undo and redo from the keyboard",
    );
    check(
        timeline.contains("ev.key !== \"Tab\"") && transitions.contains("ev.key !== \"Tab\""),
        "both animation panels keep focus inside the dialog",
    );
    check(
        motion.contains("pointerdown") && motion.contains("pointermove") && motion.contains("pointerup"),
        "the motion path is editable with pointer/touch events",
    );
    check(
        regex(r"touch-action:\s*none").is_match(&css)
            && regex(r"max-width:\s*calc\(100vw - 24px\)").is_match(&css),
        "the animation panel fits a 390px viewport and disables page pan while dragging",
    );
    check(
        toolbar.contains("discloseAnimationExport(format);")
            && toolbar.contains("if (exportFormat === \"pptx\") return;")
            && toolbar.contains("slides-export-animations-omitted")
            && toolbar.contains("Animation timing and slide transitions are included in PPTX; this export format does not include them."),
        "toolbar skips the omitted-timing warning for PPTX and keeps it for other formats",
    );
}
