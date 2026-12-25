//! #4261 — native graphic-object graphs rooted at slide graphic frames.
//!
//! A chart frame owns a chart part and, through chart relationships, its
//! style, colours, fill media and embedded Excel workbook. A SmartArt frame
//! owns diagram data, layout, quick style, colours and drawing fallback parts.
//! The ordinary text patch rewrites only the title shape of the slide part, so
//! every one of those parts and relationship owners must stay byte-identical.
//!
//! This module snapshots each surviving slide's graphic-frame graph before a
//! patch and verifies the patched package kept the same uncompressed parts,
//! relationship parts and frame XML. It also fails closed when a chart's
//! external-data relationship or a diagram's `dgm:relIds` target is dangling:
//! a cached chart image is not a substitute for the native graph.

use std::collections::{BTreeMap, BTreeSet};

use crate::ooxml::package::read_part_bytes;
use crate::ooxml::xml::{element_matches, Document, Element, DRAWING_NS, PRESENTATION_NS};

use super::graph_parts::{
    collect_graph_parts, is_graph_relationship, is_relationship_attribute, relationships,
    target_label, validate_chart_external_data,
};

const DIAGRAM_DATA_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";

fn is_diagram_frame(frame_xml: &str) -> bool {
    frame_xml.contains(DIAGRAM_DATA_NS)
        || frame_xml.contains(":relIds")
        || frame_xml.contains("<dgm:")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GraphFailure {
    Incomplete {
        slide_part: String,
        kind: &'static str,
        detail: String,
    },
    Changed {
        slide_part: String,
        kind: &'static str,
        detail: String,
    },
}

impl GraphFailure {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Incomplete { kind, .. } | Self::Changed { kind, .. } => kind,
        }
    }

    pub(crate) fn slide_part(&self) -> &str {
        match self {
            Self::Incomplete { slide_part, .. } | Self::Changed { slide_part, .. } => slide_part,
        }
    }
}

/// One native graphic frame and the raw package graph it roots.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GraphRoot {
    slide_part: String,
    kind: &'static str,
    frame_xml: Vec<u8>,
    /// Uncompressed bytes of every part and relationship part reachable from
    /// this frame (not the slide part itself).
    parts: BTreeMap<String, Vec<u8>>,
    /// The slide-owned relationship edges `(Id, relation type, resolved target)`
    /// that bind the frame to its graph. A notes-page creation can add another
    /// edge to the slide relationship part, but these must all survive with the
    /// same id and target so the unchanged frame XML still resolves to its graph.
    slide_edges: BTreeSet<(String, String, String)>,
}

/// The native chart/diagram graphs of the slides that survive an edit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GraphicGraphs {
    roots: Vec<GraphRoot>,
}

impl GraphicGraphs {
    /// Snapshots every chart/diagram/embedded-object graph of `slide_parts`.
    pub(crate) fn capture(package: &[u8], slide_parts: &[String]) -> Result<Self, GraphFailure> {
        let names: BTreeSet<String> = crate::ooxml::package::part_names(package)
            .map_err(|error| incomplete("", "object", format!("could not list parts: {error}")))?
            .into_iter()
            .collect();
        let mut roots = Vec::new();
        for slide_part in slide_parts {
            let slide_bytes = read_part_bytes(package, slide_part)
                .map_err(|error| {
                    incomplete(
                        slide_part,
                        "object",
                        format!("could not read slide part: {error}"),
                    )
                })?
                .ok_or_else(|| incomplete(slide_part, "object", "slide part is missing".to_string()))?;
            let slide_xml = String::from_utf8_lossy(&slide_bytes).into_owned();
            let slide_rels = relationships(package, slide_part).map_err(|failure| {
                let detail = failure_detail(&failure);
                incomplete(slide_part, "object", detail)
            })?;
            for (frame, kind, refs) in graphic_frames(&slide_xml) {
                let mut slide_edges: BTreeSet<(String, String, String)> = BTreeSet::new();
                let mut seeds: Vec<String> = Vec::new();
                for rel_id in refs {
                    let Some(rel) = slide_rels.get(&rel_id) else {
                        return Err(incomplete(
                            slide_part,
                            kind,
                            format!("frame references missing relationship {rel_id}"),
                        ));
                    };
                    if !rel.external {
                        let Some(target) = &rel.target else {
                            return Err(incomplete(
                                slide_part,
                                kind,
                                format!("relationship {rel_id} has no target"),
                            ));
                        };
                        if !names.contains(target) {
                            return Err(incomplete(
                                slide_part,
                                kind,
                                format!("relationship {rel_id} targets missing part {target}"),
                            ));
                        }
                        seeds.push(target.clone());
                    }
                    slide_edges.insert((
                        rel.id.clone(),
                        rel.rel_type.clone(),
                        target_label(rel),
                    ));
                }
                // Diagram drawing parts are owned by the slide relationship
                // part even when the frame itself does not name their rId.
                // Only diagram roots own those extra edges; sharing them with
                // a chart root would misattribute a removed drawing edge.
                if kind == "diagram" {
                    for rel in slide_rels.values() {
                        let rel_kind = rel.rel_type.to_ascii_lowercase();
                        let diagram_target = rel
                            .target
                            .as_deref()
                            .is_some_and(|target| target.starts_with("ppt/diagrams/"));
                        if rel.external
                            || !is_graph_relationship(rel)
                            || !(rel_kind.contains("diagram") || diagram_target)
                        {
                            continue;
                        }
                        let Some(target) = &rel.target else {
                            continue;
                        };
                        if !names.contains(target) {
                            return Err(incomplete(
                                slide_part,
                                kind,
                                format!("relationship {} targets missing part {target}", rel.id),
                            ));
                        }
                        seeds.push(target.clone());
                        slide_edges.insert((
                            rel.id.clone(),
                            rel.rel_type.clone(),
                            target_label(rel),
                        ));
                    }
                }
                let parts = collect_graph_parts(package, &names, &seeds, slide_part, kind)?;
                validate_chart_external_data(package, &names, &parts, slide_part)?;
                let root = GraphRoot {
                    slide_part: slide_part.clone(),
                    kind,
                    frame_xml: frame.into_bytes(),
                    parts,
                    slide_edges,
                };
                if !root.parts.is_empty() || !root.slide_edges.is_empty() {
                    roots.push(root);
                }
            }
        }
        Ok(Self { roots })
    }

    /// Verifies the patched package still carries every original graph frame
    /// and every graph part byte for byte.
    #[cfg(test)]
    pub(crate) fn verify(&self, patched: &[u8]) -> Result<(), GraphFailure> {
        self.verify_with_chart_updates(patched, &BTreeMap::new())
    }

    /// Verify preservation, permitting the named chart XML parts to hold the
    /// exact bytes planned by the chart cache patcher (#4188). Every other graph
    /// part, frame and relationship still has to be byte-identical.
    pub(crate) fn verify_with_chart_updates(
        &self,
        patched: &[u8],
        chart_updates: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), GraphFailure> {
        let mut slide_cache: BTreeMap<String, String> = BTreeMap::new();
        for root in &self.roots {
            let slide_xml = match slide_cache.get(&root.slide_part) {
                Some(xml) => xml.clone(),
                None => {
                    let bytes = read_part_bytes(patched, &root.slide_part)
                        .map_err(|error| {
                            changed(
                                &root.slide_part,
                                root.kind,
                                format!("could not read patched slide: {error}"),
                            )
                        })?
                        .ok_or_else(|| {
                            changed(
                                &root.slide_part,
                                root.kind,
                                "patched slide part is missing".to_string(),
                            )
                        })?;
                    let xml = String::from_utf8_lossy(&bytes).into_owned();
                    slide_cache.insert(root.slide_part.clone(), xml.clone());
                    xml
                }
            };
            let frame = String::from_utf8_lossy(&root.frame_xml);
            if !slide_xml.contains(&*frame) {
                return Err(changed(
                    &root.slide_part,
                    root.kind,
                    "native graphic frame XML changed".to_string(),
                ));
            }
            if !root.slide_edges.is_empty() {
                let patched_rels = relationships(patched, &root.slide_part).map_err(|failure| {
                    changed(&root.slide_part, root.kind, failure_detail(&failure))
                })?;
                let actual: BTreeSet<(String, String, String)> = patched_rels
                    .values()
                    .map(|rel| {
                        (
                            rel.id.clone(),
                            rel.rel_type.clone(),
                            target_label(rel),
                        )
                    })
                    .collect();
                if let Some(missing) = root.slide_edges.iter().find(|edge| !actual.contains(*edge))
                {
                    return Err(changed(
                        &root.slide_part,
                        root.kind,
                        format!(
                            "slide relationship {} ({} -> {}) changed or was removed",
                            missing.0, missing.1, missing.2
                        ),
                    ));
                }
            }
            for (name, expected) in &root.parts {
                let actual = read_part_bytes(patched, name)
                    .map_err(|error| {
                        changed(
                            &root.slide_part,
                            root.kind,
                            format!("could not read graph part {name}: {error}"),
                        )
                    })?
                    .ok_or_else(|| {
                        changed(
                            &root.slide_part,
                            root.kind,
                            format!("graph part {name} was dropped"),
                        )
                    })?;
                if &actual != expected {
                    if let Some(updated) = chart_updates.get(name) {
                        let editable_chart_part = name.starts_with("ppt/charts/")
                            && name.ends_with(".xml");
                        let editable_workbook = name.starts_with("ppt/embeddings/")
                            && (name.ends_with(".xlsx") || name.ends_with(".xlsm"));
                        if (editable_chart_part || editable_workbook)
                            && actual.as_slice() == updated.as_slice()
                        {
                            continue;
                        }
                    }
                    return Err(changed(
                        &root.slide_part,
                        root.kind,
                        format!("graph part {name} changed"),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn incomplete(slide_part: &str, kind: &'static str, detail: String) -> GraphFailure {
    GraphFailure::Incomplete {
        slide_part: slide_part.to_string(),
        kind,
        detail,
    }
}

fn changed(slide_part: &str, kind: &'static str, detail: String) -> GraphFailure {
    GraphFailure::Changed {
        slide_part: slide_part.to_string(),
        kind,
        detail,
    }
}

fn failure_detail(failure: &GraphFailure) -> String {
    match failure {
        GraphFailure::Incomplete { detail, .. } | GraphFailure::Changed { detail, .. } => {
            detail.clone()
        }
    }
}

/// Non-table `p:graphicFrame` blocks with their kind and referenced rIds.
fn graphic_frames(slide_xml: &str) -> Vec<(String, &'static str, Vec<String>)> {
    let Ok(document) = Document::parse(slide_xml) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, element) in document.elements.iter().enumerate() {
        if !element_matches(element, "graphicFrame", PRESENTATION_NS) {
            continue;
        }
        let descendants = document.descendants(index);
        if descendants
            .iter()
            .any(|(_, child)| element_matches(child, "tbl", DRAWING_NS))
        {
            continue;
        }
        let Some(frame) = slide_xml.get(element.start..element.end).map(str::to_string) else {
            continue;
        };
        let has_chart = descendants
            .iter()
            .any(|(_, child)| child.local == "chart");
        let has_diagram = descendants.iter().any(|(_, child)| {
            child.local == "relIds" || child.namespace.as_deref() == Some(DIAGRAM_DATA_NS)
        });
        let kind = if has_chart {
            "chart"
        } else if has_diagram || is_diagram_frame(&frame) {
            "diagram"
        } else {
            "object"
        };
        let mut refs = Vec::new();
        push_graph_refs(element, &mut refs);
        for (_, child) in descendants {
            push_graph_refs(child, &mut refs);
        }
        if refs.is_empty() {
            for attribute in ["r:id", "r:dm", "r:lo", "r:qs", "r:cs", "r:embed"] {
                let needle = format!("{attribute}=\"");
                let mut cursor = 0;
                while let Some(start) = frame[cursor..].find(&needle) {
                    let value_start = cursor + start + needle.len();
                    if let Some(end) = frame[value_start..].find('"') {
                        let value = frame[value_start..value_start + end].to_string();
                        if !refs.contains(&value) {
                            refs.push(value);
                        }
                        cursor = value_start + end + 1;
                    } else {
                        break;
                    }
                }
            }
        }
        out.push((frame, kind, refs));
    }
    out
}

/// Only relationship-bearing graph elements count: a hyperlink inside the
/// frame's non-visual properties targets a slide or URL, not a graph part.
fn push_graph_refs(element: &Element, refs: &mut Vec<String>) {
    if !matches!(
        element.local.as_str(),
        "chart" | "relIds" | "oleObj" | "control"
    ) {
        return;
    }
    for attr in &element.attrs {
        if is_relationship_attribute(attr) && !refs.contains(&attr.value) {
            refs.push(attr.value.clone());
        }
    }
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod graph_tests;

#[cfg(test)]
mod tests {
    use super::graphic_frames;

    #[test]
    fn graphic_frames_classify_chart_and_diagram_children() {
        let slide = concat!(
            "<p:sld><p:cSld><p:spTree>",
            "<p:graphicFrame><p:xfrm/><a:graphic><a:graphicData>",
            "<c:chart r:id=\"rIdChart\"/></a:graphicData></a:graphic></p:graphicFrame>",
            "<p:graphicFrame><p:xfrm/><a:graphic><a:graphicData>",
            "<dgm:relIds r:dm=\"rIdData\" r:lo=\"rIdLayout\"/>",
            "</a:graphicData></a:graphic></p:graphicFrame>",
            "<p:graphicFrame><p:xfrm/><a:graphic><a:graphicData>",
            "<a:tbl/></a:graphicData></a:graphic></p:graphicFrame>",
            "</p:spTree></p:cSld></p:sld>"
        );
        let frames = graphic_frames(slide);
        assert_eq!(frames.len(), 2, "tables are not native graph frames");
        assert_eq!(frames[0].1, "chart");
        assert_eq!(frames[0].2, vec!["rIdChart".to_string()]);
        assert_eq!(frames[1].1, "diagram");
        assert_eq!(
            frames[1].2,
            vec!["rIdData".to_string(), "rIdLayout".to_string()]
        );
    }
}
