//! #3195 — OMML → `MathNode` AST parser.
//!
//! `XmlNode` keeps the source slice of every element, which is what lets an
//! unknown OMML construct survive as [`crate::math_omml::MathNode::Raw`].

use std::borrow::Cow;

use quick_xml::escape::unescape;

use crate::math_omml::MathNode;
use crate::math_omml_scan::{next_tag, tag_attr};

pub(crate) struct XmlNode<'a> {
    pub(crate) start: usize,
    pub(crate) local: &'a str,
    pub(crate) body: &'a str,
    pub(crate) raw: &'a str,
    pub(crate) text: String,
    pub(crate) children: Vec<XmlNode<'a>>,
}

/// Minimal element tree over an OMML fragment. `raw` keeps the source slice so
/// an unknown element can be preserved verbatim.
pub(crate) fn parse_tree<'a>(xml: &'a str) -> XmlNode<'a> {
    let mut stack: Vec<XmlNode<'a>> = vec![XmlNode {
        start: 0,
        local: "root",
        body: "",
        raw: "",
        text: String::new(),
        children: Vec::new(),
    }];
    let mut pos = 0usize;
    while let Some(tag) = next_tag(xml, pos) {
        let between = &xml[pos..tag.start];
        if !between.is_empty() {
            if let Some(current) = stack.last_mut() {
                current.push_text(between);
            }
        }
        pos = tag.end;
        if tag.closing {
            if stack.len() > 1 {
                if let Some(mut node) = stack.pop() {
                    node.raw = &xml[node.start..tag.end];
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(node);
                    }
                }
            }
            continue;
        }
        let node = XmlNode {
            start: tag.start,
            local: tag.local,
            body: tag.body,
            raw: &xml[tag.start..tag.end],
            text: String::new(),
            children: Vec::new(),
        };
        if tag.self_closing {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            }
        } else {
            stack.push(node);
        }
    }
    while stack.len() > 1 {
        if let Some(node) = stack.pop() {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(node);
            }
        }
    }
    stack.pop().unwrap_or(XmlNode {
        start: 0,
        local: "root",
        body: "",
        raw: "",
        text: String::new(),
        children: Vec::new(),
    })
}

impl XmlNode<'_> {
    fn push_text(&mut self, raw: &str) {
        match unescape(raw) {
            Ok(value) => self.text.push_str(&value),
            Err(_) => self.text.push_str(raw),
        }
    }

    pub(crate) fn child_text(&self) -> String {
        let mut text = self.text.clone();
        for child in &self.children {
            text.push_str(&child.child_text());
        }
        text
    }

    fn child(&self, local: &str) -> Option<&XmlNode<'_>> {
        self.children.iter().find(|child| child.local == local)
    }

    fn children_named(&self, local: &str) -> Vec<&XmlNode<'_>> {
        self.children
            .iter()
            .filter(|child| child.local == local)
            .collect()
    }

    fn attr(&self, name: &str) -> Option<String> {
        tag_attr(self.body, name).map(|value| unescape(value).map(Cow::into_owned).unwrap_or_else(|_| value.to_string()))
    }
}

fn nodes_of(node: &XmlNode<'_>) -> Vec<MathNode> {
    node.children.iter().flat_map(convert_node).collect()
}

fn child_nodes(node: &XmlNode<'_>, local: &str) -> Vec<MathNode> {
    node.children
        .iter()
        .filter(|child| child.local == local)
        .flat_map(convert_node)
        .collect()
}

fn text_in_t(node: &XmlNode<'_>) -> String {
    let mut text = String::new();
    for child in &node.children {
        if child.local == "t" {
            text.push_str(&child.child_text());
        } else {
            text.push_str(&text_in_t(child));
        }
    }
    text
}

fn run_node(node: &XmlNode<'_>) -> Option<MathNode> {
    let text = text_in_t(node);
    if text.is_empty() {
        return None;
    }
    let style = node
        .child("rPr")
        .and_then(|properties| properties.child("sty"))
        .and_then(|style| style.attr("m:val"))
        .unwrap_or_default()
        .to_lowercase();
    Some(MathNode::Run {
        text,
        bold: style.contains('b'),
        italic: style.contains('i'),
    })
}

fn convert_node(node: &XmlNode<'_>) -> Vec<MathNode> {
    match node.local {
        "oMath" | "oMathPara" | "e" | "num" | "den" | "sub" | "sup" | "deg" | "fName" => {
            nodes_of(node)
        }
        "t" => {
            if node.text.is_empty() {
                Vec::new()
            } else {
                vec![MathNode::Run {
                    text: node.text.clone(),
                    bold: false,
                    italic: false,
                }]
            }
        }
        "r" => run_node(node).into_iter().collect(),
        "rPr" | "ctrlPr" | "argPr" => Vec::new(),
        "f" => vec![MathNode::Fraction {
            numerator: child_nodes(node, "num"),
            denominator: child_nodes(node, "den"),
        }],
        "sSup" => vec![MathNode::Script {
            base: child_nodes(node, "e"),
            sub: None,
            sup: Some(child_nodes(node, "sup")),
        }],
        "sSub" => vec![MathNode::Script {
            base: child_nodes(node, "e"),
            sub: Some(child_nodes(node, "sub")),
            sup: None,
        }],
        "sSubSup" => vec![MathNode::Script {
            base: child_nodes(node, "e"),
            sub: Some(child_nodes(node, "sub")),
            sup: Some(child_nodes(node, "sup")),
        }],
        "rad" => {
            let degree = node
                .child("deg")
                .map(convert_node)
                .filter(|nodes| !nodes.is_empty());
            vec![MathNode::Radical {
                degree,
                body: child_nodes(node, "e"),
            }]
        }
        "d" => {
            let begin = node
                .child("dPr")
                .and_then(|properties| properties.child("begChr"))
                .and_then(|chr| chr.attr("m:val"))
                .unwrap_or_else(|| "(".to_string());
            let end = node
                .child("dPr")
                .and_then(|properties| properties.child("endChr"))
                .and_then(|chr| chr.attr("m:val"))
                .unwrap_or_else(|| ")".to_string());
            let body = node
                .children_named("e")
                .into_iter()
                .flat_map(convert_node)
                .collect();
            vec![MathNode::Delimiter { begin, end, body }]
        }
        "nary" => {
            let chr = node
                .child("naryPr")
                .and_then(|properties| properties.child("chr"))
                .and_then(|chr| chr.attr("m:val"))
                .unwrap_or_else(|| "∫".to_string());
            vec![MathNode::Nary {
                chr,
                sub: node.child("sub").map(convert_node),
                sup: node.child("sup").map(convert_node),
                body: child_nodes(node, "e"),
            }]
        }
        "func" => vec![MathNode::Function {
            name: child_nodes(node, "fName"),
            body: child_nodes(node, "e"),
        }],
        "m" => {
            let rows = node
                .children_named("mr")
                .into_iter()
                .map(|row| {
                    row.children_named("e")
                        .into_iter()
                        .map(convert_node)
                        .collect()
                })
                .collect();
            vec![MathNode::Matrix { rows }]
        }
        _ => vec![MathNode::Raw {
            omml: node.raw.to_string(),
        }],
    }
}

pub(crate) fn parse_nodes(omml: &str) -> Vec<MathNode> {
    let tree = parse_tree(omml);
    tree.children.iter().flat_map(convert_node).collect()
}

