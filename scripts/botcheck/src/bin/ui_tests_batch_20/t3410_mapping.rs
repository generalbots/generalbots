//! Rust port of botui/ui/suite/tests/3410_slides_anim_persist_test.js.
//!
//! Reimplements the animation/transition server mapping, deck hydration,
//! undo/redo, element-update persistence request, localStorage draft and the
//! export disclosure from 14_anim_state.js / 14b_anim_persist.js /
//! 08_toolbar.js. Source contracts for the timeline/transitions/motion panels
//! are checked directly against the shipped files.

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct AnimEffect {
    pub(super) id: String,
    pub(super) element_id: Option<String>,
    pub(super) effect: String,
    pub(super) category: String,
    pub(super) duration_ms: f64,
    pub(super) delay_ms: f64,
    pub(super) easing: String,
    pub(super) start: String,
    pub(super) direction: String,
    pub(super) levels: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Transition {
    pub(super) kind: String,
    pub(super) duration: f64,
    pub(super) direction: String,
    pub(super) easing: String,
    pub(super) advance: String,
    pub(super) seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ServerAnimation {
    pub(super) animation_type: String,
    pub(super) trigger: String,
    pub(super) duration: f64,
    pub(super) delay: f64,
    pub(super) direction: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ServerTransition {
    pub(super) transition_type: String,
    pub(super) duration: f64,
    pub(super) direction: Option<String>,
    pub(super) easing: Option<String>,
    pub(super) advance_on_click: bool,
    pub(super) advance_after_time: Option<f64>,
}

pub(super) fn default_transition() -> Transition {
    Transition {
        kind: "fade".to_string(),
        duration: 500.0,
        direction: "left".to_string(),
        easing: "ease".to_string(),
        advance: "click".to_string(),
        seconds: 5.0,
    }
}

pub(super) fn effect_category(id: &str) -> Option<&'static str> {
    match id {
        "fade" | "fly" | "wipe" | "zoom" => Some("entrance"),
        "pulse" | "spin" | "grow" => Some("emphasis"),
        "fade-out" | "fly-out" => Some("exit"),
        "line" | "curve" | "custom" => Some("motion"),
        "paragraph" => Some("build"),
        _ => None,
    }
}

pub(super) fn ms_to_seconds(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value.round() / 1000.0
    } else {
        0.0
    }
}

pub(super) fn seconds_to_ms(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        (value * 1000.0).round()
    } else {
        0.0
    }
}

pub(super) fn number_or_zero(value: Option<f64>) -> f64 {
    match value {
        Some(value) if value.is_finite() => value,
        _ => 0.0,
    }
}

pub(super) fn to_server_animation(fx: &AnimEffect) -> ServerAnimation {
    let trigger = match fx.start.as_str() {
        "click" => "on_click",
        "with" => "with_previous",
        "after" => "after_previous",
        _ => "on_click",
    };
    ServerAnimation {
        animation_type: fx.effect.clone(),
        trigger: trigger.to_string(),
        duration: ms_to_seconds(fx.duration_ms),
        delay: ms_to_seconds(fx.delay_ms),
        direction: if fx.direction.is_empty() { None } else { Some(fx.direction.clone()) },
    }
}

pub(super) fn from_server_animation(animation: &Value, element_id: &str, order: usize) -> AnimEffect {
    let effect = animation
        .get("animation_type")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("fade")
        .to_string();
    let trigger = animation.get("trigger").and_then(Value::as_str).unwrap_or("");
    let start = match trigger {
        "on_click" => "click",
        "with_previous" => "with",
        "after_previous" => "after",
        _ => "click",
    };
    let direction = animation
        .get("direction")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("left");
    AnimEffect {
        id: format!("fx_{element_id}_{order}"),
        element_id: Some(element_id.to_string()),
        category: effect_category(&effect).unwrap_or("entrance").to_string(),
        duration_ms: seconds_to_ms(number_or_zero(animation.get("duration").and_then(Value::as_f64))),
        delay_ms: seconds_to_ms(number_or_zero(animation.get("delay").and_then(Value::as_f64))),
        easing: "ease".to_string(),
        start: start.to_string(),
        direction: direction.to_string(),
        effect,
        levels: Vec::new(),
    }
}

pub(super) fn to_server_transition(cfg: &Transition) -> ServerTransition {
    let advance = cfg.advance == "time";
    ServerTransition {
        transition_type: if cfg.kind.is_empty() { "none".to_string() } else { cfg.kind.clone() },
        duration: if cfg.duration.is_finite() && cfg.duration != 0.0 { cfg.duration } else { 0.0 },
        direction: if cfg.direction.is_empty() { None } else { Some(cfg.direction.clone()) },
        easing: if cfg.easing.is_empty() { None } else { Some(cfg.easing.clone()) },
        advance_on_click: !advance,
        advance_after_time: if advance {
            Some(if cfg.seconds.is_finite() && cfg.seconds != 0.0 { cfg.seconds } else { 0.0 })
        } else {
            None
        },
    }
}

pub(super) fn from_server_transition(config: &Value) -> Transition {
    let kind = config
        .get("transition_type")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("none");
    let duration = number_or_zero(config.get("duration").and_then(Value::as_f64));
    let direction = config
        .get("direction")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("left");
    let easing = config
        .get("easing")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("ease");
    let advance = if config.get("advance_on_click").and_then(Value::as_bool) == Some(false) {
        "time"
    } else {
        "click"
    };
    let seconds = match config.get("advance_after_time").and_then(Value::as_f64) {
        Some(value) if value.is_finite() && value != 0.0 => value,
        _ => 5.0,
    };
    Transition {
        kind: kind.to_string(),
        duration,
        direction: direction.to_string(),
        easing: easing.to_string(),
        advance: advance.to_string(),
        seconds,
    }
}

pub(super) fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(value)) => value.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Some(Value::String(value)) => !value.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
    }
}

pub(super) fn has_deck_animation_data(presentation: &Value) -> bool {
    let slides = presentation.get("slides").and_then(Value::as_array);
    let slides = match slides {
        Some(value) => value,
        None => return false,
    };
    for slide in slides {
        if truthy(slide.get("transition_config")) || truthy(slide.get("transition")) {
            return true;
        }
        if let Some(elements) = slide.get("elements").and_then(Value::as_array) {
            for element in elements {
                if let Some(animations) = element.get("animations").and_then(Value::as_array) {
                    if !animations.is_empty() {
                        return true;
                    }
                }
            }
        }
    }
    false
}

