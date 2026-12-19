use super::diagram_model::{layout, Connector, Diagram, Node, Uid};

pub fn port_point(node: &Node, port: &str) -> (f64, f64) {
    let x = if node.x.is_finite() { node.x } else { 0.0 };
    let y = if node.y.is_finite() { node.y } else { 0.0 };
    let w = if node.w == 0.0 { 150.0 } else { node.w };
    let h = if node.h == 0.0 { 68.0 } else { node.h };
    match port {
        "n" => (x + w / 2.0, y),
        "e" => (x + w, y + h / 2.0),
        "s" => (x + w / 2.0, y + h),
        _ => (x, y + h / 2.0),
    }
}

pub fn orthogonal(from: &Node, to: &Node, from_port: &str, to_port: &str) -> Vec<(f64, f64)> {
    let a = port_point(from, from_port);
    let b = port_point(to, to_port);
    let horizontal =
        (from_port == "e" || from_port == "w") && (to_port == "e" || to_port == "w");
    let vertical = (from_port == "n" || from_port == "s") && (to_port == "n" || to_port == "s");
    if horizontal {
        let mx = (a.0 + b.0) / 2.0;
        return vec![(a.0, a.1), (mx, a.1), (mx, b.1), (b.0, b.1)];
    }
    if vertical {
        let my = (a.1 + b.1) / 2.0;
        return vec![(a.0, a.1), (a.0, my), (b.0, my), (b.0, b.1)];
    }
    vec![(a.0, a.1), (b.0, a.1), (b.0, b.1)]
}

pub fn auto_ports(from: &Node, to: &Node) -> (String, String) {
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

pub fn recompute(diagram: &mut Diagram) {
    let Diagram { nodes, connectors, .. } = diagram;
    for item in connectors.iter_mut() {
        let from = nodes.iter().find(|node| node.id == item.from);
        let to = nodes.iter().find(|node| node.id == item.to);
        let (from_node, to_node) = match (from, to) {
            (Some(a), Some(b)) => (a, b),
            _ => {
                item.path = Vec::new();
                continue;
            }
        };
        let ports = auto_ports(from_node, to_node);
        let from_port = if item.from_port.is_empty() {
            ports.0.clone()
        } else {
            item.from_port.clone()
        };
        let to_port = if item.to_port.is_empty() {
            ports.1.clone()
        } else {
            item.to_port.clone()
        };
        item.path = orthogonal(from_node, to_node, &from_port, &to_port);
    }
}

pub fn path_d(connector: &Connector) -> String {
    if connector.path.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = connector
        .path
        .iter()
        .map(|(x, y)| format!("{} {}", fmt_num(*x), fmt_num(*y)))
        .collect();
    format!("M {}", parts.join(" L "))
}

fn fmt_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn reflow(diagram: &mut Diagram, uid: &mut Uid) {
    diagram.connectors = layout(&diagram.preset, &mut diagram.nodes, uid);
    recompute(diagram);
}

