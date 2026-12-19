use super::find_model::{build_regex, FindOptions, Segment};
use std::collections::{BTreeMap, BTreeSet};

use super::scoped_parse::{parse_into, Node};

#[derive(Clone, Debug, Default)]
struct Run {
    text: String,
    segments: Vec<Segment>,
}

#[derive(Clone, Debug)]
struct Edit {
    node: usize,
    start: usize,
    end: usize,
    text: String,
}

#[derive(Clone, Debug)]
pub struct ScopedMatch {
    pub text: String,
    pub node: usize,
    pub segments: Vec<Segment>,
    pub scope: String,
}

pub struct ScopedDoc {
    nodes: Vec<Node>,
    article: usize,
    pub statuses: Vec<String>,
}


impl ScopedDoc {
    pub fn from_fixture(html: &str) -> Self {
        let mut nodes = vec![Node {
            tag: Some("article".to_string()),
            text: String::new(),
            parent: None,
            children: Vec::new(),
        }];
        parse_into(&mut nodes, 0, html);
        Self {
            nodes,
            article: 0,
            statuses: Vec::new(),
        }
    }

    pub fn article(&self) -> usize {
        self.article
    }

    pub fn text_content_of(&self, id: usize) -> String {
        let node = match self.nodes.get(id) {
            Some(node) => node,
            None => return String::new(),
        };
        match &node.tag {
            None => node.text.clone(),
            Some(_) => {
                let mut out = String::new();
                for child in &node.children {
                    out.push_str(&self.text_content_of(*child));
                }
                out
            }
        }
    }

    fn collect_desc(&self, id: usize, out: &mut Vec<usize>) {
        let children = match self.nodes.get(id) {
            Some(node) => node.children.clone(),
            None => Vec::new(),
        };
        for child in children {
            out.push(child);
            self.collect_desc(child, out);
        }
    }

    fn descendants(&self, id: usize) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_desc(id, &mut out);
        out
    }

    pub fn contains_node(&self, ancestor: usize, node: usize) -> bool {
        let mut current = match self.nodes.get(node) {
            Some(next) => next.parent,
            None => return false,
        };
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = match self.nodes.get(id) {
                Some(next) => next.parent,
                None => None,
            };
        }
        false
    }

    fn text_nodes(&self, root: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for child in self.descendants(root) {
            match self.nodes.get(child) {
                Some(node) if node.tag.is_none() => out.push(child),
                _ => {}
            }
        }
        out
    }

    pub fn nodes_with_tag(&self, tag: &str) -> Vec<usize> {
        self.descendants(self.article)
            .into_iter()
            .filter(|id| match self.nodes.get(*id) {
                Some(node) => match &node.tag {
                    Some(value) => value.eq_ignore_ascii_case(tag),
                    None => false,
                },
                None => false,
            })
            .collect()
    }

    fn render_node(&self, id: usize, out: &mut String) {
        let node = match self.nodes.get(id) {
            Some(node) => node,
            None => return,
        };
        match &node.tag {
            None => out.push_str(&node.text),
            Some(tag) => {
                out.push('<');
                out.push_str(tag);
                out.push('>');
                for child in &node.children {
                    self.render_node(*child, out);
                }
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
        }
    }

    pub fn inner_html(&self) -> String {
        let mut out = String::new();
        for child in self.nodes[self.article].children.clone() {
            self.render_node(child, &mut out);
        }
        out
    }

    pub fn body_scopes(&self) -> Vec<(String, usize, String)> {
        let blocks = [
            "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "pre", "td", "th",
            "figcaption",
        ];
        let candidates: Vec<usize> = self
            .descendants(self.article)
            .into_iter()
            .filter(|id| match self.nodes.get(*id) {
                Some(node) => match &node.tag {
                    Some(tag) => blocks.contains(&tag.as_str()),
                    None => false,
                },
                None => false,
            })
            .collect();
        let mut scopes = Vec::new();
        for id in &candidates {
            let text = self.text_content_of(*id);
            if text.trim().is_empty() {
                continue;
            }
            let wrapper = candidates.iter().any(|other| {
                other != id
                    && self.contains_node(*id, *other)
                    && self.text_content_of(*other) == text
            });
            if wrapper {
                continue;
            }
            scopes.push(("body".to_string(), *id, text));
        }
        if scopes.is_empty() {
            scopes.push((
                "body".to_string(),
                self.article,
                self.text_content_of(self.article),
            ));
        }
        scopes
    }

    fn is_run_barrier(&self, id: usize) -> bool {
        let tag = match self.nodes.get(id).and_then(|node| node.tag.as_ref()) {
            Some(tag) => tag.to_ascii_uppercase(),
            None => return false,
        };
        if matches!(
            tag.as_str(),
            "IMG" | "SVG" | "PICTURE" | "VIDEO" | "AUDIO" | "CANVAS" | "IFRAME" | "OBJECT"
                | "EMBED" | "INPUT" | "BUTTON" | "SELECT" | "TEXTAREA" | "MATH"
        ) {
            return true;
        }
        matches!(
            tag.as_str(),
            "P" | "H1" | "H2" | "H3" | "H4" | "H5" | "H6" | "LI" | "BLOCKQUOTE" | "PRE"
                | "TD" | "TH" | "FIGCAPTION" | "DT" | "DD" | "DIV" | "TABLE" | "THEAD"
                | "TBODY" | "TFOOT" | "TR" | "UL" | "OL" | "DL" | "FIGURE" | "SECTION"
                | "ARTICLE" | "HEADER" | "FOOTER" | "ASIDE" | "MAIN" | "NAV" | "FORM"
                | "FIELDSET" | "DETAILS" | "SUMMARY" | "ADDRESS" | "BR" | "HR"
        )
    }

    fn collect_runs(&self, root: usize) -> Vec<Run> {
        let mut runs = Vec::new();
        let mut current: Option<Run> = None;
        fn flush(current: &mut Option<Run>, runs: &mut Vec<Run>) {
            if let Some(run) = current.take() {
                if !run.text.is_empty() {
                    runs.push(run);
                }
            }
        }
        fn walk(
            doc: &ScopedDoc,
            id: usize,
            current: &mut Option<Run>,
            runs: &mut Vec<Run>,
        ) {
            let children = match doc.nodes.get(id) {
                Some(node) => node.children.clone(),
                None => Vec::new(),
            };
            for child in children {
                let (is_text, text) = match doc.nodes.get(child) {
                    Some(node) => (node.tag.is_none(), node.text.clone()),
                    None => continue,
                };
                if is_text {
                    if text.is_empty() {
                        continue;
                    }
                    let run = current.get_or_insert_with(Run::default);
                    let start = run.text.len();
                    run.segments.push(Segment {
                        node: child,
                        start,
                        end: start + text.len(),
                    });
                    run.text.push_str(&text);
                    continue;
                }
                let barrier = doc.is_run_barrier(child);
                if barrier {
                    flush(current, runs);
                }
                walk(doc, child, current, runs);
                if barrier {
                    flush(current, runs);
                }
            }
        }
        walk(self, root, &mut current, &mut runs);
        flush(&mut current, &mut runs);
        runs
    }

    pub fn find_matches(&self, query: &str, options: &FindOptions) -> Vec<ScopedMatch> {
        let mut result = Vec::new();
        if query.is_empty() {
            return result;
        }
        let pattern = match build_regex(query, options) {
            Some(pattern) => pattern,
            None => return result,
        };
        let mut seen = BTreeSet::new();
        for (scope_name, scope_node, _text) in self.body_scopes() {
            if !options.scope.is_empty() && options.scope != "all" && options.scope != scope_name
            {
                continue;
            }
            for run in self.collect_runs(scope_node) {
                for hit in pattern.find_iter(&run.text) {
                    let segments = window_segments(&run.segments, hit.start(), hit.end());
                    if segments.is_empty() {
                        continue;
                    }
                    let key = segments
                        .iter()
                        .map(|segment| {
                            format!("{}:{}:{}", segment.node, segment.start, segment.end)
                        })
                        .collect::<Vec<_>>()
                        .join("|");
                    if !seen.insert(key) {
                        continue;
                    }
                    result.push(ScopedMatch {
                        text: hit.as_str().to_string(),
                        node: segments[0].node,
                        segments,
                        scope: scope_name.clone(),
                    });
                }
            }
        }
        result
    }

    pub fn replace_all(&mut self, find: &str, replace: &str) -> usize {
        let options = FindOptions::default();
        let matches = self.find_matches(find, &options);
        if matches.is_empty() {
            self.statuses.push("No matches".to_string());
            return 0;
        }
        let order: BTreeMap<usize, usize> = self
            .text_nodes(self.article)
            .into_iter()
            .enumerate()
            .map(|(index, id)| (id, index))
            .collect();
        let mut edits: Vec<Edit> = Vec::new();
        let mut seen = BTreeSet::new();
        for item in &matches {
            for (index, segment) in item.segments.iter().enumerate() {
                let key = format!("{}:{}:{}", segment.node, segment.start, segment.end);
                if !seen.insert(key) {
                    continue;
                }
                edits.push(Edit {
                    node: segment.node,
                    start: segment.start,
                    end: segment.end,
                    text: if index == 0 {
                        replace.to_string()
                    } else {
                        String::new()
                    },
                });
            }
        }
        edits.sort_by(|a, b| match (order.get(&a.node), order.get(&b.node)) {
            (Some(pa), Some(pb)) => pb.cmp(pa).then(b.start.cmp(&a.start)),
            _ => b.node.cmp(&a.node).then(b.start.cmp(&a.start)),
        });
        for edit in edits {
            let old = match self.nodes.get(edit.node) {
                Some(node) => node.text.clone(),
                None => continue,
            };
            let start = edit.start.min(old.len());
            let end = edit.end.min(old.len());
            if start > end || !old.is_char_boundary(start) || !old.is_char_boundary(end) {
                continue;
            }
            let mut next = String::new();
            next.push_str(&old[..start]);
            next.push_str(&edit.text);
            next.push_str(&old[end..]);
            self.nodes[edit.node].text = next;
        }
        let count = matches.len();
        self.statuses
            .push(format!("Replaced {count} occurrences"));
        count
    }
}

fn window_segments(segments: &[Segment], start: usize, end: usize) -> Vec<Segment> {
    let mut result = Vec::new();
    for segment in segments {
        if end <= segment.start || start >= segment.end {
            continue;
        }
        result.push(Segment {
            node: segment.node,
            start: start.max(segment.start) - segment.start,
            end: end.min(segment.end) - segment.start,
        });
    }
    result
}
