//! #4849 — native PPTX transition and ordered effect timing export.
//!
//! Rebuilt slides (and freshly added slide parts) write the deck's
//! `TransitionConfig` as `<p:transition>` and each element's authored
//! `Animation` list as an ordered `<p:timing>` tree. Shapes keep their
//! deterministic export ids (`element_index + 2`) so every effect targets the
//! exact shape that carries it. Hostile durations/delays are finite and
//! bounded; unsupported effect/transition kinds are omitted instead of
//! emitting malformed XML.

use crate::types::{Animation, Slide, SlideTransition, TransitionConfig};

const MAX_MS: u64 = 86_400_000;
const P14_NAMESPACE: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";

pub(super) fn transition_xml(slide: &Slide) -> String {
    if let Some(config) = &slide.transition_config {
        return config_transition_xml(config);
    }
    match &slide.transition {
        Some(transition) => legacy_transition_xml(transition),
        None => String::new(),
    }
}

fn config_transition_xml(config: &TransitionConfig) -> String {
    let kind = normalize_kind(&config.transition_type);
    if kind.is_empty() || kind == "none" {
        return String::new();
    }
    let Some(effect) = transition_effect(&kind, config.direction.as_deref()) else {
        return String::new();
    };
    let advance_after = config
        .advance_after_time
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|seconds| clamp_ms((seconds * 1000.0).round()))
        .filter(|value| *value > 0);
    build_transition(
        &effect,
        ms_from_raw(config.duration),
        Some(config.advance_on_click),
        advance_after,
    )
}

fn legacy_transition_xml(transition: &SlideTransition) -> String {
    let kind = normalize_kind(&transition.transition_type);
    if kind.is_empty() || kind == "none" {
        return String::new();
    }
    let Some(effect) = transition_effect(&kind, transition.direction.as_deref()) else {
        return String::new();
    };
    build_transition(&effect, ms_from_raw(transition.duration), Some(true), None)
}

fn build_transition(
    effect: &str,
    duration_ms: Option<u64>,
    advance_on_click: Option<bool>,
    advance_after_ms: Option<u64>,
) -> String {
    let mut namespaces = String::new();
    let mut attributes = String::new();
    if let Some(ms) = duration_ms.filter(|value| *value > 0) {
        let speed = speed_for(ms);
        namespaces.push_str(&format!(" xmlns:p14=\"{P14_NAMESPACE}\""));
        attributes.push_str(&format!(" spd=\"{speed}\" p14:dur=\"{ms}\""));
    }
    if let Some(click) = advance_on_click {
        let value = if click { 1 } else { 0 };
        attributes.push_str(&format!(" advClick=\"{value}\""));
    }
    if let Some(ms) = advance_after_ms.filter(|value| *value > 0) {
        attributes.push_str(&format!(" advTm=\"{ms}\""));
    }
    format!("<p:transition{namespaces}{attributes}>{effect}</p:transition>")
}

fn transition_effect(kind: &str, direction: Option<&str>) -> Option<String> {
    match kind {
        "fade" => Some(format!("<p:fade{}/>", fade_direction(direction))),
        "wipe" => Some(format!("<p:wipe{}/>", side_direction(direction))),
        "push" => Some(format!("<p:push{}/>", side_direction(direction))),
        "cover" => Some(format!("<p:cover{}/>", side_direction(direction))),
        "dissolve" => Some("<p:dissolve/>".to_string()),
        "cut" => Some("<p:cut/>".to_string()),
        "zoom" => Some("<p:zoom/>".to_string()),
        _ => None,
    }
}

fn side_direction(direction: Option<&str>) -> String {
    let value = direction
        .map(|raw| raw.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let short = match value.as_str() {
        "l" | "left" => "l",
        "r" | "right" => "r",
        "u" | "up" => "u",
        "d" | "down" => "d",
        _ => return String::new(),
    };
    format!(" dir=\"{short}\"")
}

fn fade_direction(direction: Option<&str>) -> String {
    let value = direction
        .map(|raw| raw.trim().to_ascii_lowercase())
        .unwrap_or_default();
    match value.as_str() {
        "in" => " dir=\"in\"".to_string(),
        "out" => " dir=\"out\"".to_string(),
        _ => String::new(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Click,
    With,
    After,
}

struct EffectSpec {
    shape_id: u32,
    filter: &'static str,
    transition: &'static str,
    preset_id: u32,
    preset_class: &'static str,
    trigger: Trigger,
    duration_ms: u64,
    delay_ms: u64,
}

pub(super) fn timing_xml(entries: &[(u32, &Animation)]) -> String {
    let specs: Vec<EffectSpec> = entries
        .iter()
        .filter_map(|(shape_id, animation)| effect_spec(*shape_id, animation))
        .collect();
    if specs.is_empty() {
        return String::new();
    }

    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, spec) in specs.iter().enumerate() {
        match spec.trigger {
            Trigger::Click => groups.push(vec![index]),
            Trigger::With | Trigger::After => match groups.last_mut() {
                Some(group) => group.push(index),
                None => groups.push(vec![index]),
            },
        }
    }

    let mut next_id = 3u32;
    let mut groups_xml = String::new();
    for group in &groups {
        let outer_id = allocate_id(&mut next_id);
        let inner_id = allocate_id(&mut next_id);
        let mut effects_xml = String::new();
        for (position, effect_index) in group.iter().enumerate() {
            let spec = &specs[*effect_index];
            let node_id = allocate_id(&mut next_id);
            let anim_id = allocate_id(&mut next_id);
            let node_type = if position == 0 {
                "clickEffect"
            } else if spec.trigger == Trigger::After {
                "afterEffect"
            } else {
                "withEffect"
            };
            effects_xml.push_str(&format!(
                "<p:par><p:cTn id=\"{node_id}\" presetID=\"{preset_id}\" presetClass=\"{preset_class}\" presetSubtype=\"0\" fill=\"hold\" nodeType=\"{node_type}\"><p:stCondLst><p:cond delay=\"{delay}\"/></p:stCondLst><p:childTnLst><p:animEffect transition=\"{transition}\" filter=\"{filter}\"><p:cBhvr><p:cTn id=\"{anim_id}\" dur=\"{duration}\"/><p:tgtEl><p:spTgt spid=\"{shape_id}\"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par>",
                preset_id = spec.preset_id,
                preset_class = spec.preset_class,
                delay = spec.delay_ms,
                transition = spec.transition,
                filter = spec.filter,
                duration = spec.duration_ms,
                shape_id = spec.shape_id,
            ));
        }
        groups_xml.push_str(&format!(
            "<p:par><p:cTn id=\"{outer_id}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"indefinite\"/></p:stCondLst><p:childTnLst><p:par><p:cTn id=\"{inner_id}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"0\"/></p:stCondLst><p:childTnLst>{effects_xml}</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>"
        ));
    }

    let mut build_shapes = Vec::new();
    for spec in &specs {
        if !build_shapes.contains(&spec.shape_id) {
            build_shapes.push(spec.shape_id);
        }
    }
    let build_xml = if build_shapes.is_empty() {
        String::new()
    } else {
        let items: String = build_shapes
            .iter()
            .enumerate()
            .map(|(index, shape_id)| {
                format!("<p:bldP spid=\"{shape_id}\" grpId=\"{index}\" build=\"whole\"/>")
            })
            .collect();
        format!("<p:bldLst>{items}</p:bldLst>")
    };
    format!(
        "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><p:childTnLst><p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><p:childTnLst>{groups_xml}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt=\"onPrev\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt=\"onNext\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst>{build_xml}</p:timing>"
    )
}

fn effect_spec(shape_id: u32, animation: &Animation) -> Option<EffectSpec> {
    let kind = normalize_kind(&animation.animation_type);
    if kind.is_empty() {
        return None;
    }
    let (base, exit) = if let Some(stripped) = kind.strip_suffix("-out") {
        (stripped, true)
    } else if let Some(stripped) = kind.strip_suffix("-exit") {
        (stripped, true)
    } else if let Some(stripped) = kind.strip_suffix("-in") {
        (stripped, false)
    } else {
        (kind.as_str(), false)
    };
    let (filter, preset_id) = match base {
        "fade" => ("fade", 10),
        "wipe" => ("wipe", 22),
        "zoom" => ("zoom", 53),
        "fly" => ("slide", 2),
        "appear" => ("fade", 1),
        _ => return None,
    };
    let preset_class = if exit { "exit" } else { "entr" };
    let transition = if exit { "out" } else { "in" };
    Some(EffectSpec {
        shape_id,
        filter,
        transition,
        preset_id,
        preset_class,
        trigger: trigger_of(&animation.trigger),
        duration_ms: seconds_to_ms(animation.duration).max(1),
        delay_ms: seconds_to_ms(animation.delay),
    })
}

fn trigger_of(value: &str) -> Trigger {
    let normalized = value.trim().to_ascii_lowercase().replace('-', "_");
    match normalized.as_str() {
        "with" | "with_previous" => Trigger::With,
        "after" | "after_previous" => Trigger::After,
        _ => Trigger::Click,
    }
}

fn normalize_kind(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| match character {
            '_' | ' ' => '-',
            other => other,
        })
        .collect()
}

fn ms_from_raw(value: f64) -> Option<u64> {
    if value.is_finite() && value > 0.0 {
        Some(clamp_ms(value.round()))
    } else {
        None
    }
}

fn seconds_to_ms(value: f64) -> u64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    clamp_ms((value * 1000.0).round())
}

fn clamp_ms(value: f64) -> u64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    if value >= MAX_MS as f64 {
        MAX_MS
    } else {
        value as u64
    }
}

fn speed_for(duration_ms: u64) -> &'static str {
    if duration_ms <= 500 {
        "fast"
    } else if duration_ms <= 1000 {
        "med"
    } else {
        "slow"
    }
}

fn allocate_id(next_id: &mut u32) -> u32 {
    let id = *next_id;
    *next_id = (*next_id).saturating_add(1);
    id
}
