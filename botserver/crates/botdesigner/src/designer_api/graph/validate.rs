//! Structural validation for the Designer graph (#4737).

use super::DesignerGraph;
use crate::designer_api::types::{ValidationError, ValidationResult, ValidationWarning};
use crate::designer_api::validators::validate_basic_code;
use std::collections::HashSet;

const KNOWN_NODE_TYPES: [&str; 16] = [
    "TALK",
    "HEAR",
    "WAIT",
    "IF",
    "SWITCH",
    "FOR",
    "SET",
    "GET",
    "SAVE",
    "SEND MAIL",
    "CALL",
    "POST",
    "SET BOT MEMORY",
    "GET BOT MEMORY",
    "SET USER MEMORY",
    "GET USER MEMORY",
];

fn port_name(connection: &super::GraphConnection) -> String {
    connection
        .from_port
        .clone()
        .filter(|port| !port.trim().is_empty())
        .unwrap_or_else(|| "output".to_string())
}

fn graph_error(line: usize, message: String, node_id: Option<String>) -> ValidationError {
    ValidationError {
        line,
        column: 1,
        message,
        node_id,
    }
}

pub fn validate_graph(graph: &DesignerGraph, content: &str) -> ValidationResult {
    let mut result = validate_basic_code(content);
    if graph.nodes.is_empty() {
        result
            .errors
            .push(graph_error(1, "Dialog has no nodes".to_string(), None));
    }
    let mut ids = HashSet::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        let line = index + 1;
        if node.id.trim().is_empty() {
            result
                .errors
                .push(graph_error(line, "Node is missing an id".to_string(), None));
        } else if !ids.insert(node.id.as_str()) {
            result.errors.push(graph_error(
                line,
                format!("Duplicate node id: {}", node.id),
                Some(node.id.clone()),
            ));
        }
        if !KNOWN_NODE_TYPES.contains(&node.node_type.as_str()) {
            result.errors.push(graph_error(
                line,
                format!("Unknown node type: {}", node.node_type),
                Some(node.id.clone()),
            ));
        }
    }
    let mut edges = HashSet::new();
    for connection in &graph.connections {
        let from_known = ids.contains(connection.from.as_str());
        let to_known = ids.contains(connection.to.as_str());
        if !from_known || !to_known {
            result.errors.push(graph_error(
                1,
                "Connection references a missing node".to_string(),
                None,
            ));
        }
        if connection.from == connection.to && from_known {
            result.errors.push(graph_error(
                1,
                "Connection cannot loop to the same node".to_string(),
                Some(connection.from.clone()),
            ));
        }
        let edge = format!(
            "{}:{}->{}",
            connection.from,
            port_name(connection),
            connection.to
        );
        if !edges.insert(edge) {
            result.warnings.push(ValidationWarning {
                line: 1,
                message: "Duplicate connection".to_string(),
                node_id: Some(connection.from.clone()),
            });
        }
    }
    for node in &graph.nodes {
        if node.node_type == "IF" {
            let has_true = graph
                .connections
                .iter()
                .any(|connection| connection.from == node.id && port_name(connection) == "true");
            let has_false = graph
                .connections
                .iter()
                .any(|connection| connection.from == node.id && port_name(connection) == "false");
            if !has_true || !has_false {
                result.warnings.push(ValidationWarning {
                    line: 1,
                    message: "IF node has an unconnected branch".to_string(),
                    node_id: Some(node.id.clone()),
                });
            }
        }
    }
    result.valid = result.errors.is_empty();
    result
}
