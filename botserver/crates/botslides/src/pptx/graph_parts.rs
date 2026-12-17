//! Relationship and part closure helpers for native PPTX graphs (#4261).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ooxml::package::read_part_bytes;
use crate::ooxml::xml::{
    attr_any_local, attr_unprefixed, element_matches, resolve_part_target, Attribute, Document,
    OFFICE_REL_NS, PACKAGE_REL_NS,
};

use super::graph::GraphFailure;

#[derive(Debug, Clone)]
pub(super) struct Relationship {
    pub(super) id: String,
    pub(super) rel_type: String,
    pub(super) target: Option<String>,
    pub(super) external: bool,
}

pub(super) fn target_label(rel: &Relationship) -> String {
    if rel.external {
        format!("external:{}", rel.target.as_deref().unwrap_or(""))
    } else {
        rel.target.clone().unwrap_or_default()
    }
}

pub(super) fn relationships(
    package: &[u8],
    owner: &str,
) -> Result<BTreeMap<String, Relationship>, GraphFailure> {
    let rels_name = rels_part_name(owner);
    let Some(bytes) = read_part_bytes(package, &rels_name).map_err(|error| {
        incomplete(
            owner,
            "object",
            format!("could not read {rels_name}: {error}"),
        )
    })?
    else {
        return Ok(BTreeMap::new());
    };
    let xml = String::from_utf8_lossy(&bytes);
    let document = Document::parse(&xml).map_err(|error| {
        incomplete(
            owner,
            "object",
            format!("{rels_name} is not valid XML: {error}"),
        )
    })?;
    let mut map = BTreeMap::new();
    for element in &document.elements {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            continue;
        }
        let id = attr_unprefixed(element, "Id")
            .or_else(|| attr_any_local(element, "Id"))
            .unwrap_or_default()
            .to_string();
        let rel_type = attr_unprefixed(element, "Type")
            .or_else(|| attr_any_local(element, "Type"))
            .unwrap_or_default()
            .to_string();
        let external = attr_unprefixed(element, "TargetMode")
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        let target = attr_unprefixed(element, "Target")
            .or_else(|| attr_any_local(element, "Target"))
            .map(|raw| resolve_part_target(owner, raw));
        if id.is_empty() {
            continue;
        }
        map.insert(
            id.clone(),
            Relationship {
                id,
                rel_type,
                target,
                external,
            },
        );
    }
    Ok(map)
}

fn rels_part_name(part: &str) -> String {
    let base = part.rsplit('/').next().unwrap_or(part);
    match part.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{base}.rels"),
        None => format!("_rels/{base}.rels"),
    }
}

pub(super) fn is_relationship_attribute(attr: &Attribute) -> bool {
    attr.namespace.as_deref() == Some(OFFICE_REL_NS)
        || (attr.namespace.is_none() && !attr.prefix.is_empty() && attr.prefix == "r")
}

pub(super) fn is_graph_relationship(rel: &Relationship) -> bool {
    let kind = rel.rel_type.to_ascii_lowercase();
    kind.contains("diagram")
        || kind.ends_with("/chart")
        || kind.ends_with("/chartstyle")
        || kind.ends_with("/chartcolorstyle")
        || kind.ends_with("/oleobject")
        || kind.ends_with("/package")
        || rel.target.as_deref().is_some_and(|target| {
            target.starts_with("ppt/charts/")
                || target.starts_with("ppt/diagrams/")
                || target.starts_with("ppt/embeddings/")
        })
}

pub(super) fn collect_graph_parts(
    package: &[u8],
    names: &BTreeSet<String>,
    seeds: &[String],
    slide_part: &str,
    kind: &'static str,
) -> Result<BTreeMap<String, Vec<u8>>, GraphFailure> {
    let mut parts = BTreeMap::new();
    let mut queue: VecDeque<String> = seeds.iter().cloned().collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    while let Some(part) = queue.pop_front() {
        if !seen.insert(part.clone()) {
            continue;
        }
        let Some(bytes) = read_part_bytes(package, &part).map_err(|error| {
            incomplete(
                slide_part,
                kind,
                format!("could not read graph part {part}: {error}"),
            )
        })?
        else {
            return Err(incomplete(
                slide_part,
                kind,
                format!("graph part {part} is missing"),
            ));
        };
        parts.insert(part.clone(), bytes);
        let rels_name = rels_part_name(&part);
        let owner_rels = relationships(package, &part).map_err(|failure| {
            let detail = match failure {
                GraphFailure::Incomplete { detail, .. }
                | GraphFailure::Changed { detail, .. } => detail,
            };
            incomplete(slide_part, kind, detail)
        })?;
        for rel in owner_rels.values() {
            if rel.external {
                continue;
            }
            let Some(target) = &rel.target else {
                return Err(incomplete(
                    slide_part,
                    kind,
                    format!("relationship {} of {part} has no target", rel.id),
                ));
            };
            if !names.contains(target) {
                return Err(incomplete(
                    slide_part,
                    kind,
                    format!(
                        "relationship {} of {part} targets missing part {target}",
                        rel.id
                    ),
                ));
            }
            if !seen.contains(target) {
                queue.push_back(target.clone());
            }
        }
        if let Some(rels) = read_part_bytes(package, &rels_name).map_err(|error| {
            incomplete(
                slide_part,
                kind,
                format!("could not read {rels_name}: {error}"),
            )
        })? {
            parts.insert(rels_name, rels);
        }
    }
    Ok(parts)
}

/// A chart that declares an external workbook must still resolve it, even when
/// its cached series can render without opening the workbook.
pub(super) fn validate_chart_external_data(
    package: &[u8],
    names: &BTreeSet<String>,
    parts: &BTreeMap<String, Vec<u8>>,
    slide_part: &str,
) -> Result<(), GraphFailure> {
    for (name, bytes) in parts {
        if !name.starts_with("ppt/charts/") || !name.ends_with(".xml") {
            continue;
        }
        let xml = String::from_utf8_lossy(bytes);
        let Ok(document) = Document::parse(&xml) else {
            continue;
        };
        let mut rels: Option<BTreeMap<String, Relationship>> = None;
        for element in &document.elements {
            if element.local != "externalData" {
                continue;
            }
            let Some(rel_id) = element
                .attrs
                .iter()
                .find(|attr| is_relationship_attribute(attr))
                .map(|attr| attr.value.clone())
            else {
                continue;
            };
            if rels.is_none() {
                let map = relationships(package, name).map_err(|failure| {
                    let detail = match failure {
                        GraphFailure::Incomplete { detail, .. }
                        | GraphFailure::Changed { detail, .. } => detail,
                    };
                    incomplete(slide_part, "chart", detail)
                })?;
                rels = Some(map);
            }
            let Some(map) = rels.as_ref() else {
                continue;
            };
            let Some(rel) = map.get(&rel_id) else {
                return Err(incomplete(
                    slide_part,
                    "chart",
                    format!("chart {name} externalData references missing relationship {rel_id}"),
                ));
            };
            if rel.external {
                continue;
            }
            let Some(target) = &rel.target else {
                return Err(incomplete(
                    slide_part,
                    "chart",
                    format!("chart {name} externalData has no target"),
                ));
            };
            if !names.contains(target) {
                return Err(incomplete(
                    slide_part,
                    "chart",
                    format!("chart {name} externalData target {target} is missing"),
                ));
            }
        }
    }
    Ok(())
}

fn incomplete(slide_part: &str, kind: &'static str, detail: String) -> GraphFailure {
    GraphFailure::Incomplete {
        slide_part: slide_part.to_string(),
        kind,
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::is_graph_relationship;

    #[test]
    fn graph_relationship_kinds_cover_charts_and_diagrams() {
        let rel = super::Relationship {
            id: "rId1".to_string(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                .to_string(),
            target: Some("ppt/charts/chart1.xml".to_string()),
            external: false,
        };
        assert!(is_graph_relationship(&rel));
        let diagram = super::Relationship {
            id: "rId2".to_string(),
            rel_type: "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing"
                .to_string(),
            target: Some("ppt/diagrams/drawing1.xml".to_string()),
            external: false,
        };
        assert!(is_graph_relationship(&diagram));
    }
}
