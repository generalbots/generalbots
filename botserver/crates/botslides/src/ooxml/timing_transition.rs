//! Transition element scanning for timing fingerprints (#4260).

use super::timing::TimingInfo;
use super::timing_model::TransitionInfo;
use super::xml::{attr_any_local, attr_unprefixed, Document, Element};

pub(super) fn scan_transition(
    document: &Document,
    index: usize,
    element: &Element,
    info: &mut TimingInfo,
) {
    let mut attributes = std::collections::BTreeMap::new();
    for attr in &element.attrs {
        attributes.insert(attr.qname(), attr.value.clone());
    }
    let duration_ms = attr_unprefixed(element, "advTm")
        .or_else(|| attr_any_local(element, "advTm"))
        .or_else(|| attr_any_local(element, "dur"))
        .and_then(|value| value.trim().parse::<u64>().ok());
    let speed = attr_unprefixed(element, "spd")
        .or_else(|| attr_any_local(element, "spd"))
        .map(str::to_string);
    let advance_on_click = attr_unprefixed(element, "advClick")
        .or_else(|| attr_any_local(element, "advClick"))
        .and_then(parse_bool);
    let effect_child = document.children(index).find(|(_, child)| {
        child.local != "sndAc" && child.local != "extLst" && !child.local.is_empty()
    });
    let effect = effect_child.map(|(_, child)| child.local.clone());
    let direction = effect_child
        .and_then(|(_, child)| {
            attr_unprefixed(child, "dir").or_else(|| attr_any_local(child, "dir"))
        })
        .map(str::to_string);
    info.transitions.push(TransitionInfo {
        duration_ms,
        speed,
        advance_on_click,
        effect,
        direction,
        attributes,
    });
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}
