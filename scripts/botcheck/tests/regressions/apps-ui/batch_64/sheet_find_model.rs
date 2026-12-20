use regex::{escape, RegexBuilder};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchItem {
    pub key: String,
    pub row: usize,
    pub col: usize,
    pub cell_ref: String,
    pub start: usize,
    pub end: usize,
    pub value: String,
}

impl MatchItem {
    pub fn slice(&self) -> String {
        slice_utf16(&self.value, self.start, self.end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub cell_ref: String,
    pub before: String,
    pub after: String,
    pub spans: usize,
}

pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn byte_at_utf16(text: &str, target: usize) -> usize {
    let mut seen = 0usize;
    for (index, ch) in text.char_indices() {
        if seen == target {
            return index;
        }
        seen += ch.len_utf16();
        if seen > target {
            return index;
        }
    }
    text.len()
}

pub fn slice_utf16(text: &str, start: usize, end: usize) -> String {
    let from = byte_at_utf16(text, start);
    let to = byte_at_utf16(text, end);
    if from <= to && to <= text.len() {
        text[from..to].to_string()
    } else {
        String::new()
    }
}

pub fn parse_key(key: &str) -> Option<(usize, usize)> {
    if let Some((row_text, col_text)) = key.split_once(',') {
        if row_text.is_empty() || col_text.is_empty() {
            return None;
        }
        if !row_text.chars().all(|ch| ch.is_ascii_digit())
            || !col_text.chars().all(|ch| ch.is_ascii_digit())
        {
            return None;
        }
        let row = row_text.parse::<usize>().ok()?;
        let col = col_text.parse::<usize>().ok()?;
        return Some((row, col));
    }
    let split = key
        .char_indices()
        .find(|(_, ch)| !ch.is_ascii_alphabetic())
        .map(|(index, _)| index)?;
    if split == 0 {
        return None;
    }
    let (letters, digits) = key.split_at(split);
    if letters.is_empty()
        || digits.is_empty()
        || !letters.chars().all(|ch| ch.is_ascii_alphabetic())
        || !digits.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    let mut col = 0usize;
    for ch in letters.to_ascii_uppercase().chars() {
        col = col * 26 + (ch as usize - 64);
    }
    let row = digits.parse::<usize>().ok()?;
    if row == 0 {
        return None;
    }
    Some((row - 1, col - 1))
}

pub fn col_name(index: usize) -> String {
    let mut n = index + 1;
    let mut name = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        name.insert(0, char::from(b'A' + rem as u8));
        n = (n - 1) / 26;
    }
    name
}

pub fn ref_of(row: usize, col: usize) -> String {
    format!("{}{}", col_name(col), row + 1)
}

pub fn literal_spans(text: &str, needle: &str, match_case: bool) -> Vec<Span> {
    if needle.is_empty() {
        return Vec::new();
    }
    let pattern = escape(needle);
    let re = match RegexBuilder::new(&pattern)
        .case_insensitive(!match_case)
        .build()
    {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut spans = Vec::new();
    for found in re.find_iter(text) {
        spans.push(Span {
            start: utf16_len(&text[..found.start()]),
            end: utf16_len(&text[..found.end()]),
        });
    }
    spans
}

pub fn collect_matches(
    cells: &BTreeMap<String, String>,
    query: &str,
    match_case: bool,
) -> Vec<MatchItem> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut ordered: Vec<(usize, usize, String)> = Vec::new();
    for key in cells.keys() {
        if let Some((row, col)) = parse_key(key) {
            ordered.push((row, col, key.clone()));
        }
    }
    ordered.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    let mut matches = Vec::new();
    for (row, col, key) in ordered {
        let text = match cells.get(&key) {
            Some(value) => value.clone(),
            None => continue,
        };
        if text.is_empty() {
            continue;
        }
        for span in literal_spans(&text, query, match_case) {
            matches.push(MatchItem {
                key: key.clone(),
                row,
                col,
                cell_ref: ref_of(row, col),
                start: span.start,
                end: span.end,
                value: text.clone(),
            });
        }
    }
    matches
}

pub fn unique_cells(matches: &[MatchItem]) -> usize {
    let mut seen = BTreeSet::new();
    for item in matches {
        seen.insert(item.key.clone());
    }
    seen.len()
}

pub fn replace_range_utf16(text: &str, start: usize, end: usize, replacement: &str) -> String {
    let from = byte_at_utf16(text, start);
    let to = byte_at_utf16(text, end);
    if from > to || to > text.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..from]);
    out.push_str(replacement);
    out.push_str(&text[to..]);
    out
}

pub fn build_changes(matches: &[MatchItem], replacement: &str) -> Vec<Change> {
    let mut order: Vec<String> = Vec::new();
    let mut grouped: BTreeMap<String, (String, String, Vec<(usize, usize)>)> = BTreeMap::new();
    for item in matches {
        if !grouped.contains_key(&item.key) {
            order.push(item.key.clone());
            grouped.insert(
                item.key.clone(),
                (item.cell_ref.clone(), item.value.clone(), Vec::new()),
            );
        }
        if let Some(group) = grouped.get_mut(&item.key) {
            group.2.push((item.start, item.end));
        }
    }
    let mut changes = Vec::new();
    for key in order {
        if let Some((cell_ref, before, mut spans)) = grouped.remove(&key) {
            spans.sort_by(|left, right| right.0.cmp(&left.0));
            let count = spans.len();
            let mut after = before.clone();
            for (start, end) in spans {
                after = replace_range_utf16(&after, start, end, replacement);
            }
            changes.push(Change {
                key,
                cell_ref,
                before,
                after,
                spans: count.max(1),
            });
        }
    }
    changes
}

pub struct SheetFindModel {
    pub cells: BTreeMap<String, String>,
    pub match_case: bool,
    pub query: String,
    pub replacement: String,
    pub matches: Vec<MatchItem>,
    pub index: isize,
    pub current: Option<MatchItem>,
    pub status: String,
    pub writes: Vec<(String, String)>,
    pub undo_snapshots: Vec<BTreeMap<String, String>>,
    pub selected_row: usize,
    pub selected_col: usize,
}

impl SheetFindModel {
    pub fn new(cells: &[(&str, &str)]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in cells {
            map.insert((*key).to_string(), (*value).to_string());
        }
        Self {
            cells: map,
            match_case: false,
            query: String::new(),
            replacement: String::new(),
            matches: Vec::new(),
            index: -1,
            current: None,
            status: String::new(),
            writes: Vec::new(),
            undo_snapshots: Vec::new(),
            selected_row: 0,
            selected_col: 0,
        }
    }

    pub fn values(&self) -> BTreeMap<String, String> {
        self.cells.clone()
    }

    pub fn scan(&mut self) -> usize {
        self.matches = collect_matches(&self.cells, &self.query, self.match_case);
        self.index = -1;
        self.current = None;
        self.matches.len()
    }

    pub fn select(&mut self, item: &MatchItem) {
        self.current = Some(item.clone());
        self.selected_row = item.row;
        self.selected_col = item.col;
        self.status = format!(
            "{} matches · {} cells · {}",
            self.matches.len(),
            unique_cells(&self.matches),
            item.cell_ref
        );
    }

    pub fn go(&mut self, delta: isize) -> bool {
        if self.matches.is_empty() && !self.query.is_empty() {
            self.scan();
        }
        let len = self.matches.len();
        if len == 0 {
            self.status = "No matches".to_string();
            return false;
        }
        let len_isize = len as isize;
        if self.index < 0 && delta < 0 {
            self.index = 0;
        }
        self.index = (self.index + delta + len_isize).rem_euclid(len_isize);
        let item = self.matches[self.index as usize].clone();
        self.select(&item);
        true
    }

    pub fn replace_current(&mut self) -> bool {
        let target = match self.current.clone() {
            Some(item) => item,
            None => {
                self.status = "No matches to preview".to_string();
                return false;
            }
        };
        let matches = collect_matches(&self.cells, &self.query, self.match_case);
        let current = match matches.iter().find(|candidate| {
            candidate.key == target.key
                && candidate.start == target.start
                && candidate.end == target.end
                && candidate.value == target.value
        }) {
            Some(item) => item.clone(),
            None => {
                self.matches = matches;
                self.index = -1;
                self.current = None;
                self.status = "No matches".to_string();
                return false;
            }
        };
        let after = replace_range_utf16(
            &current.value,
            current.start,
            current.end,
            &self.replacement,
        );
        self.writes
            .push((current.cell_ref.clone(), after.clone()));
        self.cells.insert(current.key.clone(), after);
        self.scan();
        self.status = "Replaced 1 occurrences".to_string();
        true
    }

    pub fn replace_all(&mut self) -> bool {
        let matches = collect_matches(&self.cells, &self.query, self.match_case);
        self.matches = matches.clone();
        self.index = -1;
        self.current = None;
        if matches.is_empty() {
            self.status = "Enter text to find".to_string();
            return false;
        }
        let changes = build_changes(&matches, &self.replacement);
        let mut old_snapshot = BTreeMap::new();
        for change in &changes {
            if let Some(before) = self.cells.get(&change.key) {
                old_snapshot.insert(change.key.clone(), before.clone());
            }
        }
        let replaced: usize = changes.iter().map(|change| change.spans).sum();
        for change in &changes {
            self.cells.insert(change.key.clone(), change.after.clone());
        }
        self.undo_snapshots.push(old_snapshot);
        self.scan();
        self.status = format!("Replaced {replaced} occurrences");
        true
    }

    pub fn undo(&mut self) -> bool {
        let snapshot = match self.undo_snapshots.pop() {
            Some(snapshot) => snapshot,
            None => return false,
        };
        for (key, value) in snapshot {
            self.cells.insert(key, value);
        }
        true
    }
}
