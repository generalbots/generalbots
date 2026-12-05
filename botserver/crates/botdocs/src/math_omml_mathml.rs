//! #3195 — MathML → AST for equations created in the editor.
//!
//! Imported OMML never goes through here (it exports its raw markup); this
//! converter exists so a `docs-eq` span whose source is MathML can still be
//! written as a Word equation on export.

use crate::math_omml::{MathBlock, MathKind, MathNode};
use crate::math_omml_parse::XmlNode;

/// Rebuilds a block from MathML produced by the editor.
pub fn block_from_mathml(fragment: &str, kind: MathKind) -> Option<MathBlock> {
    let tree = crate::math_omml_parse::parse_tree(fragment);
    let math = tree
        .children
        .iter()
        .find(|child| child.local.eq_ignore_ascii_case("math"))?;
    let nodes: Vec<MathNode> = math.children.iter().flat_map(mathml_to_nodes).collect();
    if nodes.is_empty() {
        return None;
    }
    Some(MathBlock::from_nodes(nodes, kind, None))
}

fn mathml_children(node: &XmlNode<'_>) -> Vec<MathNode> {
    node.children.iter().flat_map(mathml_to_nodes).collect()
}

fn mathml_parts(node: &XmlNode<'_>) -> Vec<Vec<MathNode>> {
    node.children.iter().map(mathml_to_nodes).collect()
}

fn mathml_to_nodes(node: &XmlNode<'_>) -> Vec<MathNode> {
    match node.local.to_ascii_lowercase().as_str() {
        "math" | "mrow" | "mstyle" | "semantics" | "mphantom" | "mpadded" | "menclose"
        | "merror" | "mtd" | "mtr" => mathml_children(node),
        "annotation" | "annotation-xml" => Vec::new(),
        "mi" | "mn" | "mo" | "mtext" | "ms" | "mspace" => {
            let text = node.child_text();
            if text.is_empty() {
                Vec::new()
            } else {
                vec![MathNode::Run {
                    text,
                    bold: false,
                    italic: false,
                }]
            }
        }
        "mfrac" => {
            let mut parts = mathml_parts(node).into_iter();
            vec![MathNode::Fraction {
                numerator: parts.next().unwrap_or_default(),
                denominator: parts.next().unwrap_or_default(),
            }]
        }
        "msup" => {
            let mut parts = mathml_parts(node).into_iter();
            vec![MathNode::Script {
                base: parts.next().unwrap_or_default(),
                sub: None,
                sup: parts.next(),
            }]
        }
        "msub" => {
            let mut parts = mathml_parts(node).into_iter();
            vec![MathNode::Script {
                base: parts.next().unwrap_or_default(),
                sub: parts.next(),
                sup: None,
            }]
        }
        "msubsup" => {
            let mut parts = mathml_parts(node).into_iter();
            vec![MathNode::Script {
                base: parts.next().unwrap_or_default(),
                sub: parts.next(),
                sup: parts.next(),
            }]
        }
        "msqrt" => {
            let mut parts = mathml_parts(node).into_iter();
            vec![MathNode::Radical {
                degree: None,
                body: parts.next().unwrap_or_default(),
            }]
        }
        "mroot" => {
            let mut parts = mathml_parts(node).into_iter();
            let body = parts.next().unwrap_or_default();
            vec![MathNode::Radical {
                degree: parts.next(),
                body,
            }]
        }
        "mtable" => {
            let rows = node
                .children
                .iter()
                .filter(|row| row.local.eq_ignore_ascii_case("mtr"))
                .map(|row| {
                    row.children
                        .iter()
                        .filter(|cell| cell.local.eq_ignore_ascii_case("mtd"))
                        .map(mathml_to_nodes)
                        .collect()
                })
                .collect();
            vec![MathNode::Matrix { rows }]
        }
        _ => {
            let text = node.child_text();
            if text.is_empty() {
                mathml_children(node)
            } else {
                vec![MathNode::Run {
                    text,
                    bold: false,
                    italic: false,
                }]
            }
        }
    }
}
