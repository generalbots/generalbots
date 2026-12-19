//! Shared pure-Rust model for the Slides outline/find-replace contracts
//! exercised by #3781 (`22_find_replace.js` + `20_outline_shared.js`).

#[path = "find_replace_model/part2.rs"]
mod part2;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Field {
    name: String,
    text: String,
    canvas_text: Option<String>,
}

#[derive(Clone, Debug)]
struct Element {
    id: String,
    slide_index: usize,
    fields: Vec<Field>,
    attached: bool,
}

#[derive(Clone, Debug)]
struct Note {
    id: String,
    text: String,
}

#[derive(Clone, Debug)]
pub struct RefTarget {
    kind: &'static str,
    slide_index: usize,
    element_id: String,
    element_index: usize,
    field: String,
    note_id: String,
    text: String,
}

#[derive(Clone, Debug)]
pub struct Match {
    ref_: RefTarget,
    start: usize,
    end: usize,
}

#[derive(Clone, Debug)]
struct FindInputs {
    find: String,
    replace: String,
    cases: bool,
    whole: bool,
}

#[derive(Clone, Debug)]
struct Change {
    ref_: RefTarget,
    before: String,
    after: String,
}

#[derive(Clone, Debug)]
struct HistoryAction {
    label: String,
    changes: Vec<Change>,
}

pub struct FindModel {
    deck_id: String,
    elements: Vec<Element>,
    notes: BTreeMap<usize, Vec<Note>>,
    find: String,
    replace: String,
    cases: bool,
    whole: bool,
    state_deck: String,
    state_matches: Vec<Match>,
    undo_stack: Vec<HistoryAction>,
    redo_stack: Vec<HistoryAction>,
    status: String,
}

fn count_msg(count: usize) -> String {
    format!("{count} match(es) found")
}

fn is_combining_mark(ch: char) -> bool {
    let code = ch as u32;
    (0x0300..=0x036f).contains(&code)
        || (0x1ab0..=0x1aff).contains(&code)
        || (0x1dc0..=0x1dff).contains(&code)
        || (0x20d0..=0x20ff).contains(&code)
        || (0xfe00..=0xfe0f).contains(&code)
        || (0xfe20..=0xfe2f).contains(&code)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '-' || is_combining_mark(ch)
}

fn is_word_at(chars: &[char], index: isize) -> bool {
    if index < 0 || index as usize >= chars.len() {
        return false;
    }
    is_word_char(chars[index as usize])
}

fn positions(text: &str, needle: &str, cases: bool, whole: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let lower = |value: &str| -> Vec<char> {
        if cases {
            value.chars().collect()
        } else {
            value
                .chars()
                .map(|ch| ch.to_lowercase().next().unwrap_or(ch))
                .collect()
        }
    };
    let hay = lower(text);
    let probe = lower(needle);
    if probe.len() > hay.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut from = 0usize;
    while from + probe.len() <= hay.len() {
        let found = (from..=hay.len() - probe.len()).find(|start| {
            hay[*start..*start + probe.len()]
                .iter()
                .zip(probe.iter())
                .all(|(a, b)| a == b)
        });
        let Some(at) = found else { break };
        let end = at + probe.len();
        let boundary = |index: isize| !whole || !is_word_at(&chars, index);
        if boundary(at as isize - 1) && boundary(end as isize) {
            out.push((at, end));
        }
        from = at + probe.len();
    }
    out
}

fn apply_preview(before: &str, spans: &[(usize, usize)], replacement: &str) -> String {
    let mut chars: Vec<char> = before.chars().collect();
    let mut sorted = spans.to_vec();
    sorted.sort_by(|a, b| b.0.cmp(&a.0));
    let repl: Vec<char> = replacement.chars().collect();
    for (start, end) in sorted {
        let end = end.min(chars.len());
        let start = start.min(end);
        chars.splice(start..end, repl.clone());
    }
    chars.into_iter().collect()
}

fn key_for(ref_: &RefTarget) -> String {
    let element_key = if !ref_.element_id.is_empty() {
        format!("id:{}", ref_.element_id)
    } else {
        format!("index:{}", ref_.element_index)
    };
    format!(
        "{}|{}|{}|{}|{}",
        ref_.kind, ref_.slide_index, element_key, ref_.field, ref_.note_id
    )
}

fn same_target(preview: &Match, candidate: &Match) -> bool {
    key_for(&preview.ref_) == key_for(&candidate.ref_)
        && preview.start == candidate.start
        && preview.end == candidate.end
        && preview.ref_.text == candidate.ref_.text
}

impl FindModel {
    pub fn new(deck_id: &str) -> Self {
        Self {
            deck_id: deck_id.to_string(),
            elements: Vec::new(),
            notes: BTreeMap::new(),
            find: String::new(),
            replace: String::new(),
            cases: false,
            whole: false,
            state_deck: String::new(),
            state_matches: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            status: String::new(),
        }
    }

    pub fn add_text_element(&mut self, id: &str, text: &str) {
        self.elements.push(Element {
            id: id.to_string(),
            slide_index: 0,
            fields: vec![Field {
                name: "text".to_string(),
                text: text.to_string(),
                canvas_text: None,
            }],
            attached: true,
        });
    }

    pub fn add_table_element(&mut self, id: &str, cells: &[&str]) {
        self.elements.push(Element {
            id: id.to_string(),
            slide_index: 0,
            fields: cells
                .iter()
                .enumerate()
                .map(|(index, text)| Field {
                    name: format!("cell:{index}"),
                    text: (*text).to_string(),
                    canvas_text: None,
                })
                .collect(),
            attached: true,
        });
    }

    pub fn add_canvas_copy(&mut self, id: &str) {
        if let Some(element) = self.elements.iter_mut().find(|element| element.id == id) {
            for field in &mut element.fields {
                field.canvas_text = Some(field.text.clone());
            }
        }
    }

    pub fn save_notes(&mut self, slide: usize, notes: &[(&str, &str)]) {
        self.notes.insert(
            slide,
            notes
                .iter()
                .map(|(id, text)| Note { id: (*id).to_string(), text: (*text).to_string() })
                .collect(),
        );
    }

    pub fn set_deck_id(&mut self, deck_id: &str) {
        self.deck_id = deck_id.to_string();
    }

    pub fn remove_rail(&mut self) {
        for element in &mut self.elements {
            element.attached = false;
        }
    }

    pub fn set_thumb_text(&mut self, id: &str, text: &str) {
        if let Some(element) = self.elements.iter_mut().find(|element| element.id == id) {
            if let Some(field) = element.fields.first_mut() {
                field.text = text.to_string();
            }
        }
    }

    pub fn text_of_element(&self, id: &str) -> String {
        self.elements
            .iter()
            .find(|element| element.id == id)
            .and_then(|element| element.fields.first())
            .map(|field| field.text.clone())
            .unwrap_or_default()
    }

    pub fn canvas_text_of(&self, id: &str) -> String {
        self.elements
            .iter()
            .find(|element| element.id == id)
            .and_then(|element| element.fields.first())
            .and_then(|field| field.canvas_text.clone())
            .unwrap_or_default()
    }

    pub fn table_text(&self, id: &str, cell: usize) -> String {
        self.elements
            .iter()
            .find(|element| element.id == id)
            .and_then(|element| element.fields.get(cell))
            .map(|field| field.text.clone())
            .unwrap_or_default()
    }

    pub fn note_text(&self, slide: usize, id: &str) -> String {
        self.notes
            .get(&slide)
            .and_then(|notes| notes.iter().find(|note| note.id == id))
            .map(|note| note.text.clone())
            .unwrap_or_default()
    }

    fn read_inputs(&self) -> FindInputs {
        FindInputs {
            find: self.find.clone(),
            replace: self.replace.clone(),
            cases: self.cases,
            whole: self.whole,
        }
    }

    fn refs(&self) -> Vec<RefTarget> {
        let mut refs = Vec::new();
        for element in &self.elements {
            if !element.attached {
                continue;
            }
            for field in &element.fields {
                refs.push(RefTarget {
                    kind: "element",
                    slide_index: element.slide_index,
                    element_id: element.id.clone(),
                    element_index: 0,
                    field: field.name.clone(),
                    note_id: String::new(),
                    text: field.text.clone(),
                });
                if let Some(canvas_text) = &field.canvas_text {
                    refs.push(RefTarget {
                        kind: "element",
                        slide_index: element.slide_index,
                        element_id: element.id.clone(),
                        element_index: 0,
                        field: field.name.clone(),
                        note_id: String::new(),
                        text: canvas_text.clone(),
                    });
                }
            }
        }
        for (slide, notes) in &self.notes {
            for note in notes {
                refs.push(RefTarget {
                    kind: "note",
                    slide_index: *slide,
                    element_id: String::new(),
                    element_index: 0,
                    field: "text".to_string(),
                    note_id: note.id.clone(),
                    text: note.text.clone(),
                });
            }
        }
        refs
    }

    fn collect(&self, inputs: &FindInputs) -> Vec<Match> {
        let mut matches = Vec::new();
        if inputs.find.is_empty() {
            return matches;
        }
        let mut seen = BTreeSet::new();
        for ref_ in self.refs() {
            for (start, end) in positions(&ref_.text, &inputs.find, inputs.cases, inputs.whole) {
                let key = format!("{}|{}|{}", key_for(&ref_), start, end);
                if !seen.insert(key.clone()) {
                    continue;
                }
                matches.push(Match { ref_: ref_.clone(), start, end });
            }
        }
        matches
    }

    fn write_ref(&mut self, ref_: &RefTarget, expected_before: &str, value: &str) {
        if ref_.kind == "note" {
            if let Some(notes) = self.notes.get_mut(&ref_.slide_index) {
                for note in notes {
                    if note.id == ref_.note_id && note.text == expected_before {
                        note.text = value.to_string();
                    }
                }
            }
            return;
        }
        for element in &mut self.elements {
            if !element.attached || element.slide_index != ref_.slide_index {
                continue;
            }
            if !ref_.element_id.is_empty() {
                if element.id != ref_.element_id {
                    continue;
                }
            } else if element.fields.len() <= ref_.element_index {
                continue;
            }
            for field in &mut element.fields {
                if field.name != ref_.field {
                    continue;
                }
                if field.text == expected_before {
                    field.text = value.to_string();
                }
                if let Some(canvas_text) = &mut field.canvas_text {
                    if canvas_text == expected_before {
                        *canvas_text = value.to_string();
                    }
                }
            }
        }
    }

    fn stale_deck(&mut self) -> bool {
        let deck = self.deck_id.clone();
        if self.state_deck.is_empty() || self.state_deck == deck {
            self.state_deck = deck;
            return false;
        }
        self.state_deck = deck;
        self.state_matches.clear();
        self.status = count_msg(0);
        true
    }

    fn find_impl(&mut self, silent: bool) {
        let inputs = self.read_inputs();
        self.find = inputs.find.clone();
        self.replace = inputs.replace.clone();
        self.cases = inputs.cases;
        self.whole = inputs.whole;
        self.state_deck = self.deck_id.clone();
        self.state_matches = self.collect(&inputs);
        if silent {
            return;
        }
        if self.find.is_empty() {
            self.status = "Type text to find".to_string();
        } else {
            self.status = count_msg(self.state_matches.len());
        }
    }
}

