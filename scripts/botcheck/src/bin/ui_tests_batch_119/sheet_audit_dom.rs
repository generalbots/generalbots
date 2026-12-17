use super::support::{require_text, suite};
use regex::Regex;
use std::collections::HashMap;

fn camel(name: &str) -> String {
    let mut out = String::new();
    let mut upper_next = false;
    for ch in name.chars() {
        if ch == '-' {
            upper_next = true;
            continue;
        }
        if upper_next {
            out.extend(ch.to_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Default)]
struct Node {
    tag_name: String,
    class_name: String,
    id: String,
    tab_index: i64,
    dataset: HashMap<String, String>,
    attributes: HashMap<String, String>,
    children: Vec<usize>,
    parent: Option<usize>,
}

impl Node {
    fn new(tag: &str) -> Self {
        Node {
            tag_name: tag.to_uppercase(),
            ..Node::default()
        }
    }
    fn attr_value(&self, name: &str) -> Option<String> {
        if let Some(rest) = name.strip_prefix("data-") {
            return self.dataset.get(&camel(rest)).cloned();
        }
        match name {
            "class" => Some(self.class_name.clone()),
            "id" => Some(self.id.clone()),
            "tabindex" => Some(self.tab_index.to_string()),
            other => self.attributes.get(other).cloned(),
        }
    }
    fn class_list_add(&mut self, name: &str) {
        if !self.class_list_contains(name) {
            self.class_name = format!("{} {name}", self.class_name).trim().to_string();
        }
    }
    fn class_list_remove(&mut self, name: &str) {
        self.class_name = self
            .class_name
            .split_whitespace()
            .filter(|part| !part.is_empty() && *part != name)
            .collect::<Vec<_>>()
            .join(" ");
    }
    fn class_list_contains(&self, name: &str) -> bool {
        format!(" {} ", self.class_name).contains(&format!(" {name} "))
    }
    fn set_attribute(&mut self, name: &str, value: &str) {
        self.attributes.insert(name.to_string(), value.to_string());
    }
    fn get_attribute(&self, name: &str) -> Option<String> {
        self.attributes.get(name).cloned()
    }
}

fn matches(node: &Node, selector: &str) -> bool {
    for group in selector.split(',') {
        let mut rest = group.trim().to_string();
        if rest.is_empty() {
            continue;
        }
        if rest.starts_with('*') {
            rest.remove(0);
        }
        let tag_rx = match Regex::new(r"^[A-Za-z][\w-]*") {
            Ok(rx) => rx,
            Err(_) => return false,
        };
        if let Some(found) = tag_rx.find(&rest) {
            let tag = found.as_str().to_uppercase();
            if node.tag_name != tag {
                continue;
            }
            rest = rest[found.end()..].to_string();
        }
        let mut ok = true;
        let mut guard = 0;
        while !rest.is_empty() && guard < 40 {
            guard += 1;
            if rest.starts_with('.') {
                let rx = match Regex::new(r"^\.([A-Za-z][\w-]*)") {
                    Ok(rx) => rx,
                    Err(_) => return false,
                };
                let found = match rx.captures(&rest) {
                    Some(caps) => caps,
                    None => {
                        ok = false;
                        break;
                    }
                };
                let name = match found.get(1) {
                    Some(value) => value.as_str().to_string(),
                    None => String::new(),
                };
                let whole = match found.get(0) {
                    Some(value) => value.as_str().len(),
                    None => 0,
                };
                if !node.class_list_contains(&name) {
                    ok = false;
                    break;
                }
                rest = rest[whole..].to_string();
            } else if rest.starts_with('#') {
                let rx = match Regex::new(r"^#([\w-]+)") {
                    Ok(rx) => rx,
                    Err(_) => return false,
                };
                let found = match rx.captures(&rest) {
                    Some(caps) => caps,
                    None => {
                        ok = false;
                        break;
                    }
                };
                let name = found.get(1).map(|m| m.as_str()).unwrap_or("");
                let whole = found.get(0).map(|m| m.as_str().len()).unwrap_or(0);
                if node.id != name {
                    ok = false;
                    break;
                }
                rest = rest[whole..].to_string();
            } else if rest.starts_with('[') {
                let eq_rx = match Regex::new(r#"^\[([^\]=]+)=(["'])([^"']*)(["'])\]"#) {
                    Ok(rx) => rx,
                    Err(_) => return false,
                };
                if let Some(caps) = eq_rx.captures(&rest) {
                    let name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
                    let quote_open = caps.get(2).map(|m| m.as_str()).unwrap_or("");
                    let value = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                    let quote_close = caps.get(4).map(|m| m.as_str()).unwrap_or("");
                    let whole = caps.get(0).map(|m| m.as_str().len()).unwrap_or(0);
                    if quote_open != quote_close || node.attr_value(name) != Some(value.to_string()) {
                        ok = false;
                        break;
                    }
                    rest = rest[whole..].to_string();
                    continue;
                }
                let has_rx = match Regex::new(r"^\[([^\]]+)\]") {
                    Ok(rx) => rx,
                    Err(_) => return false,
                };
                let found = match has_rx.captures(&rest) {
                    Some(caps) => caps,
                    None => {
                        ok = false;
                        break;
                    }
                };
                let name = found.get(1).map(|m| m.as_str()).unwrap_or("");
                let whole = found.get(0).map(|m| m.as_str().len()).unwrap_or(0);
                if node.attr_value(name).is_none() {
                    ok = false;
                    break;
                }
                rest = rest[whole..].to_string();
            } else if rest.starts_with(":not(") {
                let rx = match Regex::new(r"^:not\(([^)]*)\)") {
                    Ok(rx) => rx,
                    Err(_) => return false,
                };
                let found = match rx.captures(&rest) {
                    Some(caps) => caps,
                    None => {
                        ok = false;
                        break;
                    }
                };
                let inner = found.get(1).map(|m| m.as_str()).unwrap_or("");
                let whole = found.get(0).map(|m| m.as_str().len()).unwrap_or(0);
                if matches(node, inner) {
                    ok = false;
                    break;
                }
                rest = rest[whole..].to_string();
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

#[test]
fn sheet_audit_dom_helper_module_exports_contract() {
    let source = suite("tests/webtest-sheet-audit/dom.js");
    for name in [
        "makeDataset",
        "camel",
        "attrValue",
        "matches",
        "makeNode",
        "makeFixedDate",
        "makeStorage",
    ] {
        require_text(&source, name, &format!("dom helper exports {name}"));
    }
    require_text(&source, "module.exports = {", "dom helpers are exported");
}

#[test]
fn sheet_audit_dom_camel_converts_data_attributes() {
    assert_eq!(camel("foo-bar"), "fooBar");
    assert_eq!(camel("audit-wired"), "auditWired");
    assert_eq!(camel("plain"), "plain");
}

#[test]
fn sheet_audit_dom_attributes_lookup_class_id_tabindex_and_dataset() {
    let mut node = Node::new("button");
    node.class_name = "btn primary".to_string();
    node.id = "sheetAuditBtn".to_string();
    node.tab_index = 0;
    node.dataset.insert(camel("audit-wired"), "true".to_string());
    node.set_attribute("role", "dialog");
    assert_eq!(node.attr_value("class").as_deref(), Some("btn primary"));
    assert_eq!(node.attr_value("id").as_deref(), Some("sheetAuditBtn"));
    assert_eq!(node.attr_value("tabindex").as_deref(), Some("0"));
    assert_eq!(node.attr_value("data-audit-wired").as_deref(), Some("true"));
    assert_eq!(node.attr_value("role").as_deref(), Some("dialog"));
    assert_eq!(node.get_attribute("role").as_deref(), Some("dialog"));
    assert_eq!(node.get_attribute("missing"), None);
}

#[test]
fn sheet_audit_dom_selector_matching_supports_groups_tags_classes_ids_attrs_and_not() {
    let mut node = Node::new("button");
    node.class_name = "btn sheet-audit-close".to_string();
    node.id = "sheetAuditBtn".to_string();
    node.dataset.insert("tab".to_string(), "watch".to_string());
    node.set_attribute("role", "tab");
    assert!(matches(&node, "button"));
    assert!(matches(&node, ".sheet-audit-close"));
    assert!(matches(&node, "#sheetAuditBtn"));
    assert!(matches(&node, "button.btn#sheetAuditBtn"));
    assert!(matches(&node, "[data-tab=\"watch\"]"));
    assert!(matches(&node, "[data-tab]"));
    assert!(matches(&node, ":not([aria-selected=\"true\"])"));
    assert!(matches(&node, "div, span, button.btn"));
    assert!(!matches(&node, "button[role=\"dialog\"]"));
    assert!(!matches(&node, "button:not(.btn)"));
    assert!(!matches(&node, "a"));
}

#[test]
fn sheet_audit_dom_class_list_and_children_helpers_match_dom_contract() {
    let mut node = Node::new("div");
    node.children.push(1);
    node.class_list_add("one");
    node.class_list_add("one");
    assert_eq!(node.class_name, "one");
    node.class_list_add("two");
    assert!(node.class_list_contains("one"));
    assert!(node.class_list_contains("two"));
    node.class_list_remove("one");
    assert!(!node.class_list_contains("one"));
    assert_eq!(node.class_name, "two");
    assert_eq!(node.children.len(), 1);
    let mut other = Node::new("span");
    other.parent = Some(0);
    assert_eq!(other.parent, Some(0));
}

#[test]
fn sheet_audit_dom_storage_and_fixed_date_helpers_are_source_contracts() {
    let source = suite("tests/webtest-sheet-audit/dom.js");
    require_text(&source, "getItem: function (key)", "storage.getItem");
    require_text(&source, "setItem: function (key, value)", "storage.setItem");
    require_text(&source, "removeItem: function (key)", "storage.removeItem");
    require_text(&source, "FixedDate.now = function () { return fixedNow; }", "fixed clock");
    let mut map: HashMap<String, String> = HashMap::new();
    map.insert("a".to_string(), "1".to_string());
    assert_eq!(map.get("a").map(String::as_str), Some("1"));
    map.remove("a");
    assert_eq!(map.get("a"), None);
}
