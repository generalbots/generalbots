//! #4849 — server-side timing validation shared with the WASM planner.

use std::collections::BTreeSet;

use crate::timeline::{
    plan_slide_timeline, TimelineEffectInput, TimelineElement, TimelineInput, MAX_MS,
};
use crate::types::{Animation, Slide};

fn seconds_to_ms(value: f64, duration: bool) -> Result<i64, String> {
    let invalid = if duration { "invalid-duration" } else { "invalid-delay" };
    if !value.is_finite() {
        return Err(invalid.into());
    }
    if duration && value <= 0.0 {
        return Err(invalid.into());
    }
    if !duration && value < 0.0 {
        return Err(invalid.into());
    }
    let ms = (value * 1000.0).round();
    if !ms.is_finite() || ms < 0.0 || ms > MAX_MS as f64 || (duration && ms <= 0.0) {
        return Err(invalid.into());
    }
    Ok(ms as i64)
}

fn timeline_elements(slide: &Slide) -> Result<Vec<TimelineElement>, String> {
    let mut seen = BTreeSet::new();
    let mut elements = Vec::with_capacity(slide.elements.len());
    for (index, element) in slide.elements.iter().enumerate() {
        if element.id.trim().is_empty() {
            return Err("invalid-target".into());
        }
        if !seen.insert(element.id.as_str()) {
            return Err("duplicate-target".into());
        }
        elements.push(TimelineElement {
            id: element.id.clone(),
            shape_id: (index + 2) as u32,
        });
    }
    Ok(elements)
}

/// Validates duplicate element ids and every authored animation on the slide
/// with the same planner rules used by native export and the WASM worker.
pub fn validate_slide_timeline(slide: &Slide) -> Result<(), String> {
    let elements = timeline_elements(slide)?;
    let mut effects = Vec::new();
    for (element_index, element) in slide.elements.iter().enumerate() {
        for (animation_index, animation) in element.animations.iter().enumerate() {
            effects.push(TimelineEffectInput {
                id: format!("fx_{element_index}_{animation_index}"),
                target_id: element.id.clone(),
                effect: animation.animation_type.clone(),
                trigger: animation.trigger.clone(),
                duration_ms: seconds_to_ms(animation.duration, true)?,
                delay_ms: seconds_to_ms(animation.delay, false)?,
            });
        }
    }
    if elements.is_empty() && effects.is_empty() {
        return Ok(());
    }
    plan_slide_timeline(&TimelineInput { elements, effects }).map(|_| ())
}

pub fn validate_slides(slides: &[Slide]) -> Result<(), String> {
    for slide in slides {
        validate_slide_timeline(slide)?;
    }
    Ok(())
}

pub fn validate_animation(
    slide: &Slide,
    request_element: &str,
    animation: &Animation,
) -> Result<(), String> {
    let elements = timeline_elements(slide)?;
    let effect = TimelineEffectInput {
        id: "fx_0_0".to_string(),
        target_id: request_element.to_string(),
        effect: animation.animation_type.clone(),
        trigger: animation.trigger.clone(),
        duration_ms: seconds_to_ms(animation.duration, true)?,
        delay_ms: seconds_to_ms(animation.delay, false)?,
    };
    plan_slide_timeline(&TimelineInput {
        elements,
        effects: vec![effect],
    })
    .map(|_| ())
}

/// Strictly parses the `set_animations` payload. Invalid entries refuse the
/// whole request instead of being silently dropped or clamped.
pub fn parse_animations_payload(
    items: &[serde_json::Value],
    slide: &Slide,
    request_element: &str,
) -> Result<Vec<Animation>, String> {
    let elements = timeline_elements(slide)?;
    let known: BTreeSet<&str> = elements.iter().map(|element| element.id.as_str()).collect();
    if !known.contains(request_element) {
        return Err("missing-target".into());
    }
    let mut animations = Vec::with_capacity(items.len());
    let mut effects = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let object = item.as_object().ok_or("malformed-encoding")?;
        let animation_type = object
            .get("animation_type")
            .and_then(|value| value.as_str())
            .unwrap_or("fade")
            .to_string();
        let trigger = object
            .get("trigger")
            .and_then(|value| value.as_str())
            .unwrap_or("on_click")
            .to_string();
        let duration = object
            .get("duration")
            .and_then(|value| value.as_f64())
            .ok_or("invalid-duration")?;
        let delay = object
            .get("delay")
            .and_then(|value| value.as_f64())
            .ok_or("invalid-delay")?;
        let target = match object.get("target_id").or_else(|| object.get("element_id")) {
            Some(value) => value.as_str().map(str::trim).unwrap_or(""),
            None => request_element,
        };
        if target.is_empty() || !known.contains(target) {
            return Err("missing-target".into());
        }
        if target != request_element {
            return Err("target-mismatch".into());
        }
        let duration_ms = seconds_to_ms(duration, true)?;
        let delay_ms = seconds_to_ms(delay, false)?;
        effects.push(TimelineEffectInput {
            id: format!("fx_{index}"),
            target_id: target.to_string(),
            effect: animation_type.clone(),
            trigger: trigger.clone(),
            duration_ms,
            delay_ms,
        });
        animations.push(Animation {
            animation_type,
            trigger,
            duration,
            delay,
            direction: object
                .get("direction")
                .and_then(|value| value.as_str())
                .map(str::to_string),
        });
    }
    plan_slide_timeline(&TimelineInput { elements, effects }).map(|_| animations)
}
