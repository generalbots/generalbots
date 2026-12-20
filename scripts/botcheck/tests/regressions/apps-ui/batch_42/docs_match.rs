use super::docs_dom::Dom;
use regex::{Regex, RegexBuilder};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub regex: bool,
    pub whole_word: bool,
    pub match_case: bool,
    pub style: String,
    pub scope: String,
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub node: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct DocMatch {
    pub text: String,
    pub segments: Vec<Segment>,
    pub scope: String,
    pub block: usize,
}

#[derive(Clone, Debug, Default)]
struct Run {
    text: String,
    segments: Vec<Segment>,
}

struct Edit {
    node: usize,
    start: usize,
    end: usize,
    text: String,
}

impl Dom {
    fn is_run_barrier(&self, id: usize) -> bool {
        let node = &self.nodes[id];
        let tag = match &node.tag {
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
        if node
            .attrs
            .get("contenteditable")
            .is_some_and(|v| v.eq_ignore_ascii_case("false"))
            || node.attrs.contains_key("data-gb-protected")
        {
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

    fn style_allows(&self, node: usize, style: &str) -> bool {
        if style.is_empty() || style == "any" {
            return true;
        }
        let parent = self.nodes[node].parent;
        let parent_tag = parent
            .and_then(|id| self.nodes[id].tag.clone())
            .unwrap_or_default()
            .to_ascii_uppercase();
        match style {
            "bold" => matches!(parent_tag.as_str(), "B" | "STRONG"),
            "italic" => matches!(parent_tag.as_str(), "I" | "EM"),
            "heading" => matches!(
                parent_tag.as_str(),
                "H1" | "H2" | "H3" | "H4" | "H5" | "H6"
            ),
            _ => true,
        }
    }

    fn collect_runs(&self, root: usize, style: &str) -> Vec<Run> {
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
            dom: &Dom,
            id: usize,
            style: &str,
            current: &mut Option<Run>,
            runs: &mut Vec<Run>,
        ) {
            for child in dom.nodes[id].children.clone() {
                let node = &dom.nodes[child];
                if node.tag.is_none() {
                    if !dom.style_allows(child, style) {
                        flush(current, runs);
                        continue;
                    }
                    let value = node.text.clone();
                    if value.is_empty() {
                        continue;
                    }
                    let run = current.get_or_insert_with(Run::default);
                    let start = run.text.len();
                    run.segments.push(Segment {
                        node: child,
                        start,
                        end: start + value.len(),
                    });
                    run.text.push_str(&value);
                    continue;
                }
                let barrier = dom.is_run_barrier(child);
                if barrier {
                    flush(current, runs);
                }
                walk(dom, child, style, current, runs);
                if barrier {
                    flush(current, runs);
                }
            }
        }
        walk(self, root, style, &mut current, &mut runs);
        flush(&mut current, &mut runs);
        runs
    }

    fn search_scopes(&self, article: usize) -> Vec<(String, usize, String)> {
        let blocks = [
            "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "pre", "td", "th",
            "figcaption",
        ];
        let candidates: Vec<usize> = self
            .descendants(article)
            .into_iter()
            .filter(|id| {
                self.nodes[*id]
                    .tag
                    .as_deref()
                    .is_some_and(|tag| blocks.contains(&tag))
            })
            .collect();
        let mut scopes = Vec::new();
        for id in &candidates {
            let text = self.text_content(*id);
            if text.trim().is_empty() {
                continue;
            }
            let wrapper = candidates.iter().any(|other| {
                other != id
                    && self.contains(*id, *other)
                    && self.text_content(*other) == text
            });
            if wrapper {
                continue;
            }
            scopes.push(("body".to_string(), *id, text));
        }
        if scopes.is_empty() {
            scopes.push(("body".to_string(), article, self.text_content(article)));
        }
        scopes
    }

    pub fn find_matches(&self, article: usize, query: &str, options: &Options) -> Vec<DocMatch> {
        let mut result = Vec::new();
        if query.is_empty() {
            return result;
        }
        let pattern = match build_regex(query, options) {
            Some(pattern) => pattern,
            None => return result,
        };
        let style = if options.style.is_empty() {
            "any"
        } else {
            options.style.as_str()
        };
        let mut seen = BTreeSet::new();
        for (scope_name, scope_node, _text) in self.search_scopes(article) {
            if !options.scope.is_empty() && options.scope != "all" && options.scope != scope_name
            {
                continue;
            }
            for run in self.collect_runs(scope_node, style) {
                if run.text.is_empty() {
                    continue;
                }
                for hit in pattern.find_iter(&run.text) {
                    let segments = range_segments(&run.segments, hit.start(), hit.end());
                    if segments.is_empty() {
                        continue;
                    }
                    let key = segments
                        .iter()
                        .map(|s| format!("{}:{}:{}", s.node, s.start, s.end))
                        .collect::<Vec<_>>()
                        .join("|");
                    if !seen.insert(key) {
                        continue;
                    }
                    result.push(DocMatch {
                        text: hit.as_str().to_string(),
                        segments,
                        scope: scope_name.clone(),
                        block: scope_node,
                    });
                }
            }
        }
        result
    }

    pub fn apply_to_clone(
        &mut self,
        clone: usize,
        original_to_clone: &HashMap<usize, usize>,
        matches: &[DocMatch],
        replacement: &str,
    ) -> usize {
        if matches.is_empty() {
            return 0;
        }
        let order: HashMap<usize, usize> = self
            .text_nodes(clone)
            .into_iter()
            .enumerate()
            .map(|(index, id)| (id, index))
            .collect();
        let mut edits: Vec<Edit> = Vec::new();
        let mut seen = BTreeSet::new();
        for item in matches {
            for (index, segment) in item.segments.iter().enumerate() {
                let key = format!("{}:{}:{}", segment.node, segment.start, segment.end);
                if !seen.insert(key) {
                    continue;
                }
                let node = match original_to_clone.get(&segment.node) {
                    Some(node) => *node,
                    None => continue,
                };
                edits.push(Edit {
                    node,
                    start: segment.start,
                    end: segment.end,
                    text: if index == 0 {
                        replacement.to_string()
                    } else {
                        String::new()
                    },
                });
            }
        }
        edits.sort_by(|a, b| {
            let pa = order.get(&a.node).copied().unwrap_or(0);
            let pb = order.get(&b.node).copied().unwrap_or(0);
            pb.cmp(&pa).then(b.start.cmp(&a.start))
        });
        for edit in &edits {
            let old = self.nodes[edit.node].text.clone();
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
        matches.len()
    }

    pub fn ancestor_tag(&self, start: usize, tags: &[&str]) -> Option<usize> {
        let mut current = Some(start);
        while let Some(id) = current {
            if let Some(tag) = &self.nodes[id].tag {
                if tags.iter().any(|t| tag.eq_ignore_ascii_case(t)) {
                    return Some(id);
                }
            }
            current = self.nodes[id].parent;
        }
        None
    }
}

fn range_segments(segments: &[Segment], start: usize, end: usize) -> Vec<Segment> {
    let mut result = Vec::new();
    for segment in segments {
        if start == end {
            if start >= segment.start && start <= segment.end {
                result.push(Segment {
                    node: segment.node,
                    start: start - segment.start,
                    end: start - segment.start,
                });
                return result;
            }
            continue;
        }
        if segment.end <= start || segment.start >= end {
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

pub fn build_regex(query: &str, options: &Options) -> Option<Regex> {
    let pattern = if options.regex {
        query.to_string()
    } else {
        let escaped = regex::escape(query);
        if options.whole_word {
            format!(r"\b{escaped}\b")
        } else {
            escaped
        }
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!options.match_case)
        .build()
        .ok()
}
