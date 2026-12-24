//! Content fingerprints used to prove slide identity when no stable source id
//! matched (#4259).
//!
//! The source package and the editor model describe the same attributes with
//! different Rust shapes (EMU vs pixels, `ShapeFormat` vs `TextFormat`). Both
//! sides are normalised into one token list here so the fingerprint is a real
//! proof of identical content, never a format that can only match itself.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ooxml::package::{part_names, read_part_bytes};
use crate::ooxml::xml::{element_matches, Document, PRESENTATION_NS};

use super::graph_parts::{relationships, target_label, Relationship};

#[path = "fingerprint_signature.rs"]
mod signature;
pub(super) use signature::{model_signature, source_signature};

/// A reference fingerprint failure: the package no longer points at the same
/// layout ancestry, theme, timing target, transition, chart or media object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReferenceFailure {
    pub slide_part: String,
    pub kind: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SlideReferences {
    slide_part: String,
    /// Required relationship edges per owner part: `(rId, type, target, kind)`.
    edges: BTreeMap<String, BTreeSet<(String, String, String, &'static str)>>,
    /// Raw `p:timing` / `p:transition` blocks in document order.
    blocks: Vec<(&'static str, String)>,
    /// Shape ids referenced by animation timing.
    targets: BTreeSet<u32>,
    /// Referenced layout/master/theme/media parts, byte for byte.
    parts: BTreeMap<String, Vec<u8>>,
}

/// Independent per-slide fingerprints for layout ancestry, theme, timing,
/// transitions, chart links and embedded media (#4697). Capture before a patch
/// and verify after it; any changed reference refuses the save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ReferenceFingerprints {
    slides: Vec<SlideReferences>,
}

impl ReferenceFingerprints {
    pub(super) fn capture(
        package: &[u8],
        slide_parts: &[String],
    ) -> Result<Self, ReferenceFailure> {
        let names: BTreeSet<String> = part_names(package)
            .map_err(|error| reference_failure("", "reference", format!("could not list parts: {error}")))?
            .into_iter()
            .collect();
        let mut slides = Vec::new();
        for slide_part in slide_parts {
            let bytes = read_part_bytes(package, slide_part)
                .map_err(|error| reference_failure(slide_part, "reference", format!("could not read slide: {error}")))?
                .ok_or_else(|| reference_failure(slide_part, "reference", "slide part is missing"))?;
            let xml = String::from_utf8_lossy(&bytes).into_owned();
            let document = Document::parse(&xml).map_err(|error| {
                reference_failure(slide_part, "reference", format!("slide XML: {error}"))
            })?;
            let timing = crate::ooxml::timing::scan_timing(&xml);
            let targets = timing.referenced_shape_ids();
            let shape_ids: BTreeSet<u32> = timing.shape_index.keys().copied().collect();
            if let Some(missing) = targets.iter().find(|id| !shape_ids.contains(*id)) {
                return Err(reference_failure(
                    slide_part,
                    "timing",
                    format!("animation target shape {missing} is missing from the slide"),
                ));
            }
            let mut blocks = Vec::new();
            for kind in ["timing", "transition"] {
                if let Some(element) = document
                    .elements
                    .iter()
                    .find(|element| element.local == kind && element_matches(element, kind, PRESENTATION_NS))
                {
                    let raw = xml
                        .get(element.start..element.end)
                        .unwrap_or_default()
                        .to_string();
                    blocks.push((kind, raw));
                }
            }

            let mut edges: BTreeMap<String, BTreeSet<(String, String, String, &'static str)>> =
                BTreeMap::new();
            let mut parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let mut queue: VecDeque<String> = VecDeque::new();
            let mut visited: BTreeSet<String> = BTreeSet::new();
            queue.push_back(slide_part.clone());
            while let Some(owner) = queue.pop_front() {
                if !visited.insert(owner.clone()) {
                    continue;
                }
                let rels = relationships(package, &owner).map_err(|failure| {
                    reference_failure(slide_part, "reference", format!("{failure:?}"))
                })?;
                let mut owner_edges = BTreeSet::new();
                for rel in rels.values() {
                    let Some(kind) = reference_kind(rel) else {
                        continue;
                    };
                    owner_edges.insert((
                        rel.id.clone(),
                        rel.rel_type.clone(),
                        target_label(rel),
                        kind,
                    ));
                    if rel.external {
                        continue;
                    }
                    let Some(target) = &rel.target else {
                        return Err(reference_failure(
                            slide_part,
                            kind,
                            format!("relationship {} has no target", rel.id),
                        ));
                    };
                    if !names.contains(target) {
                        return Err(reference_failure(
                            slide_part,
                            kind,
                            format!("relationship {} targets missing part {target}", rel.id),
                        ));
                    }
                    match kind {
                        "layout" | "master" | "theme" => {
                            if !parts.contains_key(target) {
                                let part_bytes = read_part_bytes(package, target)
                                    .map_err(|error| reference_failure(slide_part, kind, format!("could not read {target}: {error}")))?
                                    .ok_or_else(|| {
                                        reference_failure(
                                            slide_part,
                                            kind,
                                            format!("referenced part {target} is missing"),
                                        )
                                    })?;
                                parts.insert(target.clone(), part_bytes);
                            }
                            queue.push_back(target.clone());
                        }
                        "media" => {
                            if !parts.contains_key(target) {
                                let part_bytes = read_part_bytes(package, target)
                                    .map_err(|error| reference_failure(slide_part, kind, format!("could not read {target}: {error}")))?
                                    .ok_or_else(|| {
                                        reference_failure(
                                            slide_part,
                                            kind,
                                            format!("media part {target} is missing"),
                                        )
                                    })?;
                                parts.insert(target.clone(), part_bytes);
                            }
                        }
                        // Chart XML has its own graph guard (with an allowed
                        // cache refresh); the edge itself is fingerprinted.
                        "chart" => {}
                        _ => {}
                    }
                }
                if !owner_edges.is_empty() {
                    edges.insert(owner.clone(), owner_edges);
                }
            }

            slides.push(SlideReferences {
                slide_part: slide_part.clone(),
                edges,
                blocks,
                targets,
                parts,
            });
        }
        Ok(Self { slides })
    }

    pub(super) fn verify(&self, patched: &[u8]) -> Result<(), ReferenceFailure> {
        for slide in &self.slides {
            let bytes = read_part_bytes(patched, &slide.slide_part)
                .map_err(|error| reference_failure(&slide.slide_part, "reference", format!("could not read patched slide: {error}")))?
                .ok_or_else(|| {
                    reference_failure(&slide.slide_part, "reference", "patched slide is missing")
                })?;
            let xml = String::from_utf8_lossy(&bytes).into_owned();
            let document = Document::parse(&xml).map_err(|error| {
                reference_failure(
                    &slide.slide_part,
                    "reference",
                    format!("patched slide XML: {error}"),
                )
            })?;
            for (kind, expected) in &slide.blocks {
                let kind = *kind;
                let actual = document
                    .elements
                    .iter()
                    .find(|element| element.local.as_str() == kind && element_matches(element, kind, PRESENTATION_NS))
                    .and_then(|element| xml.get(element.start..element.end).map(str::to_string));
                if actual.as_deref() != Some(expected.as_str()) {
                    return Err(reference_failure(
                        &slide.slide_part,
                        kind,
                        format!("{kind} XML changed"),
                    ));
                }
            }
            let timing = crate::ooxml::timing::scan_timing(&xml);
            let targets = timing.referenced_shape_ids();
            if targets != slide.targets {
                return Err(reference_failure(
                    &slide.slide_part,
                    "timing",
                    "animation target ids changed".to_string(),
                ));
            }
            let shape_ids: BTreeSet<u32> = timing.shape_index.keys().copied().collect();
            if let Some(missing) = targets.iter().find(|id| !shape_ids.contains(*id)) {
                return Err(reference_failure(
                    &slide.slide_part,
                    "timing",
                    format!("animation target shape {missing} was removed"),
                ));
            }
            for (owner, expected_edges) in &slide.edges {
                let rels = relationships(patched, owner).map_err(|failure| {
                    reference_failure(
                        &slide.slide_part,
                        "reference",
                        format!("{failure:?}"),
                    )
                })?;
                let actual_edges: BTreeSet<(String, String, String, &'static str)> = rels
                    .values()
                    .filter_map(|rel| {
                        reference_kind(rel).map(|kind| {
                            (
                                rel.id.clone(),
                                rel.rel_type.clone(),
                                target_label(rel),
                                kind,
                            )
                        })
                    })
                    .collect();
                for edge in expected_edges {
                    if !actual_edges.contains(edge) {
                        return Err(reference_failure(
                            &slide.slide_part,
                            edge.3,
                            format!(
                                "relationship {} ({} -> {}) on {owner} changed or was removed",
                                edge.0, edge.1, edge.2
                            ),
                        ));
                    }
                }
            }
            for (name, expected) in &slide.parts {
                let actual = read_part_bytes(patched, name)
                    .map_err(|error| reference_failure(&slide.slide_part, "reference", format!("could not read referenced part {name}: {error}")))?
                    .ok_or_else(|| {
                        reference_failure(
                            &slide.slide_part,
                            "reference",
                            format!("referenced part {name} was dropped"),
                        )
                    })?;
                if &actual != expected {
                    return Err(reference_failure(
                        &slide.slide_part,
                        part_kind(name),
                        format!("referenced part {name} changed"),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn reference_kind(rel: &Relationship) -> Option<&'static str> {
    let kind = rel
        .rel_type
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let target = rel.target.as_deref().unwrap_or("");
    if kind == "slidelayout" || target.starts_with("ppt/slideLayouts/") {
        Some("layout")
    } else if kind == "slidemaster" || target.starts_with("ppt/slideMasters/") {
        Some("master")
    } else if kind == "theme" || target.starts_with("ppt/theme/") {
        Some("theme")
    } else if kind.ends_with("chart") || target.starts_with("ppt/charts/") {
        Some("chart")
    } else if matches!(kind.as_str(), "image" | "media" | "video" | "audio")
        || target.starts_with("ppt/media/")
    {
        Some("media")
    } else {
        None
    }
}

fn part_kind(name: &str) -> &'static str {
    if name.starts_with("ppt/slideLayouts/") {
        "layout"
    } else if name.starts_with("ppt/slideMasters/") {
        "master"
    } else if name.starts_with("ppt/theme/") {
        "theme"
    } else {
        "media"
    }
}

fn reference_failure(
    slide_part: &str,
    kind: &'static str,
    detail: impl Into<String>,
) -> ReferenceFailure {
    ReferenceFailure {
        slide_part: slide_part.to_string(),
        kind,
        detail: detail.into(),
    }
}

#[cfg(test)]
#[path = "fingerprint_tests.rs"]
mod tests;
