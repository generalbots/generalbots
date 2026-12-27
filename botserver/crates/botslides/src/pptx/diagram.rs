//! #4850 — render deck-owned process diagrams as ordinary editable PPTX
//! shapes and glued `p:cxnSp` connectors. Geometry comes from the shared Rust
//! layout (`crate::diagram`) so native export and browser preview agree.

use std::collections::{BTreeMap, HashMap};

use crate::diagram::{DiagramError, SceneEdge, SceneNode};
use crate::types::{validate_slide_diagrams, ProcessDiagram, Slide};

use super::export::{emu, hex_color, xml_escape};

pub(super) fn validate_slide(slide: &Slide) -> Result<(), DiagramError> {
    validate_slide_diagrams(&slide.diagrams)
}

fn node_shape_xml(node: &SceneNode, id: usize, title: Option<&str>) -> String {
    let x = emu(node.x);
    let y = emu(node.y);
    let cx = emu(node.w);
    let cy = emu(node.h);
    let fill = hex_color(node.color.as_ref(), "E2E8F0");
    let name = xml_escape(&format!("Diagram node {}", node.id));
    let mut paragraphs = format!(
        "<a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr lang=\"en-US\" sz=\"1400\"><a:solidFill><a:srgbClr val=\"0F172A\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>",
        xml_escape(&node.text)
    );
    if let Some(title) = title.filter(|value| !value.trim().is_empty()) {
        paragraphs.push_str(&format!(
            "<a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr lang=\"en-US\" sz=\"1100\"><a:solidFill><a:srgbClr val=\"475569\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>",
            xml_escape(title)
        ));
    }
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
         <a:prstGeom prst=\"roundRect\"><a:avLst/></a:prstGeom>\
         <a:solidFill><a:srgbClr val=\"{fill}\"/></a:solidFill>\
         <a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"64748B\"/></a:solidFill></a:ln></p:spPr>\
         <p:txBody><a:bodyPr wrap=\"square\" anchor=\"ctr\"/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"
    )
}

fn connector_xml(
    edge: &SceneEdge,
    id: usize,
    from_shape_id: usize,
    to_shape_id: usize,
    diagram_index: usize,
) -> String {
    let x1 = emu(edge.start.0);
    let y1 = emu(edge.start.1);
    let x2 = emu(edge.end.0);
    let y2 = emu(edge.end.1);
    let left = x1.min(x2);
    let top = y1.min(y2);
    let cx = (x2 - x1).abs();
    let cy = (y2 - y1).abs();
    let flip_h = if x2 < x1 { " flipH=\"1\"" } else { "" };
    let flip_v = if y2 < y1 { " flipV=\"1\"" } else { "" };
    let name = xml_escape(&format!(
        "Diagram {diagram_index} connector {}",
        edge.id
    ));
    format!(
        "<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/>\
         <p:cNvCxnSpPr><a:stCxn id=\"{from_shape_id}\" idx=\"{}\"/>\
         <a:endCxn id=\"{to_shape_id}\" idx=\"{}\"/></p:cNvCxnSpPr>\
         <p:nvPr/></p:nvCxnSpPr>\
         <p:spPr><a:xfrm{flip_h}{flip_v}><a:off x=\"{left}\" y=\"{top}\"/>\
         <a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
         <a:prstGeom prst=\"straightConnector1\"><a:avLst/></a:prstGeom>\
         <a:ln w=\"19050\"><a:solidFill><a:srgbClr val=\"475569\"/></a:solidFill>\
         <a:tailEnd type=\"triangle\"/></a:ln></p:spPr></p:cxnSp>",
        edge.from_port.index(),
        edge.to_port.index()
    )
}

fn diagram_xml(
    diagram: &ProcessDiagram,
    diagram_index: usize,
    first_id: usize,
) -> Result<(String, usize), DiagramError> {
    let scene = diagram.layout_scene()?;
    let titles: BTreeMap<&str, &str> = diagram
        .nodes
        .iter()
        .filter_map(|node| {
            node.title
                .as_deref()
                .map(|title| (node.id.as_str(), title))
        })
        .collect();
    let mut out = String::new();
    let mut next_id = first_id;
    let mut emitted: HashMap<&str, usize> = HashMap::new();
    for node in &scene.nodes {
        let id = next_id;
        next_id = next_id.saturating_add(1);
        emitted.insert(node.id.as_str(), id);
        out.push_str(&node_shape_xml(
            node,
            id,
            titles.get(node.id.as_str()).copied(),
        ));
    }
    for edge in &scene.edges {
        let Some(&from_id) = emitted.get(edge.from.as_str()) else {
            return Err(DiagramError::DanglingEdge {
                edge: edge.id.clone(),
                endpoint: "from",
                target: edge.from.clone(),
            });
        };
        let Some(&to_id) = emitted.get(edge.to.as_str()) else {
            return Err(DiagramError::DanglingEdge {
                edge: edge.id.clone(),
                endpoint: "to",
                target: edge.to.clone(),
            });
        };
        let id = next_id;
        next_id = next_id.saturating_add(1);
        out.push_str(&connector_xml(edge, id, from_id, to_id, diagram_index));
    }
    Ok((out, next_id.saturating_sub(first_id)))
}

pub(super) fn slide_diagram_xml(
    slide: &Slide,
    first_id: usize,
) -> Result<(String, usize), DiagramError> {
    let mut out = String::new();
    let mut next_id = first_id;
    for (index, diagram) in slide.diagrams.iter().enumerate() {
        let (xml, used) = diagram_xml(diagram, index + 1, next_id)?;
        out.push_str(&xml);
        next_id = next_id.saturating_add(used);
    }
    Ok((out, next_id.saturating_sub(first_id)))
}
