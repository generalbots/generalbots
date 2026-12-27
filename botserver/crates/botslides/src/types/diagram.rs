//! #4850 — deck-owned process diagram model and wire payloads.
//!
//! A diagram lives on the slide it belongs to (`Slide.diagrams`) as a
//! versioned graph of nodes and connectors. The browser and server exchange
//! the same camelCase fields; computed connector paths are never persisted.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::diagram::{
    layout_process_graph, validate_version, DiagramEdgeInput, DiagramError, DiagramNodeInput,
    DiagramScene, DEFAULT_NODE_H, DEFAULT_NODE_W, DIAGRAM_VERSION,
};

fn default_diagram_version() -> u32 {
    DIAGRAM_VERSION
}

fn default_node_width() -> f64 {
    DEFAULT_NODE_W
}

fn default_node_height() -> f64 {
    DEFAULT_NODE_H
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProcessDiagram {
    #[serde(default = "default_diagram_version")]
    pub version: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub preset: String,
    #[serde(default, alias = "flow_mode")]
    pub flow_mode: bool,
    #[serde(default)]
    pub grouped: bool,
    #[serde(default, alias = "slide_index", skip_serializing_if = "Option::is_none")]
    pub slide_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<DiagramOrigin>,
    #[serde(default)]
    pub nodes: Vec<DiagramNode>,
    #[serde(default)]
    pub connectors: Vec<DiagramConnector>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct DiagramOrigin {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiagramNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default = "default_node_width")]
    pub w: f64,
    #[serde(default = "default_node_height")]
    pub h: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default)]
    pub level: i32,
    #[serde(default, alias = "parent_id", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiagramConnector {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default, alias = "from_port", skip_serializing_if = "Option::is_none")]
    pub from_port: Option<String>,
    #[serde(default, alias = "to_port", skip_serializing_if = "Option::is_none")]
    pub to_port: Option<String>,
}

/// One atomic save operation's update for a single slide.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SlideDiagramsUpdate {
    #[serde(default, alias = "slide_index")]
    pub slide_index: usize,
    #[serde(default)]
    pub diagrams: Vec<ProcessDiagram>,
}

impl ProcessDiagram {
    pub fn to_node_inputs(&self) -> Vec<DiagramNodeInput> {
        self.nodes
            .iter()
            .map(|node| DiagramNodeInput {
                id: node.id.clone(),
                text: node.text.clone(),
                x: node.x,
                y: node.y,
                w: node.w,
                h: node.h,
                color: if node.color.trim().is_empty() {
                    None
                } else {
                    Some(node.color.clone())
                },
                level: node.level,
            })
            .collect()
    }

    pub fn to_edge_inputs(&self) -> Vec<DiagramEdgeInput> {
        self.connectors
            .iter()
            .map(|edge| DiagramEdgeInput {
                id: edge.id.clone(),
                from: edge.from.clone(),
                to: edge.to.clone(),
                from_port: edge.from_port.clone(),
                to_port: edge.to_port.clone(),
            })
            .collect()
    }

    /// Validates version, identity, endpoints, ports and bounds and returns the
    /// deterministic scene used by preview and native export.
    pub fn layout_scene(&self) -> Result<DiagramScene, DiagramError> {
        validate_version(self.version)?;
        if self.id.trim().is_empty() {
            return Err(DiagramError::EmptyDiagramId);
        }
        layout_process_graph(&self.to_node_inputs(), &self.to_edge_inputs())
    }
}

/// Validates every diagram on one slide, including diagram-id uniqueness.
pub fn validate_slide_diagrams(diagrams: &[ProcessDiagram]) -> Result<(), DiagramError> {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for diagram in diagrams {
        if diagram.id.trim().is_empty() {
            return Err(DiagramError::EmptyDiagramId);
        }
        if !ids.insert(diagram.id.as_str()) {
            return Err(DiagramError::DuplicateDiagramId {
                id: diagram.id.clone(),
            });
        }
        diagram.layout_scene()?;
    }
    Ok(())
}
