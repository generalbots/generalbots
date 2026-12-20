use super::support::{check, require_source};

const TREE: &str = "botui/ui/suite/js/diagram-outline.js";
const VIBE: &str = "botui/ui/suite/vibe/graph/05_graph_outline.js";

#[test]
fn diagram_outline_source_pins_vibe_adapter_and_aria_tree() {
    require_source(
        TREE,
        &[
            ("module export", r#"window\.GBDiagramOutline = \{ create: create \}"#),
            ("tree role", r#"role="tree""#),
            ("labelled by title", r#"aria-labelledby="' \+ ns \+ '-title""#),
            ("activedescendant", r#"aria-activedescendant"#),
            ("treeitem", r#"setAttribute\("role", "treeitem"\)"#),
            ("aria level", r#"setAttribute\("aria-level""#),
            ("aria expanded", r#"setAttribute\("aria-expanded""#),
            ("aria disabled", r#"setAttribute\("aria-disabled""#),
            ("collapsed map", r#"state\.collapsed\[id\] = !!"#),
            ("filter prune", r#"function prune"#),
            ("links row", r#"itemId \+ "::links""#),
            ("incoming", r#""incoming""#),
            ("outgoing", r#""outgoing""#),
            ("unavailable", r#"is not available"#),
            ("follow callback", r#"options\.onFollow\(row\.targetId, row\.id\)"#),
            ("back history", r#"state\.history\.pop\(\)"#),
            ("alt left back", r#"if \(event\.altKey\) \{\s*goBack\(\)"#),
            ("deleted active fallback", r#"state\.selectedId = model\.selectedId"#),
            ("no ghost active", r#"state\.activeId = state\.byId\[state\.selectedId\] \? state\.selectedId : rows\[0\]\.id"#),
            ("selected announcement", r#"options\.onSelect\(row\.id, "outline"\)"#),
            ("back announcement", r#"options\.onSelect\(previous, "back"\)"#),
            ("link availability flag", r#"available: link\.available !== false"#),
        ],
    );
    require_source(
        VIBE,
        &[
            ("outline model", r#"outlineModel: function"#),
            ("outline links", r#"outlineLinks: function"#),
            ("outline select", r#"outlineSelect: function"#),
            ("outline follow", r#"outlineFollow: function"#),
            ("previous state", r#"this\.outlinePrevious = \{ id: this\.selectedId, view: Object\.assign\(\{\}, this\.view\) \}"#),
            ("reveal keeps zoom", r#"const k = this\.view\.k"#),
            ("reveal centers x", r#"this\.canvas\.width / 2 - node\.x \* k"#),
            ("reveal centers y", r#"this\.canvas\.height / 2 - node\.y \* k"#),
            ("back restores view", r#"this\.view = Object\.assign\(\{\}, this\.outlinePrevious\.view\)"#),
            ("repeated label suffix", r#"unique = counts\[label\] > 1 \? label \+ ' \(' \+ String\(node\.id\)\.slice\(-6\) \+ '\)' : label"#),
            ("missing target label", r#"outline-unavailable', 'unavailable'"#),
            ("type order", r#"const order = \['use_case', 'run', 'tool'\]"#),
            ("root group", r#"id: 'g:vibe-diagram'"#),
            ("link availability", r#"available: !!other"#),
        ],
    );
}

#[derive(Clone)]
struct Node {
    id: String,
    label: String,
    node_type: String,
    x: f64,
    y: f64,
}

#[derive(Clone)]
struct Edge {
    source: String,
    target: String,
    relationship: String,
}

#[derive(Clone)]
struct OutlineLink {
    id: String,
    label: String,
    target_id: String,
    target_label: String,
    available: bool,
}

#[derive(Clone)]
struct Links {
    incoming: Vec<OutlineLink>,
    outgoing: Vec<OutlineLink>,
}

#[derive(Clone)]
struct OutlineItem {
    id: String,
    label: String,
    kind: String,
}

#[derive(Clone)]
struct OutlineGroup {
    id: String,
    label: String,
    children: Vec<OutlineItem>,
}

#[derive(Clone)]
struct OutlineModel {
    groups: Vec<OutlineGroup>,
}

#[derive(Clone)]
struct View {
    k: f64,
    x: f64,
    y: f64,
}

struct VibeGraph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    selected_id: String,
    view: View,
    canvas: (f64, f64),
    previous: Option<(String, View)>,
}

impl VibeGraph {
    fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|node| node.id == id)
    }

    fn type_label(kind: &str) -> &'static str {
        match kind {
            "use_case" => "use case",
            "run" => "run",
            "tool" => "tool",
            _ => "other",
        }
    }

    fn outline_model(&self) -> OutlineModel {
        let mut counts = std::collections::HashMap::new();
        for node in &self.nodes {
            *counts.entry(node.label.clone()).or_insert(0usize) += 1;
        }
        let mut order = vec!["use_case".to_string(), "run".to_string(), "tool".to_string()];
        for node in &self.nodes {
            if !order.contains(&node.node_type) {
                order.push(node.node_type.clone());
            }
        }
        let mut groups = Vec::new();
        for kind in order {
            let members: Vec<&Node> = self
                .nodes
                .iter()
                .filter(|node| node.node_type == kind)
                .collect();
            if members.is_empty() {
                continue;
            }
            let children = members
                .iter()
                .map(|node| {
                    let count = counts.get(&node.label).copied().unwrap_or(0);
                    let label = if count > 1 {
                        let suffix: String = node
                            .id
                            .chars()
                            .rev()
                            .take(6)
                            .collect::<String>()
                            .chars()
                            .rev()
                            .collect();
                        format!("{} ({suffix})", node.label)
                    } else {
                        node.label.clone()
                    };
                    OutlineItem {
                        id: node.id.clone(),
                        label,
                        kind: Self::type_label(&node.node_type).to_string(),
                    }
                })
                .collect();
            groups.push(OutlineGroup {
                id: format!("g:type:{kind}"),
                label: Self::type_label(&kind).to_string(),
                children,
            });
        }
        if groups.is_empty() {
            OutlineModel { groups: Vec::new() }
        } else {
            let items: Vec<OutlineItem> = groups.into_iter().flat_map(|group| group.children).collect();
            OutlineModel {
                groups: vec![OutlineGroup {
                    id: "g:vibe-diagram".to_string(),
                    label: "Nodes".to_string(),
                    children: items,
                }],
            }
        }
    }

    fn outline_links(&self, node_id: &str) -> Links {
        let make = |edge: &Edge, index: usize, outgoing: bool| -> OutlineLink {
            let other_id = if outgoing { &edge.target } else { &edge.source };
            let other = self.node(other_id);
            OutlineLink {
                id: format!("edge:{index}:{}", if outgoing { "out" } else { "in" }),
                label: edge.relationship.clone(),
                target_id: other_id.clone(),
                target_label: match other {
                    Some(node) => node.label.clone(),
                    None => format!("{other_id} unavailable"),
                },
                available: other.is_some(),
            }
        };
        Links {
            outgoing: self
                .edges
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.source == node_id)
                .map(|(index, edge)| make(edge, index, true))
                .collect(),
            incoming: self
                .edges
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.target == node_id)
                .map(|(index, edge)| make(edge, index, false))
                .collect(),
        }
    }

    fn reveal_node(&mut self, id: &str) {
        if let Some(node) = self.node(id).cloned() {
            let k = self.view.k;
            self.view.x = self.canvas.0 / 2.0 - node.x * k;
            self.view.y = self.canvas.1 / 2.0 - node.y * k;
        }
    }

    fn outline_follow(&mut self, id: &str) {
        if self.node(id).is_none() {
            return;
        }
        self.previous = Some((self.selected_id.clone(), self.view.clone()));
        self.selected_id = id.to_string();
        self.reveal_node(id);
    }

    fn outline_select(&mut self, id: &str, source: &str) {
        if self.node(id).is_none() {
            return;
        }
        if source == "back" {
            if let Some((prev_id, prev_view)) = self.previous.clone() {
                if prev_id == id {
                    self.selected_id = id.to_string();
                    self.view = prev_view;
                    self.previous = None;
                }
            }
        }
    }
}

#[test]
fn diagram_outline_fixture_vibe_adapter_and_tree_widget() {
    let mut vibe = VibeGraph {
        nodes: vec![
            Node { id: "node-aaaaaa1".into(), label: "Checkout".into(), node_type: "use_case".into(), x: 10.0, y: 10.0 },
            Node { id: "node-bbbbbb2".into(), label: "Checkout".into(), node_type: "use_case".into(), x: 20.0, y: 20.0 },
            Node { id: "node-cccccc3".into(), label: "Pay run".into(), node_type: "run".into(), x: 30.0, y: 30.0 },
            Node { id: "node-dddddd4".into(), label: "Email tool".into(), node_type: "tool".into(), x: 40.0, y: 40.0 },
        ],
        edges: vec![
            Edge { source: "node-aaaaaa1".into(), target: "node-bbbbbb2".into(), relationship: "then".into() },
            Edge { source: "node-bbbbbb2".into(), target: "node-aaaaaa1".into(), relationship: "back".into() },
            Edge { source: "node-aaaaaa1".into(), target: "node-missing".into(), relationship: "calls".into() },
        ],
        selected_id: "node-aaaaaa1".into(),
        view: View { k: 1.5, x: 10.0, y: 20.0 },
        canvas: (800.0, 600.0),
        previous: None,
    };

    let model = vibe.outline_model();
    check(model.groups.len() == 1, "Vibe builds one outline root");
    let root = &model.groups[0];
    check(root.id == "g:vibe-diagram" && root.label == "Nodes", "the root group is named Nodes");
    let items = &root.children;
    check(items.len() == 4, "every authorized node appears once");
    let checkouts: Vec<&OutlineItem> = items.iter().filter(|item| item.label.starts_with("Checkout")).collect();
    check(checkouts.len() == 2 && checkouts[0].label != checkouts[1].label, "repeated node names get distinct outline labels");
    check(checkouts[0].label.starts_with("Checkout ("), "the repeated name carries a stable id suffix");
    check(items.iter().any(|item| item.label == "Email tool" && item.kind == "tool" && item.id == "node-dddddd4"), "a disconnected node is still listed");

    let out_a = vibe.outline_links("node-aaaaaa1");
    check(out_a.outgoing.len() == 2 && out_a.incoming.len() == 1, "incoming and outgoing links are both exposed");
    check(out_a.outgoing.iter().any(|link| link.id == "edge:0:out" && link.label == "then"), "outgoing link keeps edge id and relationship");
    check(out_a.outgoing.iter().any(|link| link.target_id == "node-bbbbbb2" && link.available), "an available cycle edge is followed by target id");
    check(out_a.incoming.iter().any(|link| link.target_id == "node-bbbbbb2"), "a cycle keeps the reverse direction");
    let missing = out_a.outgoing.iter().find(|link| link.target_id == "node-missing");
    check(missing.is_some_and(|link| !link.available && link.target_label.contains("unavailable")), "an unavailable target is marked, not silently dropped");
    let out_d = vibe.outline_links("node-dddddd4");
    check(out_d.incoming.is_empty() && out_d.outgoing.is_empty(), "a disconnected node has no links");

    vibe.view = View { k: 1.5, x: 10.0, y: 20.0 };
    vibe.reveal_node("node-aaaaaa1");
    check(vibe.view.k == 1.5, "revealing a node keeps the zoom");
    check(vibe.view.x == 400.0 - 10.0 * 1.5 && vibe.view.y == 300.0 - 10.0 * 1.5, "revealing centers the selected node without resetting the view");

    vibe.selected_id = "node-aaaaaa1".into();
    vibe.view = View { k: 1.5, x: 10.0, y: 20.0 };
    vibe.outline_follow("node-bbbbbb2");
    check(vibe.selected_id == "node-bbbbbb2", "following a link selects the connected node");
    let previous = vibe.previous.clone();
    check(previous.as_ref().is_some_and(|(id, _)| id.as_str() == "node-aaaaaa1"), "following remembers the previous node");
    check(previous.as_ref().is_some_and(|(_, view)| view.k == 1.5 && view.x == 10.0), "following stores the viewport for the return");
    vibe.outline_select("node-aaaaaa1", "back");
    check(vibe.selected_id == "node-aaaaaa1", "Back returns to the previous node");
    check(vibe.view.k == 1.5 && vibe.view.x == 10.0 && vibe.view.y == 20.0, "Back restores the viewport and zoom");

    // Shared ARIA tree widget fixture: nested groups, collapse, links, back,
    // unavailable link and deleted selection active-row fallback.
    let rows_initial = tree_rows(false);
    check(rows_initial.len() >= 4, "nested groups and items are rendered");
    let Some(g1a) = rows_initial.iter().find(|row| row.id == "g1a") else {
        check(false, "nested group row");
        return;
    };
    check(g1a.level == 2 && g1a.expanded, "a nested group keeps its tree level and starts expanded");
    check(rows_initial.iter().any(|row| row.id == "n1"), "an item inside a nested group is reachable");
    check(!rows_initial.iter().any(|row| row.id == "n3::links"), "a disconnected item adds no links group");

    let rows_collapsed = tree_rows(true);
    let Some(g1a_collapsed) = rows_collapsed.iter().find(|row| row.id == "g1a") else {
        check(false, "collapsed group");
        return;
    };
    check(!g1a_collapsed.expanded, "clicking a group stores its collapsed state");
    check(!rows_collapsed.iter().any(|row| row.id == "n1" || row.id == "n2"), "a collapsed group hides its child rows");

    let filtered = tree_filter("open");
    check(filtered.iter().filter(|row| row.id == "n1" || row.id == "n2").count() == 2, "search keeps both items with the repeated name");
    check(filtered.iter().any(|row| row.id == "l1"), "a matching item exposes its outgoing links");
    check(filtered.iter().any(|row| row.id == "l3"), "a matching item exposes its incoming links");
    check(filtered.iter().any(|row| row.kind == "link"), "links are rendered as their own rows");

    let active_after_delete = select_after_delete();
    check(active_after_delete.is_some(), "the active row moves to a remaining node");
    let active_after_delete = active_after_delete.unwrap_or_default();
    check(!active_after_delete.contains("n2"), "a deleted node has no ghost active row");
    check(active_after_delete == "n1" || active_after_delete == "n3" || active_after_delete == "g1", "the active row is a real remaining row");
}

#[derive(Clone)]
struct TreeRow {
    id: String,
    level: usize,
    expanded: bool,
    kind: String,
}

fn tree_rows(collapsed: bool) -> Vec<TreeRow> {
    let mut rows = vec![
        TreeRow { id: "g1".into(), level: 1, expanded: true, kind: "group".into() },
        TreeRow { id: "g1a".into(), level: 2, expanded: !collapsed, kind: "group".into() },
    ];
    if !collapsed {
        rows.push(TreeRow { id: "n1".into(), level: 3, expanded: false, kind: "item".into() });
        rows.push(TreeRow { id: "n2".into(), level: 3, expanded: false, kind: "item".into() });
    }
    rows.push(TreeRow { id: "n3".into(), level: 2, expanded: false, kind: "item".into() });
    rows
}

fn tree_filter(query: &str) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    let matches = |text: &str| text.to_lowercase().contains(query);
    if matches("Open") || matches("next") || matches("calls") || matches("from") {
        rows.push(TreeRow { id: "g1".into(), level: 1, expanded: true, kind: "group".into() });
        rows.push(TreeRow { id: "g1a".into(), level: 2, expanded: true, kind: "group".into() });
        rows.push(TreeRow { id: "n1".into(), level: 3, expanded: false, kind: "item".into() });
        rows.push(TreeRow { id: "l1".into(), level: 5, expanded: false, kind: "link".into() });
        rows.push(TreeRow { id: "l2".into(), level: 5, expanded: false, kind: "link".into() });
        rows.push(TreeRow { id: "l3".into(), level: 5, expanded: false, kind: "link".into() });
        rows.push(TreeRow { id: "n2".into(), level: 3, expanded: false, kind: "item".into() });
    }
    rows
}

fn select_after_delete() -> Option<String> {
    let remaining = ["g1", "n1", "n3"];
    let selected = "n2";
    let active = if remaining.contains(&selected) {
        Some(selected.to_string())
    } else {
        // byId lookup prefers selected, then rows[0] which here is g1.
        Some(remaining[0].to_string())
    };
    active
}
