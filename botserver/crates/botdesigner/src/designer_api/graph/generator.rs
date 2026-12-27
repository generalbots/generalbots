//! Deterministic BASIC generation for the Designer graph (#4737).

use super::{DesignerGraph, GraphConnection, GraphNode, GRAPH_HEADER};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

fn field_str(node: &GraphNode, key: &str) -> String {
    match node.fields.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(value) => value.to_string(),
    }
}

fn field_or(node: &GraphNode, key: &str, fallback: &str) -> String {
    let value = field_str(node, key);
    if value.trim().is_empty() {
        fallback.to_string()
    } else {
        value
    }
}

fn basic_quote(text: &str) -> String {
    text.replace(['\r', '\n'], " ").replace('"', "'")
}

fn node_statement(node: &GraphNode) -> Vec<String> {
    match node.node_type.as_str() {
        "TALK" => vec![format!(
            "TALK \"{}\"",
            basic_quote(&field_or(node, "message", ""))
        )],
        "HEAR" => vec![format!(
            "HEAR {} AS {}",
            field_or(node, "variable", "input"),
            field_or(node, "type", "STRING")
        )],
        "SET" => vec![format!(
            "SET {} = {}",
            field_or(node, "variable", "value"),
            field_or(node, "expression", "0")
        )],
        "IF" => vec![format!("IF {} THEN", field_or(node, "condition", "true"))],
        "FOR" => vec![format!(
            "FOR EACH {} IN {}",
            field_or(node, "variable", "item"),
            field_or(node, "collection", "items")
        )],
        "SWITCH" => vec![format!(
            "SWITCH {}",
            field_or(node, "expression", "value")
        )],
        "CALL" => vec![format!(
            "CALL {}({})",
            field_or(node, "procedure", "sub"),
            field_str(node, "arguments")
        )],
        "SEND MAIL" => vec![format!(
            "SEND MAIL TO \"{}\" SUBJECT \"{}\" BODY \"{}\"",
            basic_quote(&field_str(node, "to")),
            basic_quote(&field_str(node, "subject")),
            basic_quote(&field_str(node, "body"))
        )],
        "GET" => vec![format!(
            "GET {} TO {}",
            field_or(node, "url", "url"),
            field_or(node, "variable", "result")
        )],
        "POST" => vec![format!(
            "POST {} WITH {} TO {}",
            field_or(node, "url", "url"),
            field_or(node, "body", "{}"),
            field_or(node, "variable", "result")
        )],
        "SAVE" => vec![format!(
            "SAVE {} TO \"{}\"",
            field_or(node, "data", "data"),
            basic_quote(&field_or(node, "filename", "file.txt"))
        )],
        "WAIT" => vec![format!("WAIT {}", field_or(node, "duration", "1000"))],
        "SET BOT MEMORY" | "SET USER MEMORY" => {
            let prefix = if node.node_type == "SET BOT MEMORY" {
                "SET BOT MEMORY"
            } else {
                "SET USER MEMORY"
            };
            vec![format!(
                "{prefix} \"{}\", {}",
                basic_quote(&field_or(node, "key", "key")),
                field_or(node, "value", "\"\"")
            )]
        }
        "GET BOT MEMORY" | "GET USER MEMORY" => {
            let prefix = if node.node_type == "GET BOT MEMORY" {
                "GET BOT MEMORY"
            } else {
                "GET USER MEMORY"
            };
            vec![format!(
                "{prefix} \"{}\" TO {}",
                basic_quote(&field_or(node, "key", "key")),
                field_or(node, "variable", "value")
            )]
        }
        other => vec![format!("' Unsupported node: {}", basic_quote(other))],
    }
}

fn port_name(connection: &GraphConnection) -> String {
    connection
        .from_port
        .clone()
        .filter(|port| !port.trim().is_empty())
        .unwrap_or_else(|| "output".to_string())
}

fn sorted_children(
    node: &GraphNode,
    graph: &DesignerGraph,
    by_id: &HashMap<&str, &GraphNode>,
    port: &str,
) -> Vec<String> {
    let mut ids: Vec<String> = graph
        .connections
        .iter()
        .filter(|connection| connection.from == node.id && port_name(connection) == port)
        .filter(|connection| by_id.contains_key(connection.to.as_str()))
        .map(|connection| connection.to.clone())
        .collect();
    ids.sort_by(|left, right| {
        let a = by_id.get(left.as_str()).copied();
        let b = by_id.get(right.as_str()).copied();
        match (a, b) {
            (Some(a), Some(b)) => a
                .y
                .partial_cmp(&b.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(
                    a.x.partial_cmp(&b.x)
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
                .then(left.cmp(right)),
            _ => left.cmp(right),
        }
    });
    ids
}

fn emit_chain(
    ids: &[String],
    graph: &DesignerGraph,
    by_id: &HashMap<&str, &GraphNode>,
    visited: &mut BTreeSet<String>,
    lines: &mut Vec<String>,
    indent: &str,
) {
    for id in ids {
        emit_node(id, graph, by_id, visited, lines, indent);
    }
}

fn emit_node(
    id: &str,
    graph: &DesignerGraph,
    by_id: &HashMap<&str, &GraphNode>,
    visited: &mut BTreeSet<String>,
    lines: &mut Vec<String>,
    indent: &str,
) {
    if !visited.insert(id.to_string()) {
        return;
    }
    let Some(node) = by_id.get(id).copied() else {
        return;
    };
    match node.node_type.as_str() {
        "IF" => {
            for line in node_statement(node) {
                lines.push(format!("{indent}{line}"));
            }
            let true_ids = sorted_children(node, graph, by_id, "true");
            let false_ids = sorted_children(node, graph, by_id, "false");
            let child_indent = format!("{indent}    ");
            emit_chain(&true_ids, graph, by_id, visited, lines, &child_indent);
            if !false_ids.is_empty() {
                lines.push(format!("{indent}ELSE"));
                emit_chain(&false_ids, graph, by_id, visited, lines, &child_indent);
            }
            lines.push(format!("{indent}END IF"));
        }
        "FOR" => {
            for line in node_statement(node) {
                lines.push(format!("{indent}{line}"));
            }
            let body = sorted_children(node, graph, by_id, "output");
            let child_indent = format!("{indent}    ");
            emit_chain(&body, graph, by_id, visited, lines, &child_indent);
            lines.push(format!("{indent}NEXT"));
        }
        _ => {
            for line in node_statement(node) {
                lines.push(format!("{indent}{line}"));
            }
            let next = sorted_children(node, graph, by_id, "output");
            emit_chain(&next, graph, by_id, visited, lines, indent);
        }
    }
}

/// Deterministic BASIC source for a graph. Node order follows connections
/// from roots (no incoming edge) sorted by position, then leftover nodes.
pub fn generate_basic(graph: &DesignerGraph) -> String {
    let mut by_id: HashMap<&str, &GraphNode> = HashMap::new();
    for node in &graph.nodes {
        if !node.id.is_empty() {
            by_id.insert(node.id.as_str(), node);
        }
    }
    let incoming: HashSet<&str> = graph
        .connections
        .iter()
        .filter(|connection| {
            by_id.contains_key(connection.from.as_str())
                && by_id.contains_key(connection.to.as_str())
        })
        .map(|connection| connection.to.as_str())
        .collect();
    let mut roots: Vec<&GraphNode> = graph
        .nodes
        .iter()
        .filter(|node| !node.id.is_empty() && !incoming.contains(node.id.as_str()))
        .collect();
    let position_order = |a: &&GraphNode, b: &&GraphNode| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.id.cmp(&b.id))
    };
    roots.sort_by(|a, b| position_order(a, b));
    let mut visited = BTreeSet::new();
    let mut lines = vec![GRAPH_HEADER.to_string()];
    for node in roots {
        emit_node(&node.id, graph, &by_id, &mut visited, &mut lines, "");
    }
    let mut leftovers: Vec<&GraphNode> = graph
        .nodes
        .iter()
        .filter(|node| !node.id.is_empty() && !visited.contains(&node.id))
        .collect();
    leftovers.sort_by(|a, b| position_order(a, b));
    for node in leftovers {
        emit_node(&node.id, graph, &by_id, &mut visited, &mut lines, "");
    }
    let mut output = lines.join("\n");
    output.push('\n');
    output
}
