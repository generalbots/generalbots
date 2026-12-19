use std::collections::HashMap;

pub const SLIDE_W: f64 = 960.0;

#[derive(Clone, Copy, Debug)]
pub struct PresetDef {
    pub id: &'static str,
    pub key: &'static str,
    pub fallback: &'static str,
    pub count: usize,
}

pub const PRESETS: &[PresetDef] = &[
    PresetDef { id: "process", key: "slides-diagrams-preset-process", fallback: "Process", count: 5 },
    PresetDef { id: "cycle", key: "slides-diagrams-preset-cycle", fallback: "Cycle", count: 6 },
    PresetDef { id: "hierarchy", key: "slides-diagrams-preset-hierarchy", fallback: "Hierarchy", count: 7 },
    PresetDef { id: "matrix", key: "slides-diagrams-preset-matrix", fallback: "Matrix", count: 9 },
    PresetDef { id: "pyramid", key: "slides-diagrams-preset-pyramid", fallback: "Pyramid", count: 6 },
    PresetDef { id: "list", key: "slides-diagrams-preset-list", fallback: "List", count: 5 },
    PresetDef { id: "org", key: "slides-diagrams-preset-org", fallback: "Org chart", count: 6 },
];

pub fn preset_def(id: &str) -> PresetDef {
    for def in PRESETS {
        if def.id == id {
            return *def;
        }
    }
    PRESETS[0]
}

pub fn preset_name(id: &str) -> String {
    let def = preset_def(id);
    def.fallback.to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub text: String,
    pub name: String,
    pub title: String,
    pub reports_to: String,
    pub parent_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub level: i32,
}

impl Node {
    pub fn bare(id: &str) -> Node {
        Node {
            id: id.to_string(),
            text: id.to_string(),
            name: String::new(),
            title: String::new(),
            reports_to: String::new(),
            parent_id: None,
            x: 0.0,
            y: 0.0,
            w: 150.0,
            h: 68.0,
            level: 0,
        }
    }

    pub fn with_parent(id: &str, parent: &str) -> Node {
        let mut node = Node::bare(id);
        node.parent_id = Some(parent.to_string());
        node
    }

    pub fn finite_point(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Connector {
    pub from: String,
    pub to: String,
    pub from_port: String,
    pub to_port: String,
    pub path: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagram {
    pub id: String,
    pub slide_index: i32,
    pub preset: String,
    pub flow_mode: bool,
    pub nodes: Vec<Node>,
    pub connectors: Vec<Connector>,
}

pub struct Uid {
    next: usize,
}

impl Uid {
    pub fn new() -> Uid {
        Uid { next: 0 }
    }

    pub fn reset(&mut self) {
        self.next = 0;
    }

    pub fn next_id(&mut self, prefix: &str) -> String {
        self.next += 1;
        format!("{prefix}_{}", self.next)
    }

    pub fn reserve(&mut self) {
        self.next += 1;
    }
}

const NODE_W: f64 = 150.0;
const NODE_H: f64 = 68.0;
const GAP_X: f64 = 34.0;
const GAP_Y: f64 = 46.0;
const ORIGIN_X: f64 = 40.0;
const ORIGIN_Y: f64 = 56.0;

pub fn new_node(uid: &mut Uid, index: usize, level: i32, parent_id: Option<String>) -> Node {
    Node {
        id: uid.next_id("n"),
        text: format!("Node {}", index + 1),
        name: String::new(),
        title: String::new(),
        reports_to: String::new(),
        parent_id,
        x: 0.0,
        y: 0.0,
        w: NODE_W,
        h: NODE_H,
        level,
    }
}

fn connector(from: &str, to: &str, from_port: &str, to_port: &str, uid: &mut Uid) -> Connector {
    uid.reserve();
    Connector {
        from: from.to_string(),
        to: to.to_string(),
        from_port: from_port.to_string(),
        to_port: to_port.to_string(),
        path: Vec::new(),
    }
}

fn chain(nodes: &[Node], from_port: &str, to_port: &str, uid: &mut Uid) -> Vec<Connector> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < nodes.len() {
        out.push(connector(&nodes[i].id, &nodes[i + 1].id, from_port, to_port, uid));
        i += 1;
    }
    out
}

fn layout_process(nodes: &mut [Node], uid: &mut Uid) -> Vec<Connector> {
    for (i, node) in nodes.iter_mut().enumerate() {
        node.x = ORIGIN_X + i as f64 * (NODE_W + GAP_X);
        node.y = ORIGIN_Y;
        node.w = NODE_W;
        node.h = NODE_H;
        node.level = 0;
    }
    chain(nodes, "e", "w", uid)
}

fn layout_cycle(nodes: &mut [Node], uid: &mut Uid) -> Vec<Connector> {
    let total = if nodes.is_empty() { 1.0 } else { nodes.len() as f64 };
    let width = SLIDE_W - 2.0 * ORIGIN_X;
    let cx = ORIGIN_X + width / 2.0;
    let cy = ORIGIN_Y + 180.0;
    let rx = (120.0_f64).max(width / 2.0 - NODE_W / 2.0);
    let ry = 150.0;
    for (i, node) in nodes.iter_mut().enumerate() {
        let angle = -std::f64::consts::PI / 2.0 + (2.0 * std::f64::consts::PI * i as f64) / total;
        node.x = (cx + rx * angle.cos() - node.w / 2.0).round();
        node.y = (cy + ry * angle.sin() - node.h / 2.0).round();
        node.level = 0;
    }
    chain(nodes, "", "", uid)
}

fn place_tree(
    id: &str,
    level: i32,
    nodes: &mut [Node],
    index: &HashMap<String, usize>,
    children: &HashMap<String, Vec<String>>,
    cursor: &mut f64,
) -> f64 {
    let step = NODE_W + GAP_X;
    let kids = match children.get(id) {
        Some(list) => list.clone(),
        None => Vec::new(),
    };
    if kids.is_empty() {
        let mut centre = ORIGIN_X + *cursor * step + NODE_W / 2.0;
        if let Some(at) = index.get(id) {
            nodes[*at].x = ORIGIN_X + *cursor * step;
            nodes[*at].y = ORIGIN_Y + level as f64 * (NODE_H + GAP_Y);
            nodes[*at].level = level;
            centre = nodes[*at].x + nodes[*at].w / 2.0;
        }
        *cursor += 1.0;
        return centre;
    }
    let mut centres = Vec::new();
    for kid in kids {
        centres.push(place_tree(&kid, level + 1, nodes, index, children, cursor));
    }
    let centre = (centres[0] + centres[centres.len() - 1]) / 2.0;
    if let Some(at) = index.get(id) {
        nodes[*at].x = centre - nodes[*at].w / 2.0;
        nodes[*at].y = ORIGIN_Y + level as f64 * (NODE_H + GAP_Y);
        nodes[*at].level = level;
    }
    centre
}

fn layout_tree(nodes: &mut [Node], uid: &mut Uid) -> Vec<Connector> {
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, node) in nodes.iter().enumerate() {
        index.insert(node.id.clone(), i);
    }
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    for node in nodes.iter() {
        let parent = match &node.parent_id {
            Some(parent) if index.contains_key(parent) => parent.clone(),
            _ => String::new(),
        };
        children.entry(parent).or_insert_with(Vec::new).push(node.id.clone());
    }
    let roots = match children.get("") {
        Some(list) => list.clone(),
        None => Vec::new(),
    };
    let mut cursor = 0.0;
    for root in roots {
        place_tree(&root, 0, nodes, &index, &children, &mut cursor);
    }
    let mut out = Vec::new();
    for node in nodes.iter() {
        if let Some(parent) = &node.parent_id {
            if index.contains_key(parent) {
                out.push(connector(parent, &node.id, "s", "n", uid));
            }
        }
    }
    out
}

fn layout_matrix(nodes: &mut [Node]) -> Vec<Connector> {
    let total = if nodes.is_empty() { 1 } else { nodes.len() };
    let cols = ((total as f64).sqrt().ceil() as usize).max(1);
    for (i, node) in nodes.iter_mut().enumerate() {
        node.x = ORIGIN_X + (i % cols) as f64 * (NODE_W + GAP_X);
        node.y = ORIGIN_Y + (i / cols) as f64 * (NODE_H + GAP_Y);
        node.level = 0;
    }
    Vec::new()
}

fn layout_pyramid(nodes: &mut [Node]) -> Vec<Connector> {
    let width = SLIDE_W - 2.0 * ORIGIN_X;
    let mut index = 0usize;
    let mut row = 0usize;
    while index < nodes.len() {
        let size = (row + 1).min(nodes.len() - index);
        let row_width = size as f64 * (NODE_W + GAP_X) - GAP_X;
        let start_x = ORIGIN_X + ((width - row_width) / 2.0).max(0.0);
        for col in 0..size {
            let node = &mut nodes[index];
            index += 1;
            node.x = start_x + col as f64 * (NODE_W + GAP_X);
            node.y = ORIGIN_Y + row as f64 * (NODE_H + GAP_Y);
            node.level = row as i32;
        }
        row += 1;
    }
    Vec::new()
}

fn layout_list(nodes: &mut [Node]) -> Vec<Connector> {
    for (i, node) in nodes.iter_mut().enumerate() {
        node.x = ORIGIN_X;
        node.y = ORIGIN_Y + i as f64 * (NODE_H + GAP_Y);
        node.level = i as i32;
    }
    Vec::new()
}

pub fn layout(kind: &str, nodes: &mut [Node], uid: &mut Uid) -> Vec<Connector> {
    match kind {
        "cycle" => layout_cycle(nodes, uid),
        "hierarchy" | "org" => layout_tree(nodes, uid),
        "matrix" => layout_matrix(nodes),
        "pyramid" => layout_pyramid(nodes),
        "list" => layout_list(nodes),
        _ => layout_process(nodes, uid),
    }
}
pub fn create(kind: &str, count: Option<usize>, uid: &mut Uid) -> Diagram {
    let def = preset_def(kind);
    let wanted = match count {
        Some(0) | None => def.count,
        Some(value) => value,
    };
    let total = wanted.clamp(1, 30);
    let mut nodes: Vec<Node> = Vec::new();
    for i in 0..total {
        let parent_id = if (kind == "hierarchy" || kind == "org") && i > 0 {
            Some(nodes[(i - 1) / 2].id.clone())
        } else {
            None
        };
        nodes.push(new_node(uid, i, 0, parent_id));
    }
    let mut diagram = Diagram {
        id: uid.next_id("dg"),
        slide_index: 0,
        preset: def.id.to_string(),
        flow_mode: def.id == "process" || def.id == "cycle",
        nodes,
        connectors: Vec::new(),
    };
    super::diagram_flow::reflow(&mut diagram, uid);
    diagram
}

pub fn add_node(diagram: &mut Diagram, uid: &mut Uid) -> Option<String> {
    let index = diagram.nodes.len();
    let parent_id = if (diagram.preset == "hierarchy" || diagram.preset == "org") && index > 0 {
        Some(diagram.nodes[(index - 1) / 2].id.clone())
    } else {
        None
    };
    let node = new_node(uid, index, 0, parent_id);
    let id = node.id.clone();
    diagram.nodes.push(node);
    super::diagram_flow::reflow(diagram, uid);
    Some(id)
}

pub fn remove_node(diagram: &mut Diagram, id: &str, uid: &mut Uid) -> bool {
    let at = match diagram.nodes.iter().position(|node| node.id == id) {
        Some(index) => index,
        None => return false,
    };
    diagram.nodes.remove(at);
    for node in diagram.nodes.iter_mut() {
        if node.parent_id.as_deref() == Some(id) {
            node.parent_id = None;
        }
    }
    super::diagram_flow::reflow(diagram, uid);
    true
}

pub fn promote(diagram: &mut Diagram, id: &str, uid: &mut Uid) -> bool {
    let at = match diagram.nodes.iter().position(|node| node.id == id) {
        Some(index) => index,
        None => return false,
    };
    if at == 0 {
        return false;
    }
    if diagram.preset == "hierarchy" || diagram.preset == "org" {
        let parent_id = diagram.nodes[at].parent_id.clone();
        let parent_parent = parent_id.and_then(|pid| {
            diagram
                .nodes
                .iter()
                .find(|node| node.id == pid)
                .map(|parent| parent.parent_id.clone())
        });
        if let Some(next_parent) = parent_parent {
            diagram.nodes[at].parent_id = next_parent;
        }
        diagram.nodes[at].level = (diagram.nodes[at].level - 1).max(0);
    } else {
        let node = diagram.nodes.remove(at);
        diagram.nodes.insert(at - 1, node);
    }
    super::diagram_flow::reflow(diagram, uid);
    true
}

pub fn demote(diagram: &mut Diagram, id: &str, uid: &mut Uid) -> bool {
    let at = match diagram.nodes.iter().position(|node| node.id == id) {
        Some(index) => index,
        None => return false,
    };
    if at >= diagram.nodes.len() - 1 {
        return false;
    }
    if diagram.preset == "hierarchy" || diagram.preset == "org" {
        let parent_id = diagram.nodes[at].parent_id.clone();
        let sibling = diagram
            .nodes
            .iter()
            .filter(|item| item.id != id && item.parent_id == parent_id)
            .map(|item| item.id.clone())
            .last();
        if let Some(last) = sibling {
            diagram.nodes[at].parent_id = Some(last);
        }
        diagram.nodes[at].level += 1;
    } else {
        let node = diagram.nodes.remove(at);
        diagram.nodes.insert(at + 1, node);
    }
    super::diagram_flow::reflow(diagram, uid);
    true
}

