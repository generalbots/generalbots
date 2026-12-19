//! Shipped diagram presets and flow cycle-connector contracts.
//! Pure-Rust geometry mirrors the shipped presets/flow source contracts.

use super::support::{require_all, suite};
use std::f64::consts::PI;

const NODE_W: f64 = 150.0;
const NODE_H: f64 = 68.0;

#[derive(Clone, Debug, PartialEq)]
struct Node {
    id: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Debug)]
struct Connector {
    id: String,
    from: String,
    to: String,
    from_port: String,
    to_port: String,
    path: Vec<(f64, f64)>,
}

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn layout_cycle(nodes: &mut [Node]) -> Vec<Connector> {
    let total = if nodes.is_empty() { 1.0 } else { nodes.len() as f64 };
    let origin_x = 40.0;
    let origin_y = 56.0;
    let width = 960.0 - 2.0 * origin_x;
    let cx = origin_x + width / 2.0;
    let cy = origin_y + 180.0;
    let rx = (width / 2.0 - NODE_W / 2.0).max(120.0);
    let ry = 150.0;
    for (index, node) in nodes.iter_mut().enumerate() {
        let angle = -PI / 2.0 + (2.0 * PI * index as f64) / total;
        node.x = js_round(cx + rx * angle.cos() - node.w / 2.0);
        node.y = js_round(cy + ry * angle.sin() - node.h / 2.0);
    }
    let mut out = Vec::new();
    for index in 0..nodes.len().saturating_sub(1) {
        out.push(Connector {
            id: format!("c{}", index + 1),
            from: nodes[index].id.clone(),
            to: nodes[index + 1].id.clone(),
            from_port: String::new(),
            to_port: String::new(),
            path: Vec::new(),
        });
    }
    out
}

fn port_point(node: &Node, port: &str) -> (f64, f64) {
    if port == "n" {
        return (node.x + node.w / 2.0, node.y);
    }
    if port == "e" {
        return (node.x + node.w, node.y + node.h / 2.0);
    }
    if port == "s" {
        return (node.x + node.w / 2.0, node.y + node.h);
    }
    (node.x, node.y + node.h / 2.0)
}

fn auto_ports(from: &Node, to: &Node) -> (String, String) {
    let ax = from.x + from.w / 2.0;
    let ay = from.y + from.h / 2.0;
    let bx = to.x + to.w / 2.0;
    let by = to.y + to.h / 2.0;
    if (bx - ax).abs() >= (by - ay).abs() {
        if bx >= ax {
            ("e".to_string(), "w".to_string())
        } else {
            ("w".to_string(), "e".to_string())
        }
    } else if by >= ay {
        ("s".to_string(), "n".to_string())
    } else {
        ("n".to_string(), "s".to_string())
    }
}

fn orthogonal(from: &Node, to: &Node, from_port: &str, to_port: &str) -> Vec<(f64, f64)> {
    let a = port_point(from, from_port);
    let b = port_point(to, to_port);
    let horizontal = (from_port == "e" || from_port == "w") && (to_port == "e" || to_port == "w");
    let vertical = (from_port == "n" || from_port == "s") && (to_port == "n" || to_port == "s");
    if horizontal {
        let mx = (a.0 + b.0) / 2.0;
        return vec![a, (mx, a.1), (mx, b.1), b];
    }
    if vertical {
        let my = (a.1 + b.1) / 2.0;
        return vec![a, (a.0, my), (b.0, my), b];
    }
    vec![a, (b.0, a.1), b]
}

fn recompute(nodes: &[Node], connectors: &mut [Connector]) {
    for connector in connectors.iter_mut() {
        let from = nodes.iter().find(|node| node.id == connector.from);
        let to = nodes.iter().find(|node| node.id == connector.to);
        match (from, to) {
            (Some(from), Some(to)) => {
                let ports = auto_ports(from, to);
                let from_port = if connector.from_port.is_empty() { ports.0 } else { connector.from_port.clone() };
                let to_port = if connector.to_port.is_empty() { ports.1 } else { connector.to_port.clone() };
                connector.path = orthogonal(from, to, &from_port, &to_port);
            }
            _ => connector.path = Vec::new(),
        }
    }
}

fn by_id<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    nodes.iter().find(|node| node.id == id)
}

#[test]
fn diagram_cycle_layout_and_flow_source_contracts() {
    require_all(
        &suite("slides/modules/31_diag_presets.js"),
        &[
            "layoutCycle: function (nodes) {",
            "var angle = -Math.PI / 2 + (2 * Math.PI * i) / total;",
            "node.x = Math.round(cx + rx * Math.cos(angle) - node.w / 2);",
            "node.y = Math.round(cy + ry * Math.sin(angle) - node.h / 2);",
        ],
        "cycle layout source contract",
    );
    require_all(
        &suite("slides/modules/33_diag_flow.js"),
        &[
            "autoPorts: function (from, to) {",
            "if (Math.abs(bx - ax) >= Math.abs(by - ay)) {",
            "return bx >= ax ? [\"e\", \"w\"] : [\"w\", \"e\"];",
            "connector.path = SDFlow.orthogonal(from, to, fromPort, toPort);",
        ],
        "flow autoPorts source contract",
    );
}

#[test]
fn cycle_connectors_attach_to_edges_facing_the_next_node() {
    let mut nodes: Vec<Node> = (0..6)
        .map(|i| Node {
            id: format!("c{i}"),
            x: 0.0,
            y: 0.0,
            w: NODE_W,
            h: NODE_H,
        })
        .collect();
    let mut connectors = layout_cycle(&mut nodes);
    recompute(&nodes, &mut connectors);
    for connector in &connectors {
        let from = match by_id(&nodes, &connector.from) {
            Some(node) => node,
            None => {
                assert!(false, "missing source node for {}", connector.id);
                continue;
            }
        };
        let to = match by_id(&nodes, &connector.to) {
            Some(node) => node,
            None => {
                assert!(false, "missing target node for {}", connector.id);
                continue;
            }
        };
        let ports = auto_ports(from, to);
        let source = port_point(from, &ports.0);
        let target = port_point(to, &ports.1);
        assert_eq!(
            connector.path.first().copied(),
            Some(source),
            "cycle source port wrong for {}",
            connector.id,
        );
        assert_eq!(
            connector.path.last().copied(),
            Some(target),
            "cycle target port wrong for {}",
            connector.id,
        );
    }
    assert_eq!(connectors.len(), 5, "cycle chain connects six nodes with five sequential links");
}
