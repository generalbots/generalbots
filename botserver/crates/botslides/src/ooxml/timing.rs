//! Slide timing/build/connector dependency and transition scan (#4260).
//!
//! Ordinary text edits splice only `<a:t>` runs, so the timing, transition and
//! extension XML stays byte identical. Structural edits can remove targets,
//! split paragraph ranges, detach triggers/connectors or introduce ids that
//! collide with animation references; this scan resolves every dependency at
//! slide scope so planning refuses those edits before anything is written.
//! Shape ids are scoped per slide: the same id on different slides is legal.

use super::timing_index::{build_shape_index, first_cnvpr_id, owning_shape, parse_u32_attr};
use super::xml::{attr_any_local, attr_unprefixed, Document, Element};

pub(crate) use super::timing_index::count_non_table_graphic_frames;
use super::timing_model::{
    BuildEntry, ConnectorLink, DependencySummary, EffectTarget, TransitionInfo, TriggerInfo,
};
pub(crate) use super::timing_model::TimingInfo;

impl TimingInfo {
    pub fn is_animated(&self, shape_id: u32) -> bool {
        self.targets.contains(&shape_id) || self.builds.contains(&shape_id)
    }

    pub fn paragraph_edit_forbidden(&self, shape_id: u32) -> bool {
        self.paragraph_animated.contains(&shape_id)
            || self.paragraph_ranges.contains_key(&shape_id)
    }

    /// Shape ids that a fresh nonvisual id must not reuse, including dangling
    /// references so a new object can never inherit an old effect.
    pub fn referenced_shape_ids(&self) -> std::collections::BTreeSet<u32> {
        let mut ids = self.targets.clone();
        ids.extend(self.builds.iter().copied());
        ids.extend(self.connector_targets.iter().copied());
        ids.extend(self.trigger_targets.iter().copied());
        ids.extend(self.paragraph_ranges.keys().copied());
        ids
    }

    pub fn highest_shape_id(&self) -> Option<u32> {
        self.shape_index
            .keys()
            .copied()
            .chain(self.referenced_shape_ids())
            .max()
    }

    /// Resolves identity and every dependency edge that names `shape_id`.
    /// Reads the full index so callers can report exactly what a destructive
    /// edit would detach instead of guessing from sibling position.
    pub fn dependency_summary(&self, shape_id: u32) -> DependencySummary<'_> {
        let indexed = self.shape_index.get(&shape_id);
        let effect_referenced = self.effect_targets.iter().any(|target| {
            target.shape_id == shape_id
                && (target.timing_node.is_some() || !target.paragraph_ranges.is_empty())
        });
        let connector_referenced = self
            .connectors
            .iter()
            .any(|link| link.target_id == shape_id && link.connector_id.is_some() && !link.endpoint.is_empty());
        let trigger_referenced = self
            .triggers
            .iter()
            .any(|trigger| trigger.shape_id == Some(shape_id));
        let trigger_count = self.triggers.len().max(
            self.triggers
                .iter()
                .filter(|trigger| {
                    trigger.shape_id.is_some()
                        || trigger.event.is_some()
                        || trigger.delay.is_some()
                        || trigger.referenced_node.is_some()
                        || trigger.timing_node.is_some()
                })
                .count(),
        );
        let node_referenced = self
            .timing_node_targets
            .iter()
            .any(|(node, shapes)| shapes.contains(&shape_id) && self.timing_nodes.contains(node));
        let timing_node_link_count = self
            .timing_node_refs
            .values()
            .map(std::collections::BTreeSet::len)
            .sum();
        let build_order = self
            .build_order
            .iter()
            .find(|entry| {
                entry.shape_id == shape_id
                    && !entry.kind.is_empty()
                    && (entry.group_id.is_some() || entry.build.is_some())
            })
            .or_else(|| {
                self.build_order
                    .iter()
                    .find(|entry| entry.shape_id == shape_id)
            })
            .map(|entry| entry.order);
        let indexed_referenced = indexed.is_some_and(|entry| {
            entry.parent_groups.iter().any(|group| {
                self.targets.contains(group)
                    || self.builds.contains(group)
                    || self.connector_targets.contains(group)
                    || self.trigger_targets.contains(group)
            }) || entry.object_type == "grpSp"
                && self
                    .shape_index
                    .values()
                    .any(|child| child.parent_groups.contains(&shape_id))
        });
        let transition_count = self.transitions.len().max(
            self.transitions
                .iter()
                .filter(|transition| {
                    transition.duration_ms.is_some()
                        || transition.speed.is_some()
                        || transition.advance_on_click.is_some()
                        || transition.effect.is_some()
                        || transition.direction.is_some()
                        || !transition.attributes.is_empty()
                })
                .count(),
        );
        let referenced = self.is_animated(shape_id)
            || self.connector_targets.contains(&shape_id)
            || self.trigger_targets.contains(&shape_id)
            || self.paragraph_ranges.contains_key(&shape_id)
            || effect_referenced
            || connector_referenced
            || trigger_referenced
            || node_referenced
            || indexed_referenced;
        DependencySummary {
            referenced,
            object_type: indexed.map(|entry| entry.object_type.as_str()),
            parent_groups: indexed
                .map(|entry| entry.parent_groups.as_slice())
                .unwrap_or(&[]),
            content_signature: indexed.map(|entry| entry.content_signature.as_str()),
            stacking_order: indexed.map(|entry| entry.stacking_order),
            build_order,
            transition_count,
            trigger_count,
            timing_node_link_count,
        }
    }
}

/// Reads the slide's shape index, timing/build/connector dependencies and
/// transitions. Tolerant of namespace aliases and whitespace; never mutates XML.
pub fn scan_timing(xml: &str) -> TimingInfo {
    let Ok(document) = Document::parse(xml) else {
        return TimingInfo::default();
    };
    let mut info = TimingInfo::default();
    info.shape_index = build_shape_index(&document, xml);
    for (index, element) in document.elements.iter().enumerate() {
        match element.local.as_str() {
            "cTn" => scan_timing_node(&document, index, element, &mut info),
            "spTgt" => scan_shape_target(&document, index, element, &mut info),
            "bldP" | "bldGraphic" | "bldDgm" | "bldChart" | "bldOleChart" => {
                scan_build(element, &mut info);
            }
            "stCxn" | "endCxn" => scan_connector(&document, index, element, &mut info),
            "cond" => scan_condition(&document, index, element, &mut info),
            "tn" => {
                let Some(referenced) = parse_u32_attr(element, "val") else {
                    continue;
                };
                if let Some(owner) = ancestor_attr_id(&document, index, "cTn") {
                    info.timing_node_refs
                        .entry(owner)
                        .or_default()
                        .insert(referenced);
                }
            }
            "transition" => scan_transition(&document, index, element, &mut info),
            _ => {}
        }
    }
    for ranges in info.paragraph_ranges.values_mut() {
        ranges.sort_unstable();
        ranges.dedup();
    }
    info
}

fn scan_timing_node(
    document: &Document,
    index: usize,
    element: &Element,
    info: &mut TimingInfo,
) {
    let Some(id) = parse_u32_attr(element, "id") else {
        return;
    };
    info.timing_nodes.insert(id);
    let mut shapes: std::collections::BTreeSet<u32> = document
        .descendants(index)
        .into_iter()
        .filter(|(_, child)| child.local == "spTgt")
        .filter_map(|(_, child)| shape_id_attr(child))
        .collect();
    // A behaviour node (`p:cBhvr`, e.g. under `p:animEffect`) carries its own
    // `p:cTn` alongside `p:tgtEl`; a self-closing cTn has no descendant targets,
    // so include the sibling target elements of that behaviour.
    if let Some(parent_index) = element.parent {
        if let Some(parent) = document.element(parent_index) {
            if parent.local == "cBhvr" {
                shapes.extend(
                    document
                        .descendants(parent_index)
                        .into_iter()
                        .filter(|(_, child)| child.local == "spTgt")
                        .filter_map(|(_, child)| shape_id_attr(child)),
                );
            }
        }
    }
    if !shapes.is_empty() {
        info.timing_node_targets.insert(id, shapes);
    }
}

fn scan_shape_target(
    document: &Document,
    index: usize,
    element: &Element,
    info: &mut TimingInfo,
) {
    let Some(spid) = shape_id_attr(element) else {
        return;
    };
    info.targets.insert(spid);
    if has_ancestor(document, index, "cond") {
        info.trigger_targets.insert(spid);
    }
    let ranges: Vec<(u32, u32)> = document
        .descendants(index)
        .into_iter()
        .filter(|(_, child)| child.local == "pRg")
        .filter_map(|(_, child)| paragraph_range(child))
        .collect();
    if !ranges.is_empty() {
        info.paragraph_animated.insert(spid);
        info.paragraph_ranges
            .entry(spid)
            .or_default()
            .extend(ranges.iter().copied());
    }
    info.effect_targets.push(EffectTarget {
        shape_id: spid,
        timing_node: owning_timing_node(document, index),
        paragraph_ranges: ranges,
    });
}

fn scan_build(element: &Element, info: &mut TimingInfo) {
    let Some(spid) = shape_id_attr(element) else {
        return;
    };
    info.targets.insert(spid);
    info.builds.insert(spid);
    let build = attr_unprefixed(element, "build")
        .or_else(|| attr_any_local(element, "build"))
        .map(str::to_string);
    if element.local == "bldP" && build.as_deref() == Some("p") {
        info.paragraph_animated.insert(spid);
    }
    info.build_order.push(BuildEntry {
        shape_id: spid,
        group_id: parse_u32_attr(element, "grpId"),
        kind: element.local.clone(),
        build,
        order: info.build_order.len(),
    });
}

fn scan_connector(
    document: &Document,
    index: usize,
    element: &Element,
    info: &mut TimingInfo,
) {
    let Some(target_id) = parse_u32_attr(element, "id") else {
        return;
    };
    info.connector_targets.insert(target_id);
    let connector_id =
        owning_shape(document, index).and_then(|(owner_index, _)| first_cnvpr_id(document, owner_index));
    info.connectors.push(ConnectorLink {
        connector_id,
        endpoint: element.local.clone(),
        target_id,
    });
}

fn scan_condition(
    document: &Document,
    index: usize,
    element: &Element,
    info: &mut TimingInfo,
) {
    let event = attr_unprefixed(element, "evt")
        .or_else(|| attr_any_local(element, "evt"))
        .map(str::to_string);
    let delay = attr_unprefixed(element, "delay")
        .or_else(|| attr_any_local(element, "delay"))
        .map(str::to_string);
    let shape_id = document
        .descendants(index)
        .into_iter()
        .filter(|(_, child)| child.local == "spTgt")
        .find_map(|(_, child)| shape_id_attr(child));
    let referenced_node = document
        .descendants(index)
        .into_iter()
        .filter(|(_, child)| child.local == "tn")
        .find_map(|(_, child)| parse_u32_attr(child, "val"));
    if let Some(shape) = shape_id {
        info.trigger_targets.insert(shape);
    }
    if event.is_none() && delay.is_none() && shape_id.is_none() && referenced_node.is_none() {
        return;
    }
    info.triggers.push(TriggerInfo {
        timing_node: ancestor_attr_id(document, index, "cTn"),
        event,
        delay,
        shape_id,
        referenced_node,
    });
}

fn scan_transition(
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

fn shape_id_attr(element: &Element) -> Option<u32> {
    parse_u32_attr(element, "spid")
}

fn paragraph_range(element: &Element) -> Option<(u32, u32)> {
    let start = parse_u32_attr(element, "st")?;
    let end = parse_u32_attr(element, "end")?;
    (start <= end).then_some((start, end))
}

fn ancestor_attr_id(document: &Document, from: usize, local: &str) -> Option<u32> {
    let mut cursor = document.elements.get(from)?.parent;
    while let Some(index) = cursor {
        let element = document.elements.get(index)?;
        if element.local == local {
            if let Some(id) = parse_u32_attr(element, "id") {
                return Some(id);
            }
        }
        cursor = element.parent;
    }
    None
}

/// The timing node an effect target belongs to. A `p:cBhvr` carries its own
/// `p:cTn` next to `p:tgtEl`, so prefer that behaviour node over an enclosing
/// container `p:cTn`; conditions without a behaviour fall back to the nearest
/// enclosing timing node.
fn owning_timing_node(document: &Document, from: usize) -> Option<u32> {
    let mut cursor = document.element(from)?.parent;
    while let Some(index) = cursor {
        let element = document.element(index)?;
        if element.local == "cBhvr" {
            if let Some(id) = document
                .children(index)
                .filter(|(_, child)| child.local == "cTn")
                .find_map(|(_, child)| parse_u32_attr(child, "id"))
            {
                return Some(id);
            }
        }
        if element.local == "cTn" {
            if let Some(id) = parse_u32_attr(element, "id") {
                return Some(id);
            }
        }
        cursor = element.parent;
    }
    None
}

fn has_ancestor(document: &Document, from: usize, local: &str) -> bool {
    let mut cursor = document
        .elements
        .get(from)
        .and_then(|element| element.parent);
    while let Some(index) = cursor {
        let Some(element) = document.elements.get(index) else {
            return false;
        };
        if element.local == local {
            return true;
        }
        cursor = element.parent;
    }
    false
}

#[cfg(test)]
#[path = "timing_tests.rs"]
mod timing_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_timing_reads_slide_scoped_targets_builds_ranges_and_transitions() {
        let xml = concat!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
            "<p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"Label\"/>",
            "<p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/>",
            "<a:ext cx=\"12700\" cy=\"12700\"/></a:xfrm></p:spPr>",
            "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Alpha</a:t></a:r></a:p></p:txBody></p:sp>",
            "</p:spTree></p:cSld><p:transition spd=\"slow\" advTm=\"5000\"><p:fade dir=\"out\"/></p:transition>",
            "<p:timing><p:tnLst><p:par><p:cTn id=\"1\"><p:childTnLst>",
            "<p:animEffect><p:cBhvr><p:cTn id=\"2\" dur=\"500\"/><p:tgtEl><p:spTgt spid=\"5\">",
            "<p:txEl><p:pRg st=\"1\" end=\"1\"/></p:txEl></p:spTgt></p:tgtEl></p:cBhvr></p:animEffect>",
            "<p:cond evt=\"onClick\" delay=\"50\"><p:tn val=\"2\"/></p:cond>",
            "</p:childTnLst></p:cTn></p:par></p:tnLst><p:bldLst><p:bldP spid=\"5\" grpId=\"0\" build=\"p\"/></p:bldLst></p:timing></p:sld>"
        );
        let info = scan_timing(xml);
        assert_eq!(info.shape_index.get(&5).map(|entry| entry.object_type.as_str()), Some("sp"));
        assert_eq!(info.targets.iter().copied().collect::<Vec<u32>>(), vec![5u32]);
        assert_eq!(info.paragraph_ranges.get(&5), Some(&vec![(1u32, 1u32)]));
        assert_eq!(info.build_order.len(), 1);
        assert_eq!(
            info.timing_node_refs.get(&1).map(|refs| refs.iter().copied().collect::<Vec<u32>>()),
            Some(vec![2u32])
        );
        assert!(info.paragraph_edit_forbidden(5));
        assert_eq!(info.transitions.len(), 1);
        assert_eq!(info.transitions[0].duration_ms, Some(5000));
        assert_eq!(info.transitions[0].effect.as_deref(), Some("fade"));
        let summary = info.dependency_summary(5);
        assert!(summary.referenced);
        assert_eq!(summary.build_order, Some(0));
        assert_eq!(summary.transition_count, 1);
    }
}
