//! #3195 — block scanner behind `GET /api/docs/:id/ast`.
//!
//! Split from `ast.rs` to keep each file small. Every node id is derived from
//! `(index, kind, page, text)` and the payload is structural only; the equation
//! payload copies document markup, never author or owner data.

use super::{AstMath, AstNode, DEFAULT_AST_TOKEN_BUDGET, MAX_AST_TOKEN_BUDGET};

/// Pure outcome of applying a token budget to a node slice.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BudgetedNodes {
    pub(crate) nodes: Vec<AstNode>,
    pub(crate) used_tokens: usize,
    pub(crate) truncated: bool,
    pub(crate) next_index: Option<usize>,
}

/// Estimate the token cost of already-extracted plain text. A cheap, pure
/// proxy (~4 chars/token) keeps the endpoint side-effect free and testable.
pub(crate) fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

/// Build a deterministic node id. The same `(index, kind, page, text)` always
/// yields the same id, and no caller identity participates in the hash.
pub(crate) fn stable_node_id(index: usize, kind: &str, page: u32, text: &str) -> String {
    fn mix(hash: &mut u64, bytes: &[u8]) {
        for &byte in bytes {
            *hash ^= u64::from(byte);
            *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325; // FNV-1a offset basis
    mix(&mut hash, index.to_string().as_bytes());
    mix(&mut hash, b"|");
    mix(&mut hash, kind.as_bytes());
    mix(&mut hash, b"|");
    mix(&mut hash, page.to_string().as_bytes());
    mix(&mut hash, b"|");
    mix(&mut hash, text.as_bytes());
    format!("n-{hash:016x}")
}

/// Map a block tag name to its stable `kind`, or `None` for inline/ignored tags.
pub(crate) fn block_kind(name: &str) -> Option<&'static str> {
    match name {
        "h1" => Some("heading1"),
        "h2" => Some("heading2"),
        "h3" => Some("heading3"),
        "h4" => Some("heading4"),
        "h5" => Some("heading5"),
        "h6" => Some("heading6"),
        "p" => Some("paragraph"),
        "li" => Some("list-item"),
        "blockquote" => Some("quote"),
        "pre" => Some("code"),
        "tr" => Some("table-row"),
        "div" | "section" | "article" => Some("block"),
        _ => None,
    }
}

/// Push a collected text buffer as a node of the given kind, if non-empty.
pub(crate) fn push_node(
    nodes: &mut Vec<AstNode>,
    text: &mut String,
    index: &mut usize,
    kind: &str,
    page: u32,
) {
    let plain = crate::storage::decode_html_entities(text.trim());
    let plain = plain.trim();
    if plain.is_empty() {
        text.clear();
        return;
    }
    nodes.push(AstNode {
        id: stable_node_id(*index, kind, page, plain),
        kind: kind.to_string(),
        page,
        index: *index,
        text: plain.to_string(),
        tokens: estimate_tokens(plain),
        math: None,
    });
    *index += 1;
    text.clear();
}

/// Equation node. Its id is derived from `(index, "equation", page, text)` like
/// every other node; an equation without textual source keeps an empty `text`
/// but is still emitted, so the block is never lost.
pub(crate) fn push_equation(
    nodes: &mut Vec<AstNode>,
    index: &mut usize,
    page: u32,
    text: &str,
    math: AstMath,
) {
    let plain = text.trim().to_string();
    nodes.push(AstNode {
        id: stable_node_id(*index, "equation", page, &plain),
        kind: "equation".to_string(),
        page,
        index: *index,
        tokens: estimate_tokens(&plain),
        text: plain,
        math: Some(math),
    });
    *index += 1;
}

/// Reads the equation attributes copied from the editor span.
pub(crate) fn ast_math_from_tag(raw_tag: &str) -> AstMath {
    let kind = crate::math_omml_scan::tag_attr(raw_tag, crate::math_omml::KIND_ATTR)
        .unwrap_or("inline")
        .to_string();
    let latex = crate::math_omml_scan::tag_attr(raw_tag, crate::math_omml::TEX_ATTR)
        .map(crate::storage::decode_html_entities);
    let omml = crate::math_omml_scan::tag_attr(raw_tag, crate::math_omml::OMML_ATTR)
        .map(crate::storage::decode_html_entities)
        .map(|markup| {
            markup
                .chars()
                .take(crate::math_omml::MAX_AST_OMML_CHARS)
                .collect::<String>()
        });
    AstMath { kind, latex, omml }
}

/// Parse block-level HTML into flat, page-addressed nodes.
///
/// This is a small, dependency-free scanner (the crate has no HTML DOM
/// parser). Inline tags are dropped, their text is kept; tag *attributes* are
/// never copied into node text, which is what keeps attribute-carried PII out.
///
/// #3195 — a `span.docs-eq` becomes its own `equation` node carrying the raw
/// OMML (attributes are copied into the structured `math` field only, never
/// into the text). Its MathML body is not read as prose: the span is skipped
/// until its matching close, and only the equation's source text is kept.
pub(crate) fn html_to_ast_nodes(html: &str) -> Vec<AstNode> {
    let mut nodes = Vec::new();
    let mut text = String::new();
    let mut open_kind: Option<&'static str> = None;
    let mut in_tag = false;
    let mut tag = String::new();
    let mut page = 1u32;
    let mut index = 0usize;
    let mut skip_span = 0usize;
    let mut equation: Option<AstMath> = None;
    let mut equation_text = String::new();

    for ch in html.chars() {
        match ch {
            '<' if !in_tag => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let raw = tag.trim();
                let closing = raw.starts_with('/');
                let name = raw
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();

                if skip_span > 0 {
                    if name == "span" {
                        if closing {
                            skip_span = skip_span.saturating_sub(1);
                            if skip_span == 0 {
                                if let Some(math) = equation.take() {
                                    let source = math
                                        .latex
                                        .clone()
                                        .unwrap_or_else(|| equation_text.trim().to_string());
                                    push_equation(&mut nodes, &mut index, page, &source, math);
                                }
                                equation_text.clear();
                            }
                        } else if !raw.ends_with('/') {
                            skip_span += 1;
                        }
                    }
                    continue;
                }

                if !closing
                    && name == "span"
                    && crate::math_omml_scan::is_equation_tag(raw)
                    && !raw.ends_with('/')
                {
                    // Flush the prose before the equation, then switch the
                    // scanner into "inside the span" mode.
                    push_node(
                        &mut nodes,
                        &mut text,
                        &mut index,
                        open_kind.unwrap_or("paragraph"),
                        page,
                    );
                    equation = Some(ast_math_from_tag(raw));
                    equation_text.clear();
                    skip_span = 1;
                    continue;
                }

                if let Some(kind) = block_kind(&name) {
                    if closing {
                        if open_kind.take().is_some() {
                            push_node(&mut nodes, &mut text, &mut index, kind, page);
                        }
                    } else {
                        // A new top-level `h1` begins a new page/section. The
                        // first heading stays on page 1; every later one
                        // advances the counter *before* its content is pushed
                        // so heading and body share a page address.
                        if name == "h1" && !nodes.is_empty() {
                            page += 1;
                        }
                        // Flush stray text before opening a new block.
                        push_node(&mut nodes, &mut text, &mut index, "paragraph", page);
                        open_kind = Some(kind);
                    }
                }
            }
            '<' => tag.push(ch),
            _ if in_tag => tag.push(ch),
            _ if skip_span > 0 => equation_text.push(ch),
            _ => text.push(ch),
        }
    }
    push_node(&mut nodes, &mut text, &mut index, "paragraph", page);
    nodes
}

/// Pure page filter (`None`/0 means "all pages").
pub(crate) fn select_page(nodes: Vec<AstNode>, page: Option<u32>) -> Vec<AstNode> {
    match page {
        Some(p) if p >= 1 => nodes.into_iter().filter(|n| n.page == p).collect(),
        _ => nodes,
    }
}

/// Pure token-budget predicate. Nodes are taken in document order from `from`
/// while the cumulative estimate fits the budget. An oversized first node is
/// still returned once so a caller always makes forward progress; `truncated`
/// and `next_index` let it page through the rest.
pub(crate) fn truncate_to_budget(nodes: Vec<AstNode>, budget: usize, from: usize) -> BudgetedNodes {
    let mut included = Vec::new();
    let mut used = 0usize;
    let mut next_index = None;
    for node in nodes.into_iter().filter(|n| n.index >= from) {
        if !included.is_empty() && used.saturating_add(node.tokens) > budget {
            next_index = Some(node.index);
            break;
        }
        used = used.saturating_add(node.tokens);
        included.push(node);
    }
    BudgetedNodes {
        truncated: next_index.is_some(),
        nodes: included,
        used_tokens: used,
        next_index,
    }
}

/// Clamp a caller-supplied budget into the allowed range.
pub(crate) fn effective_budget(requested: Option<usize>) -> usize {
    requested
        .unwrap_or(DEFAULT_AST_TOKEN_BUDGET)
        .clamp(1, MAX_AST_TOKEN_BUDGET)
}

