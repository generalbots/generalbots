use regex::{Regex, RegexBuilder};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindOptions {
    pub regex: bool,
    pub whole_word: bool,
    pub match_case: bool,
    pub scope: String,
}

impl FindOptions {
    pub fn plain() -> Self {
        Self::default()
    }

    pub fn new(regex: bool, whole_word: bool, match_case: bool, scope: &str) -> Self {
        Self {
            regex,
            whole_word,
            match_case,
            scope: scope.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub node: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct MatchItem {
    pub node: usize,
    pub text: String,
    pub segments: Vec<Segment>,
    pub scope: String,
}

#[derive(Clone, Debug)]
pub struct Validation {
    pub ok: bool,
    pub error: String,
}

impl Validation {
    pub fn ok() -> Self {
        Self {
            ok: true,
            error: String::new(),
        }
    }

    pub fn failed(error: &str) -> Self {
        Self {
            ok: false,
            error: error.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
struct RunSegment {
    node: usize,
    start: usize,
    end: usize,
}

#[derive(Clone, Debug)]
struct Edit {
    node: usize,
    start: usize,
    end: usize,
    text: String,
}

pub fn build_regex(query: &str, options: &FindOptions) -> Option<Regex> {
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

fn range_segments(segments: &[RunSegment], start: usize, end: usize) -> Vec<Segment> {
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

pub struct FlatFindModel {
    pub nodes: Vec<String>,
    scopes: Vec<(String, Vec<usize>)>,
    custom_scopes: bool,
    pub events: Vec<&'static str>,
    pub statuses: Vec<String>,
    pub validations: usize,
    validation: Validation,
    undo_stack: Vec<String>,
}

impl FlatFindModel {
    pub fn new(texts: &[&str], validation: Validation) -> Self {
        Self {
            nodes: texts.iter().map(|text| text.to_string()).collect(),
            scopes: Vec::new(),
            custom_scopes: false,
            events: Vec::new(),
            statuses: Vec::new(),
            validations: 0,
            validation,
            undo_stack: Vec::new(),
        }
    }

    pub fn set_scopes(&mut self, pairs: &[(&str, &str)]) {
        self.nodes.clear();
        self.scopes.clear();
        for (name, text) in pairs {
            let id = self.nodes.len();
            self.nodes.push(text.to_string());
            self.scopes.push((name.to_string(), vec![id]));
        }
        self.custom_scopes = true;
    }

    pub fn html(&self) -> String {
        format!("<p>{}</p>", self.nodes.join(""))
    }

    pub fn node_text(&self, id: usize) -> &str {
        match self.nodes.get(id) {
            Some(text) => text.as_str(),
            None => "",
        }
    }

    fn active_scopes(&self) -> Vec<(String, Vec<usize>)> {
        if self.custom_scopes {
            return self.scopes.clone();
        }
        vec![("body".to_string(), (0..self.nodes.len()).collect())]
    }

    pub fn find_matches(&self, query: &str, options: &FindOptions) -> Vec<MatchItem> {
        let mut result = Vec::new();
        if query.is_empty() {
            return result;
        }
        let pattern = match build_regex(query, options) {
            Some(pattern) => pattern,
            None => return result,
        };
        let mut seen = BTreeSet::new();
        for (scope_name, node_ids) in self.active_scopes() {
            if !options.scope.is_empty() && options.scope != "all" && options.scope != scope_name
            {
                continue;
            }
            let mut run_text = String::new();
            let mut run_segments: Vec<RunSegment> = Vec::new();
            for node_id in node_ids {
                let value = match self.nodes.get(node_id) {
                    Some(value) => value,
                    None => continue,
                };
                if value.is_empty() {
                    continue;
                }
                let start = run_text.len();
                run_text.push_str(value);
                run_segments.push(RunSegment {
                    node: node_id,
                    start,
                    end: run_text.len(),
                });
            }
            if run_text.is_empty() {
                continue;
            }
            for hit in pattern.find_iter(&run_text) {
                let segments = range_segments(&run_segments, hit.start(), hit.end());
                if segments.is_empty() {
                    continue;
                }
                let key = segments
                    .iter()
                    .map(|segment| format!("{}:{}:{}", segment.node, segment.start, segment.end))
                    .collect::<Vec<_>>()
                    .join("|");
                if !seen.insert(key) {
                    continue;
                }
                result.push(MatchItem {
                    node: segments[0].node,
                    text: hit.as_str().to_string(),
                    segments,
                    scope: scope_name.clone(),
                });
            }
        }
        result
    }

    pub fn replace_all(&mut self, query: &str, replacement: &str, options: &FindOptions) -> usize {
        if query.is_empty() {
            self.statuses.push("Enter text to find".to_string());
            return 0;
        }
        if options.regex && build_regex(query, options).is_none() {
            self.statuses
                .push("Invalid regular expression".to_string());
            return 0;
        }
        let matches = self.find_matches(query, options);
        if matches.is_empty() {
            self.statuses.push("No matches".to_string());
            return 0;
        }
        let before = self.html();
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
                        replacement.to_string()
                    } else {
                        String::new()
                    },
                });
            }
        }
        edits.sort_by(|a, b| b.node.cmp(&a.node).then(b.start.cmp(&a.start)));
        let mut next_nodes = self.nodes.clone();
        for edit in edits {
            let old = match next_nodes.get(edit.node) {
                Some(value) => value.clone(),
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
            next_nodes[edit.node] = next;
        }
        let joined = next_nodes.join("");
        let after = format!("<p>{joined}</p>");
        if after == before {
            self.statuses.push("No changes to apply".to_string());
            return 0;
        }
        self.validations += 1;
        self.events.push("validate");
        if !self.validation.ok {
            self.statuses.push(self.validation.error.clone());
            return 0;
        }
        self.undo_stack.push(before);
        self.events.push("write");
        self.nodes = vec![joined];
        self.custom_scopes = false;
        self.scopes.clear();
        self.events.push("save");
        let count = matches.len();
        self.statuses
            .push(format!("Replaced {count} occurrences"));
        count
    }

    pub fn undo_replace(&mut self) -> bool {
        match self.undo_stack.pop() {
            Some(html) => {
                let without_prefix = match html.strip_prefix("<p>") {
                    Some(value) => value,
                    None => html.as_str(),
                };
                let raw = match without_prefix.strip_suffix("</p>") {
                    Some(value) => value,
                    None => without_prefix,
                };
                self.nodes = vec![raw.to_string()];
                self.custom_scopes = false;
                self.scopes.clear();
                self.events.push("write");
                self.statuses.push("Replacement undone".to_string());
                true
            }
            None => {
                self.statuses.push("Nothing to undo".to_string());
                false
            }
        }
    }
}
