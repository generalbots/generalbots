//! OPC relationship indexing, owner-relative target resolution and traversal.

use std::collections::HashSet;

use crate::error::CoreError;
use crate::opc::normalize_part_name;
use crate::xml::XmlSourceMap;

/// OPC relationships namespace.
pub const RELATIONSHIPS_NAMESPACE: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships";
/// Transitional OOXML officeDocument relationship type.
pub const OFFICE_DOCUMENT_TRANSITIONAL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
/// Strict OOXML officeDocument relationship type.
pub const OFFICE_DOCUMENT_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";

/// Whether a relationship target is inside the package or external.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetMode {
    Internal,
    External,
}

/// One relationship edge with the original target spelling preserved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    /// Normalized owner part name, or empty for the package root.
    pub owner: String,
    pub id: String,
    pub rel_type: String,
    /// Target exactly as spelled in the XML attribute.
    pub raw_target: String,
    pub target_mode: TargetMode,
    /// Normalized internal target, when `target_mode == Internal`.
    pub resolved_part: Option<String>,
    /// Original external target spelling, when `target_mode == External`.
    pub external_target: Option<String>,
}

/// Relationships belonging to one owner (root package or one part).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationships {
    pub owner: String,
    edges: Vec<Relationship>,
}

impl Relationships {
    /// Parses a `.rels` part for the package root (`owner == ""`).
    pub fn parse_root(map: &XmlSourceMap) -> Result<Self, CoreError> {
        Self::parse_for_owner("", map)
    }

    /// Parses a `.rels` XML document for the given normalized owner part.
    pub fn parse_for_owner(owner: &str, map: &XmlSourceMap) -> Result<Self, CoreError> {
        let root = map
            .element(map.root)
            .ok_or(CoreError::InvalidXml("missing relationships root"))?;
        if root.local != "Relationships"
            || root.namespace_uri.as_deref() != Some(RELATIONSHIPS_NAMESPACE)
        {
            return Err(CoreError::InvalidXml("invalid relationships root element"));
        }
        let normalized_owner = if owner.is_empty() {
            String::new()
        } else {
            normalize_part_name(owner)?
        };
        let mut edges: Vec<Relationship> = Vec::new();
        let mut ids: HashSet<String> = HashSet::new();
        for &child_index in &root.children {
            let child = map
                .element(child_index)
                .ok_or(CoreError::InvalidXml("missing relationship child"))?;
            if child.local != "Relationship"
                || child.namespace_uri.as_deref() != Some(RELATIONSHIPS_NAMESPACE)
            {
                return Err(CoreError::InvalidXml(
                    "unexpected element in relationships part",
                ));
            }
            let id = attribute(child, "Id")
                .ok_or(CoreError::InvalidRelationship("Relationship missing Id"))?;
            let rel_type = attribute(child, "Type")
                .ok_or(CoreError::InvalidRelationship("Relationship missing Type"))?;
            let target = attribute(child, "Target")
                .ok_or(CoreError::InvalidRelationship("Relationship missing Target"))?;
            if id.is_empty() || rel_type.is_empty() || target.is_empty() {
                return Err(CoreError::InvalidRelationship(
                    "empty Relationship Id, Type or Target",
                ));
            }
            if !ids.insert(id.to_string()) {
                return Err(CoreError::InvalidRelationship(
                    "duplicate relationship Id under one owner",
                ));
            }
            let target_mode = match attribute(child, "TargetMode") {
                None | Some("Internal") => TargetMode::Internal,
                Some("External") => TargetMode::External,
                Some(_) => {
                    return Err(CoreError::InvalidRelationship(
                        "unsupported relationship TargetMode",
                    ))
                }
            };
            let (resolved_part, external_target) = match target_mode {
                TargetMode::Internal => {
                    let resolved = resolve_internal_target(&normalized_owner, target)?;
                    (Some(resolved), None)
                }
                TargetMode::External => {
                    if target
                        .bytes()
                        .any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f)
                    {
                        return Err(CoreError::InvalidRelationship(
                            "control character in external target",
                        ));
                    }
                    (None, Some(target.to_string()))
                }
            };
            edges.push(Relationship {
                owner: normalized_owner.clone(),
                id: id.to_string(),
                rel_type: rel_type.to_string(),
                raw_target: target.to_string(),
                target_mode,
                resolved_part,
                external_target,
            });
        }
        Ok(Self {
            owner: normalized_owner,
            edges,
        })
    }

    /// Parses a `.rels` part path such as `word/_rels/document.xml.rels`.
    pub fn parse_rels_part(rels_part: &str, map: &XmlSourceMap) -> Result<Self, CoreError> {
        let owner = rels_part_to_owner(rels_part)?;
        Self::parse_for_owner(&owner, map)
    }

    /// Relationship edges in document order.
    #[must_use]
    pub fn edges(&self) -> &[Relationship] {
        &self.edges
    }

    /// Finds an edge by local Id.
    #[must_use]
    pub fn by_id(&self, id: &str) -> Option<&Relationship> {
        self.edges.iter().find(|edge| edge.id == id)
    }

    /// Finds the package main-part relationship.
    #[must_use]
    pub fn main_document(&self) -> Option<&Relationship> {
        self.edges.iter().find(|edge| {
            edge.rel_type == OFFICE_DOCUMENT_TRANSITIONAL
                || edge.rel_type == OFFICE_DOCUMENT_STRICT
        })
    }

    /// Refuses an internal edge whose target does not exist in the package.
    pub fn validate_targets_exist(
        &self,
        exists: impl Fn(&str) -> bool,
    ) -> Result<(), CoreError> {
        for edge in &self.edges {
            if edge.target_mode == TargetMode::Internal {
                let target = edge
                    .resolved_part
                    .as_deref()
                    .ok_or(CoreError::InvalidRelationship("missing resolved target"))?;
                if !exists(target) {
                    return Err(CoreError::InvalidRelationship(
                        "dangling relationship target",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Comparable external-target projection (owner, id, type, target).
    #[must_use]
    pub fn external_targets(&self) -> Vec<(String, String, String, String)> {
        let mut targets: Vec<(String, String, String, String)> = self
            .edges
            .iter()
            .filter(|edge| edge.target_mode == TargetMode::External)
            .map(|edge| {
                (
                    edge.owner.clone(),
                    edge.id.clone(),
                    edge.rel_type.clone(),
                    edge.external_target
                        .as_deref()
                        .unwrap_or("")
                        .to_string(),
                )
            })
            .collect();
        targets.sort();
        targets
    }
}

/// Maps a normalized `.rels` part name to its normalized owner part name.
pub fn rels_part_to_owner(rels_part: &str) -> Result<String, CoreError> {
    let normalized = normalize_part_name(rels_part)?;
    if normalized == "_rels/.rels" {
        return Ok(String::new());
    }
    let Some(stripped) = normalized.strip_suffix(".rels") else {
        return Err(CoreError::InvalidRelationship(
            "relationship part does not end with .rels",
        ));
    };
    if let Some(rest) = stripped.strip_prefix("_rels/") {
        if rest.is_empty() || rest.contains('/') {
            return Err(CoreError::InvalidRelationship(
                "invalid relationship part path",
            ));
        }
        return Ok(normalize_part_name(rest)?);
    }
    let Some((directory, file)) = stripped.rsplit_once("/_rels/") else {
        return Err(CoreError::InvalidRelationship(
            "relationship part path does not follow OPC convention",
        ));
    };
    if directory.is_empty() || file.is_empty() || file.contains('/') {
        return Err(CoreError::InvalidRelationship(
            "invalid relationship part path",
        ));
    }
    normalize_part_name(&format!("{directory}/{file}"))
}

fn resolve_internal_target(owner: &str, target: &str) -> Result<String, CoreError> {
    if target.contains('\\') {
        return Err(CoreError::InvalidRelationship(
            "backslash in relationship target",
        ));
    }
    if target.contains('?') || target.contains('#') {
        return Err(CoreError::InvalidRelationship(
            "query or fragment in internal relationship target",
        ));
    }
    if target
        .bytes()
        .any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f)
    {
        return Err(CoreError::InvalidRelationship(
            "control character in relationship target",
        ));
    }
    let mut segments: Vec<&str> = Vec::new();
    if !target.starts_with('/') {
        if let Some(slash) = owner.rfind('/') {
            for segment in owner[..slash].split('/') {
                if !segment.is_empty() {
                    segments.push(segment);
                }
            }
        }
    }
    let trimmed = target.trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(CoreError::InvalidRelationship(
            "relationship target resolves to package root",
        ));
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            return Err(CoreError::InvalidRelationship(
                "empty segment in relationship target",
            ));
        }
        if segment == "." {
            continue;
        }
        if segment == ".." {
            if segments.pop().is_none() {
                return Err(CoreError::InvalidRelationship(
                    "relationship target escapes the package",
                ));
            }
            continue;
        }
        let lower = segment.to_ascii_lowercase();
        if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
            return Err(CoreError::InvalidRelationship(
                "percent-encoded traversal or separator in target",
            ));
        }
        segments.push(segment);
    }
    if segments.is_empty() {
        return Err(CoreError::InvalidRelationship(
            "relationship target resolves to package root",
        ));
    }
    normalize_part_name(&segments.join("/"))
}

/// Traverses internal relationships from `start_part` with a visited set so
/// legitimate cycles terminate.
#[must_use]
pub fn traverse_parts(start_part: &str, relationships: &[Relationships]) -> Vec<String> {
    let start = start_part.to_ascii_lowercase();
    let mut visited: HashSet<String> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    let mut stack: Vec<String> = vec![start];
    while let Some(part) = stack.pop() {
        if !visited.insert(part.clone()) {
            continue;
        }
        order.push(part.clone());
        if let Some(owner_rels) = relationships.iter().find(|rels| rels.owner == part) {
            for edge in owner_rels.edges.iter().rev() {
                if let Some(target) = &edge.resolved_part {
                    if !visited.contains(target) {
                        stack.push(target.clone());
                    }
                }
            }
        }
    }
    order
}

/// Refuses any change to an external relationship target or type.
pub fn verify_external_targets(
    before: &[Relationships],
    after: &[Relationships],
) -> Result<(), CoreError> {
    let mut before_targets: Vec<(String, String, String, String)> = Vec::new();
    for relationships in before {
        before_targets.extend(relationships.external_targets());
    }
    let mut after_targets: Vec<(String, String, String, String)> = Vec::new();
    for relationships in after {
        after_targets.extend(relationships.external_targets());
    }
    before_targets.sort();
    after_targets.sort();
    if before_targets != after_targets {
        return Err(CoreError::InvalidRelationship(
            "external relationship targets changed",
        ));
    }
    Ok(())
}

fn attribute<'a>(element: &'a crate::xml::XmlElement, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| {
            !attribute.is_namespace_decl
                && attribute.namespace_uri.is_none()
                && attribute.local == name
        })
        .map(|attribute| attribute.value.as_str())
}
