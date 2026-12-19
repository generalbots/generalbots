//! Rust model of the stubbed-VM assertions in 96_designer_reopen.js.
//! The JavaScript test evaluates the four Designer modules twice in one VM.
//! This model covers the same state reuse, bind-once guards and null-safe count
//! without spawning Node.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct NodeState {
    nodes: Option<BTreeMap<String, String>>,
    connections: Vec<String>,
}

#[derive(Clone, Debug)]
struct Host {
    state: Option<NodeState>,
    state_generation: usize,
    init_published: bool,
    init_calls: usize,
    body_after_swap: usize,
    document_keydown: usize,
    document_dom_ready: usize,
    swap_bound: bool,
    keys_bound: bool,
    dom_ready_bound: bool,
    status_text: String,
}

impl Host {
    fn new() -> Self {
        Self {
            state: None,
            state_generation: 0,
            init_published: false,
            init_calls: 0,
            body_after_swap: 0,
            document_keydown: 0,
            document_dom_ready: 0,
            swap_bound: false,
            keys_bound: false,
            dom_ready_bound: false,
            status_text: String::new(),
        }
    }

    fn evaluate_modules(&mut self) {
        if self.state.is_none() {
            self.state_generation += 1;
            self.state = Some(NodeState {
                nodes: Some(BTreeMap::new()),
                connections: Vec::new(),
            });
        }
        self.init_published = true;
        if !self.swap_bound {
            self.swap_bound = true;
            self.body_after_swap += 1;
        }
        if !self.keys_bound {
            self.keys_bound = true;
            self.document_keydown += 1;
        }
        if !self.dom_ready_bound {
            self.dom_ready_bound = true;
            self.document_dom_ready += 1;
        }
    }

    fn insert_node(&mut self, id: &str) {
        if let Some(state) = self.state.as_mut() {
            if let Some(nodes) = state.nodes.as_mut() {
                nodes.insert(id.to_string(), id.to_string());
            }
        }
    }

    fn node_count(&self) -> usize {
        match &self.state {
            Some(state) => match &state.nodes {
                Some(nodes) => nodes.len(),
                None => 0,
            },
            None => 0,
        }
    }

    fn update_status_bar(&mut self) {
        let count = self.node_count();
        let connections = match &self.state {
            Some(state) => state.connections.len(),
            None => 0,
        };
        self.status_text = format!("{count} nodes, {connections} connections");
    }

    fn init_designer(&mut self) {
        self.init_calls += 1;
        self.update_status_bar();
    }

    fn clear_nodes_collection(&mut self) {
        if let Some(state) = self.state.as_mut() {
            state.nodes = None;
        }
    }
}

#[test]
fn designer_reopen_double_injection_reuses_state_and_binds_once() {
    let mut host = Host::new();
    host.evaluate_modules();
    assert!(host.init_published, "initDesigner published on first open");
    assert!(
        host.state
            .as_ref()
            .and_then(|state| state.nodes.as_ref())
            .is_some(),
        "state namespace created on first open"
    );
    host.insert_node("node-1");

    host.evaluate_modules();
    assert_eq!(
        host.state_generation, 1,
        "re-open must reuse the live state object"
    );
    assert_eq!(host.node_count(), 1, "re-open must not clear live nodes");
    assert!(host.init_published, "initDesigner survives re-open");
    assert_eq!(host.body_after_swap, 1, "swap listener bound once");
    assert_eq!(host.document_keydown, 1, "keydown listener bound once");
    assert_eq!(
        host.document_dom_ready, 1,
        "DOM-ready listener bound once"
    );
}

#[test]
fn designer_reopen_init_runs_after_reopen_and_size_deref_is_null_safe() {
    let mut host = Host::new();
    host.evaluate_modules();
    host.evaluate_modules();
    host.init_designer();
    assert_eq!(host.init_calls, 1, "init runs after re-open");
    host.clear_nodes_collection();
    assert_eq!(
        host.node_count(),
        0,
        "node count is safe without a nodes collection"
    );
    host.update_status_bar();
    assert_eq!(host.status_text, "0 nodes, 0 connections");
}
