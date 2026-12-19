//! Quick-part simulation for the docs-nav port (#2485).

use regex::{Captures, Regex};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct QuickPart {
    pub id: String,
    pub name: String,
    pub shortcut: String,
    pub content: String,
    pub version: u32,
}

fn builtin_parts() -> Vec<QuickPart> {
    vec![
        QuickPart {
            id: "qp-liability".to_string(),
            name: "Liability clause".to_string(),
            shortcut: "/liability".to_string(),
            content: "<p>The parties agree that liability shall be limited to {{amount}}.</p>".to_string(),
            version: 1,
        },
        QuickPart {
            id: "qp-signature".to_string(),
            name: "Signature block".to_string(),
            shortcut: "/signature".to_string(),
            content: "<p>Sincerely,<br/>{{name}}<br/>{{title}}</p>".to_string(),
            version: 1,
        },
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuickPartNode {
    pub linked: bool,
    pub part_id: Option<String>,
    pub version: Option<u32>,
    pub values: BTreeMap<String, String>,
    pub html: String,
    pub classes: Vec<String>,
}

pub fn quick_part_variables(content: &str) -> Vec<String> {
    let rx = match Regex::new(r"\{\{\s*([\w.-]+)\s*\}\}") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "quick-part variable regex: {error}");
            return Vec::new();
        }
    };
    let mut found: Vec<String> = Vec::new();
    for caps in rx.captures_iter(content) {
        let name = match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => continue,
        };
        if !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

pub fn fill_quick_part_variables(content: &str, values: &BTreeMap<String, String>) -> String {
    let rx = match Regex::new(r"\{\{\s*([\w.-]+)\s*\}\}") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "quick-part fill regex: {error}");
            return content.to_string();
        }
    };
    rx.replace_all(content, |caps: &Captures| {
        let whole = match caps.get(0) {
            Some(value) => value.as_str(),
            None => "",
        };
        let name = match caps.get(1) {
            Some(value) => value.as_str(),
            None => return whole.to_string(),
        };
        match values.get(name) {
            Some(value) => value.clone(),
            None => whole.to_string(),
        }
    })
    .into_owned()
}

pub fn reconcile_quick_part_styles(html: &str) -> String {
    let mut out = html.to_string();
    let patterns = [
        r#"\s+style\s*=\s*"[^"]*""#,
        r#"\s+style\s*=\s*'[^']*'"#,
        r#"\s+on[a-zA-Z]+\s*=\s*"[^"]*""#,
        r#"\s+on[a-zA-Z]+\s*=\s*'[^']*'"#,
    ];
    for pattern in patterns {
        let rx = match Regex::new(pattern) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "reconcile regex {pattern}: {error}");
                continue;
            }
        };
        out = rx.replace_all(&out, "").into_owned();
    }
    out
}

fn strip_tags(html: &str) -> String {
    let rx = match Regex::new(r"<[^>]+>") {
        Ok(value) => value,
        Err(_) => return html.to_string(),
    };
    rx.replace_all(html, "").into_owned()
}

pub struct QuickPartWorld {
    pub parts: Vec<QuickPart>,
    pub nodes: Vec<QuickPartNode>,
    pub tr_keys: Vec<String>,
    pub bound: bool,
    pub listeners_keydown: usize,
    pub saves: usize,
}

impl QuickPartWorld {
    pub fn new() -> Self {
        QuickPartWorld {
            parts: builtin_parts(),
            nodes: Vec::new(),
            tr_keys: Vec::new(),
            bound: true,
            listeners_keydown: 2,
            saves: 0,
        }
    }

    pub fn quick_parts(&self) -> Vec<QuickPart> {
        self.parts.clone()
    }

    pub fn library_rows(&self) -> Vec<String> {
        self.parts.iter().map(|part| part.id.clone()).collect()
    }

    pub fn insert_quick_part(
        &mut self,
        id: &str,
        as_link: bool,
        values: BTreeMap<String, String>,
    ) -> bool {
        let part = match self.parts.iter().find(|item| item.id == id) {
            Some(value) => value.clone(),
            None => {
                self.tr_keys.push("docs-qp-empty".to_string());
                return false;
            }
        };
        let html = reconcile_quick_part_styles(&fill_quick_part_variables(&part.content, &values));
        let (linked, part_id, version, stored_values, classes) = if as_link {
            (
                true,
                Some(part.id.clone()),
                Some(part.version),
                values,
                vec!["gb-quickpart".to_string(), "gb-quickpart-linked".to_string()],
            )
        } else {
            (false, None, None, BTreeMap::new(), vec!["gb-quickpart".to_string()])
        };
        self.nodes.push(QuickPartNode { linked, part_id, version, values: stored_values, html, classes });
        self.saves += 1;
        self.tr_keys.push(if as_link {
            "docs-qp-inserted-linked".to_string()
        } else {
            "docs-qp-inserted-copy".to_string()
        });
        true
    }

    pub fn update_quick_part(&mut self, id: &str, content: &str, propagate: bool) -> bool {
        let index = match self.parts.iter().position(|item| item.id == id) {
            Some(value) => value,
            None => return false,
        };
        let version = self.parts[index].version + 1;
        self.parts[index].content = content.to_string();
        self.parts[index].version = version;
        let updated_content = content.to_string();
        if propagate {
            for node in &mut self.nodes {
                if node.linked && node.part_id.as_deref() == Some(id) {
                    node.html = reconcile_quick_part_styles(&fill_quick_part_variables(
                        &updated_content,
                        &node.values,
                    ));
                    node.version = Some(version);
                }
            }
            self.saves += 1;
        }
        self.tr_keys.push("docs-qp-updated".to_string());
        true
    }

    pub fn propagate_linked(&mut self) -> usize {
        let mut count = 0usize;
        let parts = self.parts.clone();
        for node in &mut self.nodes {
            if !node.linked {
                continue;
            }
            let part_id = match &node.part_id {
                Some(value) => value.clone(),
                None => continue,
            };
            let part = match parts.iter().find(|item| item.id == part_id) {
                Some(value) => value.clone(),
                None => continue,
            };
            let current = match node.version {
                Some(value) => value,
                None => 0,
            };
            if current >= part.version {
                continue;
            }
            node.html = reconcile_quick_part_styles(&fill_quick_part_variables(
                &part.content,
                &node.values,
            ));
            node.version = Some(part.version);
            count += 1;
        }
        if count > 0 {
            self.saves += 1;
            self.tr_keys.push("docs-qp-propagated".to_string());
        }
        count
    }

    pub fn expand_autotext(&mut self, text: &str, node_data: &mut String, offset: usize) -> bool {
        let _ = offset;
        let rx = match Regex::new(r"(/[\w-]+)$") {
            Ok(value) => value,
            Err(_) => return false,
        };
        let caps = match rx.captures(text) {
            Some(value) => value,
            None => return false,
        };
        let token = match caps.get(1) {
            Some(value) => value.as_str().to_string(),
            None => return false,
        };
        let part = match self.parts.iter().find(|item| item.shortcut == token) {
            Some(value) => value.clone(),
            None => return false,
        };
        let before = &text[..text.len() - token.len()];
        let filled = fill_quick_part_variables(&part.content, &BTreeMap::new());
        let plain = strip_tags(&filled);
        *node_data = format!("{before}{plain}");
        self.tr_keys.push("docs-at-expanded".to_string());
        true
    }

    pub fn bind_quick_part_keys(&mut self) -> bool {
        if self.bound {
            return false;
        }
        self.bound = true;
        self.listeners_keydown += 1;
        true
    }

    pub fn keydown(
        &mut self,
        key: &str,
        target_editable: bool,
        node_data: &mut String,
        caret_offset: Option<usize>,
    ) -> bool {
        if key != " " && key != "Enter" {
            return false;
        }
        if !target_editable {
            return false;
        }
        let caret = match caret_offset {
            Some(value) => value,
            None => return false,
        };
        let prefix: String = node_data.chars().take(caret).collect();
        if self.expand_autotext(&prefix, node_data, caret) {
            self.saves += 1;
            true
        } else {
            false
        }
    }
}
