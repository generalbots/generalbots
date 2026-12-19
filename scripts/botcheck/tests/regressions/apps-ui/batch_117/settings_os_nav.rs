use super::support::{read, require_text};
use regex::Regex;

const NAV: &str = "botui/ui/suite/settings/nav-registry.js";
const NODE_IDS: [&str; 8] = [
    "os-network",
    "os-power",
    "os-display",
    "os-sound",
    "os-keyboard",
    "os-storage-reset",
    "os-users",
    "os-diagnostics",
];

struct Node {
    id: String,
    editions: Vec<String>,
    control: Option<String>,
    scope: String,
}

fn parse_nodes(source: &str) -> Vec<Node> {
    let start = match source.find("var NODES = [") {
        Some(at) => at,
        None => {
            assert!(false, "nav-registry: NODES table missing");
            return Vec::new();
        }
    };
    let end = match source[start..].find("var BY_ID = {};") {
        Some(at) => start + at,
        None => {
            assert!(false, "nav-registry: end of NODES table missing");
            return Vec::new();
        }
    };
    let table = &source[start..end];
    let node_re = match Regex::new(r#"\{\s*id:\s*"([^"]+)"([^}]*)\}"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "node regex: {error}");
            return Vec::new();
        }
    };
    let editions_re = match Regex::new(r#"editions:\s*\[([^\]]*)\]"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "editions regex: {error}");
            return Vec::new();
        }
    };
    let quote_re = match Regex::new(r#""([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "quote regex: {error}");
            return Vec::new();
        }
    };
    let control_re = match Regex::new(r#"control:\s*"([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "control regex: {error}");
            return Vec::new();
        }
    };
    let scope_re = match Regex::new(r#"scope:\s*"([^"]+)""#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "scope regex: {error}");
            return Vec::new();
        }
    };

    let mut nodes: Vec<Node> = Vec::new();
    for caps in node_re.captures_iter(table) {
        let id = match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        let body = match caps.get(2) {
            Some(value) => value.as_str(),
            None => "",
        };
        let mut editions: Vec<String> = Vec::new();
        if let Some(caps) = editions_re.captures(body) {
            if let Some(list) = caps.get(1) {
                for entry in quote_re.captures_iter(list.as_str()) {
                    if let Some(value) = entry.get(1) {
                        editions.push(value.as_str().to_string());
                    }
                }
            }
        }
        let control = control_re
            .captures(body)
            .and_then(|caps| caps.get(1))
            .map(|value| value.as_str().to_string());
        let scope = match scope_re.captures(body).and_then(|caps| caps.get(1)) {
            Some(value) => value.as_str().to_string(),
            None => String::new(),
        };
        nodes.push(Node {
            id,
            editions,
            control,
            scope,
        });
    }
    nodes
}

fn find_node<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    nodes.iter().find(|node| node.id == id)
}

fn is_visible(node: &Node, edition: &str, is_admin: bool) -> bool {
    if !node.editions.iter().any(|value| value == edition) {
        return false;
    }
    if node.control.as_deref() == Some("shell") && edition != "os" && edition != "desktop" {
        return false;
    }
    if node.scope == "admin" && !is_admin {
        return false;
    }
    if node.scope == "admin" {
        return true;
    }
    true
}

#[test]
fn registry_publishes_nodes_and_get_lookup() {
    let nav = read(NAV);
    require_text(&nav, "window.GBNavRegistry = {", "GBNavRegistry is published");
    require_text(&nav, "var NODES = [", "nodes table is an array literal");
    require_text(&nav, "nodes: NODES,", "nodes table is exposed");
    require_text(&nav, "get: function (id) { return BY_ID[id] || null; },", "get lookup is exposed");
    require_text(&nav, "NODES.forEach(function (node) { BY_ID[node.id] = node; });", "BY_ID indexes NODES");
    require_text(&nav, "isVisible: isVisible,", "isVisible is exposed");
}

#[test]
fn eight_os_nodes_are_os_only_shell_controls_admin_scoped() {
    let nav = read(NAV);
    let nodes = parse_nodes(&nav);
    for id in NODE_IDS {
        let node = match find_node(&nodes, id) {
            Some(value) => value,
            None => {
                assert!(false, "node {id} missing from nav registry");
                continue;
            }
        };
        assert_eq!(
            node.editions,
            vec!["os".to_string()],
            "node {id} must be OS-only"
        );
        assert_eq!(
            node.control.as_deref(),
            Some("shell"),
            "node {id} must use the shell control"
        );
        assert_eq!(node.scope, "admin", "node {id} must be admin-scoped");
        assert!(
            is_visible(node, "os", true),
            "node {id} must be visible in the os edition for admins"
        );
        assert!(
            !is_visible(node, "cloud", true),
            "node {id} must be hidden in the cloud edition"
        );
        assert!(
            !is_visible(node, "desktop", true),
            "node {id} must be hidden in the desktop edition"
        );
    }
}
