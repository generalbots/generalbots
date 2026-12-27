//! #4850 — shared, dependency-free process-diagram validation and layout.
//!
//! The same source file is compiled by the native server and by the
//! `wasm32-unknown-unknown` leaf crate shipped to the slides Web Worker. Node
//! bounds, explicit user positions and connector port choices produce one
//! deterministic scene; duplicate identities, dangling endpoints, self-loops,
//! invalid ports and non-finite bounds are refused before anything is saved.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const DIAGRAM_VERSION: u32 = 1;
pub const DEFAULT_NODE_W: f64 = 150.0;
pub const DEFAULT_NODE_H: f64 = 68.0;
pub const ORIGIN_X: f64 = 40.0;
pub const ORIGIN_Y: f64 = 56.0;
pub const GAP_X: f64 = 34.0;
pub const MAX_NODES: usize = 200;
pub const MAX_EDGES: usize = 400;
pub const MAX_ID_BYTES: usize = 128;
pub const MAX_LABEL_CHARS: usize = 400;
pub const MAX_ABS_BOUNDS: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Port {
    North,
    East,
    South,
    West,
}

impl Port {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::North => "n",
            Self::East => "e",
            Self::South => "s",
            Self::West => "w",
        }
    }

    /// Rectangle-like DrawingML presets list connection sites top, left,
    /// bottom, right (ECMA-376 Annex D): n=0, w=1, s=2, e=3.
    pub const fn index(self) -> u32 {
        match self {
            Self::North => 0,
            Self::West => 1,
            Self::South => 2,
            Self::East => 3,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "n" | "north" => Some(Self::North),
            "e" | "east" => Some(Self::East),
            "s" | "south" => Some(Self::South),
            "w" | "west" => Some(Self::West),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiagramNodeInput {
    pub id: String,
    pub text: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: f64,
    pub h: f64,
    pub color: Option<String>,
    pub level: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiagramEdgeInput {
    pub id: String,
    pub from: String,
    pub to: String,
    pub from_port: Option<String>,
    pub to_port: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneNode {
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: Option<String>,
    pub level: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub from_port: Port,
    pub to_port: Port,
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub path: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiagramScene {
    pub nodes: Vec<SceneNode>,
    pub edges: Vec<SceneEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagramError {
    InvalidVersion { found: u32 },
    EmptyDiagramId,
    TooManyNodes { count: usize },
    TooManyEdges { count: usize },
    InvalidNodeId { index: usize },
    DuplicateNodeId { id: String },
    InvalidNodeText { id: String },
    InvalidBounds { id: String },
    InvalidEdgeId { index: usize },
    DuplicateEdgeId { id: String },
    DuplicateObjectId { id: String },
    DanglingEdge { edge: String, endpoint: &'static str, target: String },
    SelfLoop { edge: String, node: String },
    InvalidPort { edge: String, endpoint: &'static str, port: String },
    DuplicateDiagramId { id: String },
}

impl DiagramError {
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidVersion { .. } => "unsupported-diagram-version",
            Self::EmptyDiagramId => "empty-diagram-id",
            Self::TooManyNodes { .. } => "too-many-nodes",
            Self::TooManyEdges { .. } => "too-many-edges",
            Self::InvalidNodeId { .. } => "invalid-node-id",
            Self::DuplicateNodeId { .. } => "duplicate-node-id",
            Self::InvalidNodeText { .. } => "invalid-node-text",
            Self::InvalidBounds { .. } => "invalid-bounds",
            Self::InvalidEdgeId { .. } => "invalid-edge-id",
            Self::DuplicateEdgeId { .. } => "duplicate-edge-id",
            Self::DuplicateObjectId { .. } => "duplicate-object-id",
            Self::DanglingEdge { .. } => "dangling-edge",
            Self::SelfLoop { .. } => "self-loop",
            Self::InvalidPort { .. } => "invalid-port",
            Self::DuplicateDiagramId { .. } => "duplicate-diagram-id",
        }
    }
}

impl fmt::Display for DiagramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidVersion { found } => write!(f, "unsupported diagram version {found}"),
            Self::EmptyDiagramId => write!(f, "diagram id must not be empty"),
            Self::TooManyNodes { count } => write!(f, "diagram has too many nodes ({count})"),
            Self::TooManyEdges { count } => write!(f, "diagram has too many connectors ({count})"),
            Self::InvalidNodeId { index } => write!(f, "node {index} has an invalid id"),
            Self::DuplicateNodeId { id } => write!(f, "duplicate node id '{id}'"),
            Self::InvalidNodeText { id } => write!(f, "node '{id}' has invalid text"),
            Self::InvalidBounds { id } => write!(f, "node '{id}' has invalid bounds"),
            Self::InvalidEdgeId { index } => write!(f, "connector {index} has an invalid id"),
            Self::DuplicateEdgeId { id } => write!(f, "duplicate connector id '{id}'"),
            Self::DuplicateObjectId { id } => write!(f, "id '{id}' is used by both a node and a connector"),
            Self::DanglingEdge { edge, endpoint, target } => {
                write!(f, "connector '{edge}' {endpoint} endpoint '{target}' is not in this diagram")
            }
            Self::SelfLoop { edge, node } => write!(f, "connector '{edge}' cannot connect node '{node}' to itself"),
            Self::InvalidPort { edge, endpoint, port } => {
                write!(f, "connector '{edge}' {endpoint} port '{port}' is invalid")
            }
            Self::DuplicateDiagramId { id } => write!(f, "duplicate diagram id '{id}'"),
        }
    }
}

pub fn validate_version(version: u32) -> Result<(), DiagramError> {
    if version == DIAGRAM_VERSION {
        Ok(())
    } else {
        Err(DiagramError::InvalidVersion { found: version })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_BYTES
        && !id.chars().any(char::is_control)
        && !id.trim().is_empty()
}

fn valid_bound(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_ABS_BOUNDS
}

pub fn port_point(node: &SceneNode, port: Port) -> (f64, f64) {
    match port {
        Port::North => (node.x + node.w / 2.0, node.y),
        Port::East => (node.x + node.w, node.y + node.h / 2.0),
        Port::South => (node.x + node.w / 2.0, node.y + node.h),
        Port::West => (node.x, node.y + node.h / 2.0),
    }
}

pub fn auto_ports(from: &SceneNode, to: &SceneNode) -> (Port, Port) {
    let ax = from.x + from.w / 2.0;
    let ay = from.y + from.h / 2.0;
    let bx = to.x + to.w / 2.0;
    let by = to.y + to.h / 2.0;
    if (bx - ax).abs() >= (by - ay).abs() {
        if bx >= ax {
            (Port::East, Port::West)
        } else {
            (Port::West, Port::East)
        }
    } else if by >= ay {
        (Port::South, Port::North)
    } else {
        (Port::North, Port::South)
    }
}

pub fn orthogonal(
    from: &SceneNode,
    to: &SceneNode,
    from_port: Port,
    to_port: Port,
) -> Vec<(f64, f64)> {
    let a = port_point(from, from_port);
    let b = port_point(to, to_port);
    let horizontal = matches!(from_port, Port::East | Port::West)
        && matches!(to_port, Port::East | Port::West);
    let vertical = matches!(from_port, Port::North | Port::South)
        && matches!(to_port, Port::North | Port::South);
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

/// Validates node/edge identities, membership, ports and bounds, then returns
/// the deterministic scene. Explicit user positions are preserved; a missing
/// position falls back to stable insertion-order placement.
pub fn layout_process_graph(
    nodes: &[DiagramNodeInput],
    edges: &[DiagramEdgeInput],
) -> Result<DiagramScene, DiagramError> {
    if nodes.len() > MAX_NODES {
        return Err(DiagramError::TooManyNodes { count: nodes.len() });
    }
    if edges.len() > MAX_EDGES {
        return Err(DiagramError::TooManyEdges { count: edges.len() });
    }

    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    let mut scene_nodes: Vec<SceneNode> = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        if !valid_id(&node.id) {
            return Err(DiagramError::InvalidNodeId { index });
        }
        if node.text.chars().count() > MAX_LABEL_CHARS {
            return Err(DiagramError::InvalidNodeText { id: node.id.clone() });
        }
        if !seen_ids.insert(node.id.clone()) {
            return Err(DiagramError::DuplicateNodeId { id: node.id.clone() });
        }
        if !node.w.is_finite()
            || !node.h.is_finite()
            || node.w <= 0.0
            || node.h <= 0.0
            || node.w > MAX_ABS_BOUNDS
            || node.h > MAX_ABS_BOUNDS
        {
            return Err(DiagramError::InvalidBounds { id: node.id.clone() });
        }
        let auto_x = ORIGIN_X + index as f64 * (DEFAULT_NODE_W + GAP_X);
        let x = match node.x {
            Some(value) if valid_bound(value) => value,
            Some(_) => return Err(DiagramError::InvalidBounds { id: node.id.clone() }),
            None => auto_x,
        };
        let y = match node.y {
            Some(value) if valid_bound(value) => value,
            Some(_) => return Err(DiagramError::InvalidBounds { id: node.id.clone() }),
            None => ORIGIN_Y,
        };
        if !valid_bound(x + node.w) || !valid_bound(y + node.h) {
            return Err(DiagramError::InvalidBounds { id: node.id.clone() });
        }
        scene_nodes.push(SceneNode {
            id: node.id.clone(),
            text: node.text.clone(),
            x,
            y,
            w: node.w,
            h: node.h,
            color: node.color.clone().filter(|color| !color.trim().is_empty()),
            level: node.level,
        });
    }

    let mut node_index: BTreeMap<String, usize> = BTreeMap::new();
    for (index, node) in scene_nodes.iter().enumerate() {
        node_index.insert(node.id.clone(), index);
    }
    let mut seen_edges: BTreeSet<String> = BTreeSet::new();
    let mut scene_edges: Vec<SceneEdge> = Vec::with_capacity(edges.len());
    for (index, edge) in edges.iter().enumerate() {
        if !valid_id(&edge.id) {
            return Err(DiagramError::InvalidEdgeId { index });
        }
        if !seen_edges.insert(edge.id.clone()) {
            return Err(DiagramError::DuplicateEdgeId { id: edge.id.clone() });
        }
        if seen_ids.contains(&edge.id) {
            return Err(DiagramError::DuplicateObjectId { id: edge.id.clone() });
        }
        let Some(&from_index) = node_index.get(edge.from.as_str()) else {
            return Err(DiagramError::DanglingEdge {
                edge: edge.id.clone(),
                endpoint: "from",
                target: edge.from.clone(),
            });
        };
        let Some(&to_index) = node_index.get(edge.to.as_str()) else {
            return Err(DiagramError::DanglingEdge {
                edge: edge.id.clone(),
                endpoint: "to",
                target: edge.to.clone(),
            });
        };
        if edge.from == edge.to {
            return Err(DiagramError::SelfLoop {
                edge: edge.id.clone(),
                node: edge.to.clone(),
            });
        }
        let parse_port = |raw: &Option<String>,
                          endpoint: &'static str|
         -> Result<Option<Port>, DiagramError> {
            match raw.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
                None => Ok(None),
                Some(value) => match Port::parse(value) {
                    Some(port) => Ok(Some(port)),
                    None => Err(DiagramError::InvalidPort {
                        edge: edge.id.clone(),
                        endpoint,
                        port: value.to_string(),
                    }),
                },
            }
        };
        let explicit_from = parse_port(&edge.from_port, "from")?;
        let explicit_to = parse_port(&edge.to_port, "to")?;
        let from_node = &scene_nodes[from_index];
        let to_node = &scene_nodes[to_index];
        let auto = auto_ports(from_node, to_node);
        let from_port = explicit_from.unwrap_or(auto.0);
        let to_port = explicit_to.unwrap_or(auto.1);
        let path = orthogonal(from_node, to_node, from_port, to_port);
        if path.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
            return Err(DiagramError::InvalidBounds { id: edge.id.clone() });
        }
        let start = path.first().copied().unwrap_or((0.0, 0.0));
        let end = path.last().copied().unwrap_or(start);
        scene_edges.push(SceneEdge {
            id: edge.id.clone(),
            from: edge.from.clone(),
            to: edge.to.clone(),
            from_port,
            to_port,
            start,
            end,
            path,
        });
    }

    Ok(DiagramScene {
        nodes: scene_nodes,
        edges: scene_edges,
    })
}
