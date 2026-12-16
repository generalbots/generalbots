//! Slide timing/transition dependency scan (#4260).
//!
//! Ordinary text edits splice only `<a:t>` runs, so the timing tree stays byte
//! identical. Structural edits can remove targets, split paragraph ranges or
//! introduce ids that collide with animation references; this scan records the
//! dependencies so planning refuses those edits before anything is written.

use std::collections::{BTreeMap, BTreeSet};

use super::xml::{attr_unprefixed, element_matches, Document};
use super::DRAWING_NS;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimingInfo {
    /// Every shape id referenced by `p:spTgt`, `p:bldP` or `p:bldGraphic`.
    pub targets: BTreeSet<u32>,
    /// Paragraph ranges (`st`,`end`) on animated shapes.
    pub paragraph_ranges: BTreeMap<u32, Vec<(u32, u32)>>,
    /// Build entries (`p:bldP`, `p:bldGraphic`).
    pub builds: BTreeSet<u32>,
    /// Shape ids that carry a timing target with a paragraph range or build.
    pub paragraph_animated: BTreeSet<u32>,
}

impl TimingInfo {
    pub fn is_animated(&self, shape_id: u32) -> bool {
        self.targets.contains(&shape_id) || self.builds.contains(&shape_id)
    }

    pub fn paragraph_edit_forbidden(&self, shape_id: u32) -> bool {
        self.paragraph_animated.contains(&shape_id)
            || self.paragraph_ranges.contains_key(&shape_id)
    }
}

/// Reads timing references, build targets and paragraph ranges from one slide.
/// The scanner is tolerant of namespace aliases and whitespace and never
/// changes the XML.
pub fn scan_timing(xml: &str) -> TimingInfo {
    let Ok(document) = Document::parse(xml) else {
        return TimingInfo::default();
    };
    let mut info = TimingInfo::default();
    for element in &document.elements {
        match element.local.as_str() {
            "spTgt" => {
                if let Some(spid) = shape_id_attr(element) {
                    info.targets.insert(spid);
                    let index = document
                        .elements
                        .iter()
                        .position(|candidate| std::ptr::eq(candidate, element));
                    if let Some(index) = index {
                        let ranges: Vec<(u32, u32)> = document
                            .descendants(index)
                            .into_iter()
                            .filter(|(_, child)| child.local == "pRg")
                            .filter_map(|(_, child)| paragraph_range(child))
                            .collect();
                        if !ranges.is_empty() {
                            info.paragraph_animated.insert(spid);
                            info.paragraph_ranges.entry(spid).or_default().extend(ranges);
                        }
                    }
                }
            }
            "bldP" | "bldGraphic" => {
                if let Some(spid) = shape_id_attr(element) {
                    info.targets.insert(spid);
                    info.builds.insert(spid);
                    if element.local == "bldP"
                        && attr_unprefixed(element, "build").is_some_and(|build| build == "p")
                    {
                        info.paragraph_animated.insert(spid);
                    }
                }
            }
            _ => {}
        }
    }
    info
}

fn shape_id_attr(element: &super::xml::Element) -> Option<u32> {
    attr_unprefixed(element, "spid")
        .or_else(|| super::xml::attr_any_local(element, "spid"))?
        .trim()
        .parse::<u32>()
        .ok()
}

fn paragraph_range(element: &super::xml::Element) -> Option<(u32, u32)> {
    let start = attr_unprefixed(element, "st")?.trim().parse::<u32>().ok()?;
    let end = attr_unprefixed(element, "end")?
        .trim()
        .parse::<u32>()
        .ok()?;
    (start <= end).then_some((start, end))
}

/// Shape ids in document order (`p:sp` only, matching `scan_shapes`).
pub fn scan_shape_ids(xml: &str) -> Vec<Option<u32>> {
    let Ok(document) = Document::parse(xml) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for element in &document.elements {
        if !is_shape_element(element) {
            continue;
        }
        let index = document
            .elements
            .iter()
            .position(|candidate| std::ptr::eq(candidate, element));
        let Some(index) = index else {
            ids.push(None);
            continue;
        };
        let id = document
            .descendants(index)
            .into_iter()
            .find(|(_, child)| child.local == "cNvPr")
            .and_then(|(_, child)| attr_unprefixed(child, "id"))
            .and_then(|value| value.trim().parse::<u32>().ok());
        ids.push(id);
    }
    ids
}

fn is_shape_element(element: &super::xml::Element) -> bool {
    element_matches(element, "sp", super::PRESENTATION_NS)
}

/// Counts `p:graphicFrame` elements that are not native tables. Charts,
/// diagrams and embedded objects are preserved as package content; the model
/// may represent some of them as read-only placeholders.
pub fn count_non_table_graphic_frames(xml: &str) -> usize {
    let Ok(document) = Document::parse(xml) else {
        return 0;
    };
    let mut count = 0usize;
    for (index, element) in document.elements.iter().enumerate() {
        if !element_matches(element, "graphicFrame", super::PRESENTATION_NS) {
            continue;
        }
        let is_table = document
            .descendants(index)
            .into_iter()
            .any(|(_, child)| element_matches(child, "tbl", DRAWING_NS));
        if !is_table {
            count += 1;
        }
    }
    count
}
