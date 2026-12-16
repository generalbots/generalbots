use super::docs_match::DocMatch;
use super::docs_model::{Dialog, DocsWorld, PreviewRow};
use std::collections::BTreeMap;

const PREVIEW_BLOCKS: &[&str] = &[
    "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "pre", "figcaption", "dt", "dd",
    "td", "th",
];

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

impl DocsWorld {
    pub fn refresh_preview(&mut self, dialog: &mut Dialog, matches: &[DocMatch]) {
        let replacement = dialog.replace.clone();
        let rows = self.preview_rows(matches, &replacement);
        dialog.result_html = render_preview(&rows);
        dialog.preview = rows;
    }

    fn preview_rows(&self, matches: &[DocMatch], replacement: &str) -> Vec<PreviewRow> {
        let after = if replacement.is_empty() {
            "(removed)"
        } else {
            replacement
        };
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut rows = Vec::new();
        for item in matches.iter().take(30) {
            let base = self.location_for(item);
            let count = seen.entry(base.clone()).or_insert(0);
            *count += 1;
            let occurrence = *count;
            let location = if occurrence > 1 {
                format!("{base} · match {occurrence}")
            } else {
                base
            };
            rows.push(PreviewRow {
                location,
                snippet: self.snippet_for(item),
                change: format!("{} → {after}", item.text),
            });
        }
        rows
    }

    fn snippet_for(&self, item: &DocMatch) -> String {
        let node = item
            .segments
            .first()
            .map_or(item.block, |segment| segment.node);
        let start = self.dom.nodes[node].parent.unwrap_or(item.block);
        let block = self
            .dom
            .ancestor_tag(start, PREVIEW_BLOCKS)
            .unwrap_or(item.block);
        let text = self
            .dom
            .text_content(block)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.chars().count() > 120 {
            let prefix: String = text.chars().take(117).collect();
            format!("{prefix}…")
        } else {
            text
        }
    }

    fn location_for(&self, item: &DocMatch) -> String {
        let node = item
            .segments
            .first()
            .map_or(item.block, |segment| segment.node);
        let start = self.dom.nodes[node].parent.unwrap_or(item.block);
        let block = self
            .dom
            .ancestor_tag(start, PREVIEW_BLOCKS)
            .unwrap_or(item.block);
        let root = self.preview_root(block).unwrap_or(block);
        let tag = self.dom.nodes[block]
            .tag
            .clone()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let mut parts = self.table_location(block, root);
        if tag != "TD" && tag != "TH" {
            parts.push(self.block_location(block, root, &tag));
        }
        parts.join(" · ")
    }

    fn preview_root(&self, block: usize) -> Option<usize> {
        let mut current = Some(block);
        let mut last = None;
        while let Some(id) = current {
            if self.dom.nodes[id].tag.is_some() {
                last = Some(id);
                let editable = self.dom.nodes[id]
                    .attrs
                    .get("contenteditable")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                if self.dom.nodes[id].tag.as_deref() == Some("article") || editable {
                    return Some(id);
                }
            }
            current = self.dom.nodes[id].parent;
        }
        last
    }

    fn selector_ordinal(&self, root: usize, tag: &str, target: usize) -> usize {
        self.dom
            .descendants(root)
            .into_iter()
            .filter(|id| {
                self.dom.nodes[*id]
                    .tag
                    .as_deref()
                    .is_some_and(|t| t == tag)
            })
            .position(|id| id == target)
            .map_or(0, |index| index + 1)
    }

    fn element_ordinal(&self, node: usize) -> usize {
        let Some(parent) = self.dom.nodes[node].parent else {
            return 0;
        };
        self.dom.nodes[parent]
            .children
            .iter()
            .filter(|id| self.dom.nodes[**id].tag.is_some())
            .position(|id| *id == node)
            .map_or(0, |index| index + 1)
    }

    fn table_location(&self, block: usize, root: usize) -> Vec<String> {
        let tag = self.dom.nodes[block]
            .tag
            .clone()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let cell = if tag == "TD" || tag == "TH" {
            Some(block)
        } else {
            self.dom.ancestor_tag(block, &["td", "th"])
        };
        let Some(cell) = cell else {
            return Vec::new();
        };
        let row = self.dom.ancestor_tag(cell, &["tr"]);
        let table = self.dom.ancestor_tag(cell, &["table"]);
        let mut parts = Vec::new();
        if let Some(table) = table {
            parts.push(format!(
                "Table {}",
                self.selector_ordinal(root, "table", table).max(1)
            ));
        }
        if let (Some(row), Some(table)) = (row, table) {
            parts.push(format!(
                "Row {}",
                self.selector_ordinal(table, "tr", row).max(1)
            ));
        }
        parts.push(format!("Cell {}", self.element_ordinal(cell)));
        parts
    }

    fn block_location(&self, block: usize, root: usize, tag: &str) -> String {
        let n = self
            .selector_ordinal(root, &tag.to_ascii_lowercase(), block)
            .max(1);
        match tag {
            "P" => format!("Paragraph {n}"),
            "H1" | "H2" | "H3" | "H4" | "H5" | "H6" => format!("Heading {n}"),
            "LI" => format!("List item {n}"),
            "BLOCKQUOTE" => format!("Quote {n}"),
            "PRE" => format!("Code block {n}"),
            "FIGCAPTION" => format!("Caption {n}"),
            "DT" | "DD" => format!("Definition {n}"),
            _ => format!("Block {n}"),
        }
    }
}

fn render_preview(rows: &[PreviewRow]) -> String {
    if rows.is_empty() {
        return "<div class=\"gb-nav-empty\">No matches to preview</div>".to_string();
    }
    rows.iter()
        .map(|row| {
            format!(
                "<div class=\"gb-fr-preview-row\" data-fr-location=\"{}\"><span class=\"gb-fr-scope\">body</span><span class=\"gb-fr-location\">{}</span><span class=\"gb-fr-snippet\">{}</span><span class=\"gb-fr-change\">{}</span></div>",
                escape_html(&row.location),
                escape_html(&row.location),
                escape_html(&row.snippet),
                escape_html(&row.change),
            )
        })
        .collect()
}
