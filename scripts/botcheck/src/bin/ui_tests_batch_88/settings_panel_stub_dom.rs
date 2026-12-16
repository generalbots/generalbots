use super::support::{read, require_match, require_text};
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Node {
    tag: String,
    id: String,
    class_name: String,
    attrs: BTreeMap<String, String>,
}

impl Node {
    fn new(tag: &str, id: &str, class_name: &str, attrs: &[(&str, &str)]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in attrs {
            map.insert((*key).to_string(), (*value).to_string());
        }
        if !id.is_empty() {
            map.insert("id".to_string(), id.to_string());
        }
        if !class_name.is_empty() {
            map.insert("class".to_string(), class_name.to_string());
        }
        Self {
            tag: tag.to_uppercase(),
            id: id.to_string(),
            class_name: class_name.to_string(),
            attrs: map,
        }
    }

    fn get_attribute(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
}

fn decode(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn attr_map(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let re = match Regex::new(r#"([a-zA-Z_:][-a-zA-Z0-9_:.]*)(?:="([^"]*)")?"#) {
        Ok(compiled) => compiled,
        Err(_) => return out,
    };
    for capture in re.captures_iter(text) {
        let name = match capture.get(1) {
            Some(value) => value.as_str().to_lowercase(),
            None => continue,
        };
        let value = match capture.get(2) {
            Some(value) => decode(value.as_str()),
            None => String::new(),
        };
        out.insert(name, value);
    }
    out
}

fn parse_selector(selector: &str) -> Option<(Option<String>, Vec<(char, String, Option<String>)>)> {
    let sel = selector.trim();
    if sel.is_empty() {
        return Some((None, Vec::new()));
    }
    let bytes = sel.as_bytes();
    let mut at = 0usize;
    let mut tag = None;
    if bytes[0].is_ascii_alphabetic() {
        let start = at;
        at += 1;
        while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'-') {
            at += 1;
        }
        tag = Some(sel[start..at].to_uppercase());
    }
    let mut parts = Vec::new();
    while at < bytes.len() {
        let marker = bytes[at] as char;
        at += 1;
        match marker {
            '.' | '#' => {
                let start = at;
                while at < bytes.len()
                    && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_' || bytes[at] == b'-')
                {
                    at += 1;
                }
                if start == at {
                    return None;
                }
                parts.push((marker, sel[start..at].to_string(), None));
            }
            '[' => {
                let start = at;
                while at < bytes.len() && bytes[at] != b']' {
                    at += 1;
                }
                if at >= bytes.len() {
                    return None;
                }
                let body = &sel[start..at];
                at += 1;
                let (key, value) = match body.find('=') {
                    Some(eq) => (
                        body[..eq].to_string(),
                        Some(body[eq + 1..].trim_matches('"').to_string()),
                    ),
                    None => (body.to_string(), None),
                };
                parts.push(('=', key.to_lowercase(), value));
            }
            _ => return None,
        }
    }
    Some((tag, parts))
}

fn matches(node: &Node, selector: &str) -> bool {
    let (tag, parts) = match parse_selector(selector) {
        Some(value) => value,
        None => return false,
    };
    if let Some(expected) = tag {
        if node.tag != expected {
            return false;
        }
    }
    let classes: Vec<&str> = node.class_name.split_whitespace().collect();
    for (kind, key, value) in parts {
        match kind {
            '.' => {
                if !classes.iter().any(|name| *name == key.as_str()) {
                    return false;
                }
            }
            '#' => {
                if node.id != key {
                    return false;
                }
            }
            '=' => match (node.get_attribute(&key), value.as_deref()) {
                (Some(_), None) => {}
                (Some(have), Some(expected)) if have == expected => {}
                _ => return false,
            },
            _ => return false,
        }
    }
    true
}

#[test]
fn stub_dom_source_exposes_parser_and_dom_api() {
    let src = read("botui/ui/suite/tests/settings-panel-stub-dom.js");
    for snippet in [
        "function decode(text)",
        "function attrMap(text)",
        "function matches(node, selector)",
        "function descendants(node)",
        "var VOID = { input: 1, br: 1, img: 1, hr: 1, meta: 1, link: 1 };",
        "function element(tag, attrs)",
        "function parseInto(html, parent)",
        "function makeDom()",
        "function flush()",
        "module.exports = { makeDom: makeDom, element: element, flush: flush, matches: matches };",
    ] {
        require_text(&src, snippet, "settings stub helper");
    }
    require_text(&src, "getElementById: function (id)", "stub document id lookup");
    require_text(&src, "querySelectorAll: function (sel)", "stub document querySelectorAll");
    require_text(&src, "createElement: function (tag) { return element(tag, {}); },", "stub createElement");
    require_text(&src, "readyState: \"complete\",", "stub readyState");
    require_text(&src, "setImmediate(tick)", "stub flush scheduling");
    require_text(&src, "var left = 8;", "stub flush rounds");
    require_text(&src, "closest: function (sel)", "stub closest traversal");
    require_text(&src, "dispatch: function (type)", "stub event dispatch");
    require_text(&src, "innerHTML", "stub innerHTML parsing");
    require_text(&src, "removeEventListener: function () {}", "stub event cleanup");
    let consumer = read("botui/ui/suite/tests/webtest-settings-agent-models.js");
    require_text(&consumer, "require(\"./settings-panel-stub-dom.js\")", "consumer loads the stub DOM");
}

#[test]
fn stub_dom_decodes_entities_in_source_order() {
    let src = read("botui/ui/suite/tests/settings-panel-stub-dom.js");
    require_match(
        &src,
        r#"\.replace\(/&lt;/g, "<"\)\.replace\(/&gt;/g, ">"\)"#,
        "decode lt and gt",
    );
    require_text(&src, ".replace(/&quot;/g, '\"').replace(/&#39;/g, \"'\").replace(/&amp;/g, \"&\")", "decode quotes and ampersand");
    assert_eq!(decode("&lt;b&gt;&quot;x&quot;&#39;&amp;"), "<b>\"x\"'&");
    assert_eq!(decode("plain"), "plain");
}

#[test]
fn stub_dom_attr_map_reads_names_and_values() {
    let src = read("botui/ui/suite/tests/settings-panel-stub-dom.js");
    require_text(&src, "/([a-zA-Z_:][-a-zA-Z0-9_:.]*)(?:=\"([^\"]*)\")?/g", "attribute regex");
    require_text(&src, "out[m[1].toLowerCase()] = m[2] == null ? \"\" : decode(m[2]);", "attribute normalization");
    let attrs = attr_map("id=\"main\" class=\"field error\" disabled data-x=\"a&amp;b\"");
    assert_eq!(attrs.get("id").map(String::as_str), Some("main"));
    assert_eq!(attrs.get("class").map(String::as_str), Some("field error"));
    assert_eq!(attrs.get("disabled").map(String::as_str), Some(""));
    assert_eq!(attrs.get("data-x").map(String::as_str), Some("a&b"));
}

#[test]
fn stub_dom_matches_tag_class_id_and_attributes() {
    let src = read("botui/ui/suite/tests/settings-panel-stub-dom.js");
    require_text(&src, "/^([a-zA-Z][a-zA-Z0-9-]*)?((?:\\.[a-zA-Z0-9_-]+|#[a-zA-Z0-9_-]+|\\[[^\\]]+\\])*)$/", "selector grammar");
    require_text(&src, "if (m[1] && node.tagName !== m[1].toUpperCase()) return false;", "tag matching");
    require_text(&src, "(\" \" + node.className + \" \").indexOf(\" \" + part[1] + \" \") < 0", "class matching");
    require_text(&src, "if (part[2] && node.id !== part[2]) return false;", "id matching");
    require_text(&src, "part[4] === undefined ? have == null : String(have) !== part[4]", "attribute matching");

    let node = Node::new(
        "input",
        "name",
        "field error",
        &[("type", "text"), ("data-ready", "")],
    );
    assert!(matches(&node, "input"));
    assert!(matches(&node, ".field"));
    assert!(matches(&node, "input#name.field"));
    assert!(matches(&node, "input[type=\"text\"]"));
    assert!(matches(&node, "[data-ready]"));
    assert!(!matches(&node, "select"));
    assert!(!matches(&node, ".missing"));
    assert!(!matches(&node, "#other"));
    assert!(!matches(&node, "[type=\"number\"]"));
    assert!(!matches(&node, "input["));
}
