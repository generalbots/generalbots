//! Minimal in-memory model of the Docs article, Find and Replace paths.
//! It mirrors the fixture (<p>North North <b>No</b>rth</p>) and paragraph
//! lists used by the #3800 offline regressions without running JavaScript.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextNode {
    pub bold: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    pub nodes: Vec<TextNode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub block: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocsDoc {
    pub doc_id: String,
    pub paragraphs: Vec<Paragraph>,
}

impl DocsDoc {
    fn plain(paragraph: &str) -> Paragraph {
        Paragraph {
            nodes: vec![TextNode {
                bold: false,
                text: paragraph.to_string(),
            }],
        }
    }

    pub fn from_texts(texts: &[&str]) -> Self {
        Self {
            doc_id: "doc-3800".to_string(),
            paragraphs: texts.iter().map(|text| Self::plain(text)).collect(),
        }
    }

    pub fn bold_fixture() -> Self {
        Self {
            doc_id: "doc-3800".to_string(),
            paragraphs: vec![Paragraph {
                nodes: vec![
                    TextNode {
                        bold: false,
                        text: "North North ".to_string(),
                    },
                    TextNode {
                        bold: true,
                        text: "No".to_string(),
                    },
                    TextNode {
                        bold: false,
                        text: "rth".to_string(),
                    },
                ],
            }],
        }
    }

    pub fn inner_html(&self) -> String {
        let mut out = String::new();
        for paragraph in &self.paragraphs {
            out.push_str("<p>");
            for node in &paragraph.nodes {
                if node.bold {
                    out.push_str("<b>");
                    out.push_str(&node.text);
                    out.push_str("</b>");
                } else {
                    out.push_str(&node.text);
                }
            }
            out.push_str("</p>");
        }
        out
    }

    pub fn text_content(&self) -> String {
        self.paragraphs
            .iter()
            .map(|paragraph| {
                paragraph
                    .nodes
                    .iter()
                    .map(|node| node.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn block_text(block: &Paragraph) -> String {
        block
            .nodes
            .iter()
            .map(|node| node.text.as_str())
            .collect::<String>()
    }

    pub fn matches(&self, query: &str, match_case: bool) -> Vec<Match> {
        let mut found = Vec::new();
        if query.is_empty() {
            return found;
        }
        let needle = if match_case {
            query.to_string()
        } else {
            query.to_ascii_lowercase()
        };
        for (block_index, block) in self.paragraphs.iter().enumerate() {
            let raw = Self::block_text(block);
            let haystack = if match_case {
                raw.clone()
            } else {
                raw.to_ascii_lowercase()
            };
            let mut from = 0usize;
            while from <= haystack.len() {
                let Some(offset) = haystack[from..].find(&needle) else {
                    break;
                };
                let start = from + offset;
                let end = start + needle.len();
                if raw.is_char_boundary(start) && raw.is_char_boundary(end) {
                    found.push(Match {
                        block: block_index,
                        start,
                        end,
                        text: raw[start..end].to_string(),
                    });
                }
                from = end.max(from + 1);
                if end == start {
                    from += 1;
                }
                if from >= haystack.len() && start + 1 >= haystack.len() {
                    break;
                }
            }
        }
        found
    }

    fn edits_for(
        &self,
        block_index: usize,
        selected: &[Match],
        replacement: &str,
    ) -> Vec<(usize, usize, usize, String)> {
        let mut edits = Vec::new();
        for item in selected {
            let mut offset = 0usize;
            let mut first = true;
            for (node_index, node) in self.paragraphs[block_index].nodes.iter().enumerate() {
                let node_start = offset;
                let node_end = offset + node.text.len();
                offset = node_end;
                if item.end <= node_start || item.start >= node_end {
                    continue;
                }
                let local_start = item.start.max(node_start) - node_start;
                let local_end = item.end.min(node_end) - node_start;
                edits.push((
                    node_index,
                    local_start,
                    local_end,
                    if first {
                        replacement.to_string()
                    } else {
                        String::new()
                    },
                ));
                first = false;
            }
        }
        edits.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| right.1.cmp(&left.1))
        });
        edits
    }

    fn apply_edits(&mut self, block_index: usize, selected: &[Match], replacement: &str) -> usize {
        let edits = self.edits_for(block_index, selected, replacement);
        for (node_index, start, end, text) in edits {
            let node = &mut self.paragraphs[block_index].nodes[node_index];
            node.text.replace_range(start..end, &text);
        }
        selected.len()
    }

    pub fn replace_at(&mut self, target: &Match, replacement: &str) -> bool {
        let Some(block) = self.paragraphs.get(target.block) else {
            return false;
        };
        let raw = Self::block_text(block);
        if target.end > raw.len() || target.start > target.end {
            return false;
        }
        if &raw[target.start..target.end] != target.text.as_str() {
            return false;
        }
        self.apply_edits(target.block, std::slice::from_ref(target), replacement) == 1
    }

    pub fn replace_all_matches(
        &mut self,
        query: &str,
        replacement: &str,
        match_case: bool,
    ) -> usize {
        let matches = self.matches(query, match_case);
        if matches.is_empty() {
            return 0;
        }
        let mut total = 0usize;
        for block_index in 0..self.paragraphs.len() {
            let block_matches: Vec<Match> = matches
                .iter()
                .filter(|item| item.block == block_index)
                .cloned()
                .collect();
            if !block_matches.is_empty() {
                total += self.apply_edits(block_index, &block_matches, replacement);
            }
        }
        total
    }
}
