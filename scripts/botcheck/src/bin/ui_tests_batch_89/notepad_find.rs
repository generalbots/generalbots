use super::support::{require_text, suite};

fn find_matches(value: &str, query: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }
    let haystack = value.to_lowercase();
    let needle = query.to_lowercase();
    let mut at = haystack.find(&needle);
    while let Some(index) = at {
        found.push((index, index + needle.len()));
        let step = needle.len().max(1);
        at = haystack[index + step..].find(&needle).map(|next| index + step + next);
    }
    found
}

fn replace_all_ci(value: &str, query: &str, replacement: &str) -> String {
    if query.is_empty() {
        return value.to_string();
    }
    let hits = find_matches(value, query);
    let mut out = String::new();
    let mut cursor = 0;
    for (start, end) in hits {
        if start >= cursor {
            out.push_str(&value[cursor..start]);
            out.push_str(replacement);
            cursor = end;
        }
    }
    out.push_str(&value[cursor..]);
    out
}

fn map_position(position: usize, hits: &[(usize, usize)], qlen: usize, rlen: usize) -> usize {
    let mut shift: isize = 0;
    for &(start, end) in hits {
        if position >= end {
            shift += rlen as isize - qlen as isize;
            continue;
        }
        if position > start {
            let mapped = start as isize + shift + (position - start).min(rlen) as isize;
            return mapped.max(0) as usize;
        }
        break;
    }
    let result = position as isize + shift;
    result.max(0) as usize
}

struct FindModel {
    value: String,
    selection_start: usize,
    selection_end: usize,
    scroll_top: usize,
    saved_range: Option<(usize, usize, usize)>,
    find_query: String,
    replace_query: String,
    positions: Vec<(usize, usize)>,
    index: Option<usize>,
    review_hidden: bool,
    review_rows: usize,
    undo: Option<(String, usize, usize, usize)>,
    persist_calls: usize,
}

impl FindModel {
    fn new() -> Self {
        Self {
            value: String::new(),
            selection_start: 0,
            selection_end: 0,
            scroll_top: 0,
            saved_range: None,
            find_query: String::new(),
            replace_query: String::new(),
            positions: Vec::new(),
            index: None,
            review_hidden: true,
            review_rows: 0,
            undo: None,
            persist_calls: 0,
        }
    }
    fn current_range(&self) -> (usize, usize, usize) {
        (self.selection_start, self.selection_end, self.scroll_top)
    }
    fn restore_range(&mut self, range: (usize, usize, usize)) {
        let length = self.value.len();
        self.selection_start = range.0.min(length);
        self.selection_end = range.1.min(length);
        let scroll_max = if self.value.len() > 0 { length } else { length };
        self.scroll_top = range.2.min(scroll_max);
    }
    fn select_match(&mut self, index: isize) {
        if self.positions.is_empty() {
            return;
        }
        let count = self.positions.len() as isize;
        let wrapped = ((index % count) + count) % count;
        let idx = wrapped as usize;
        self.index = Some(idx);
        let (start, end) = self.positions[idx];
        self.selection_start = start;
        self.selection_end = end;
    }
    fn recompute_at(&mut self, position: usize) {
        self.positions = find_matches(&self.value, &self.find_query);
        if self.positions.is_empty() {
            self.index = None;
            return;
        }
        let mut index = 0;
        for (i, &(start, _)) in self.positions.iter().enumerate() {
            if start >= position {
                index = i;
                break;
            }
            index = i;
        }
        self.index = Some(index);
    }
    fn search(&mut self, reset_index: bool) {
        self.positions = find_matches(&self.value, &self.find_query);
        if reset_index {
            self.index = None;
        }
        if self.positions.is_empty() {
            self.index = None;
            return;
        }
        let target = match self.index {
            Some(index) => index as isize,
            None => 0,
        };
        self.select_match(target);
    }
    fn open(&mut self, _focus_replace: bool) {
        self.saved_range = Some(self.current_range());
        self.review_hidden = true;
        self.review_rows = 0;
        self.search(true);
    }
    fn close(&mut self, restore: bool) {
        self.review_hidden = true;
        self.review_rows = 0;
        self.positions.clear();
        self.index = None;
        if restore {
            if let Some(range) = self.saved_range {
                self.restore_range(range);
            }
        }
    }
    fn review_all(&mut self) {
        if self.find_query.is_empty() {
            return;
        }
        let hits = find_matches(&self.value, &self.find_query);
        if hits.is_empty() {
            self.review_hidden = true;
            self.review_rows = 0;
            self.search(true);
            return;
        }
        self.review_rows = hits.len().min(50);
        if hits.len() > 50 {
            self.review_rows += 1;
        }
        self.review_hidden = false;
    }
    fn apply_review(&mut self) {
        if self.review_hidden {
            return;
        }
        let hits = find_matches(&self.value, &self.find_query);
        let range = self.current_range();
        self.undo = Some((self.value.clone(), range.0, range.1, range.2));
        let replacement = self.replace_query.clone();
        let query = self.find_query.clone();
        self.value = replace_all_ci(&self.value, &query, &replacement);
        let length = self.value.len();
        let start = map_position(range.0, &hits, query.len(), replacement.len()).min(length);
        let end = map_position(range.1, &hits, query.len(), replacement.len()).min(length);
        self.selection_start = start;
        self.selection_end = end;
        self.scroll_top = range.2.min(length);
        self.review_hidden = true;
        self.review_rows = 0;
        self.persist_calls += 1;
        self.recompute_at(start);
    }
    fn undo_replace(&mut self) {
        let undo = match self.undo.take() {
            Some(value) => value,
            None => return,
        };
        self.value = undo.0;
        self.restore_range((undo.1, undo.2, undo.3));
        self.persist_calls += 1;
        self.recompute_at(undo.1);
    }
}

#[test]
fn notepad_3540_replace_all_previews_every_match_then_undoes_once() {
    let mut model = FindModel::new();
    model.value = "one\ntwo one".to_string();
    model.selection_start = 1;
    model.selection_end = 3;
    model.scroll_top = 7;
    model.open(false);
    model.find_query = "one".to_string();
    model.replace_query = "ONE".to_string();
    model.review_all();
    assert!(!model.review_hidden, "replace all should open the review list first");
    assert_eq!(model.review_rows, 2, "the review should list every match");
    assert_eq!(model.value, "one\ntwo one", "preview must not change the draft");
    model.apply_review();
    assert_eq!(model.value, "ONE\ntwo ONE", "applying the review should replace all matches");
    assert!(model.review_hidden, "the review list should close after applying");
    assert_eq!(model.persist_calls, 1, "one persistence pass after the replacement");
    model.undo_replace();
    assert_eq!(model.value, "one\ntwo one", "one-step undo must restore the original line endings");
    assert_eq!(
        (model.selection_start, model.selection_end),
        (1, 3),
        "undo should restore the selection captured before the replacement"
    );
    let src = suite("notepad/modules/20_find.js");
    require_text(&src, "function reviewAll()", "replace all preview");
    require_text(&src, "if (ta.value !== state.review.value) { hideReview(); search(true); return; }", "stale preview guard");
    require_text(&src, "function undoReplace()", "one-step undo");
}

#[test]
fn notepad_3540_closing_find_restores_pre_find_caret_and_scroll() {
    let mut model = FindModel::new();
    model.value = "alpha beta\ngamma".to_string();
    model.selection_start = 2;
    model.selection_end = 6;
    model.scroll_top = 9;
    model.find_query = "alpha".to_string();
    model.open(false);
    assert_eq!(
        (model.selection_start, model.selection_end),
        (0, 5),
        "opening find should select the first match"
    );
    model.close(true);
    assert_eq!(
        (model.selection_start, model.selection_end),
        (2, 6),
        "closing find should restore the saved caret"
    );
    assert_eq!(model.scroll_top, 9, "closing find should restore the saved scroll position");
    let src = suite("notepad/modules/20_find.js");
    require_text(&src, "function openFind(focusReplace)", "open find");
    require_text(&src, "saveRange();", "saves pre-find range");
    require_text(&src, "if (restore !== false) restoreRange(state.savedRange);", "closing restores range");
}

