use super::util::{read, LOCALES};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
enum OpKind {
    Same,
    Del,
    Add,
}

#[derive(Clone, Debug)]
struct DiffOp {
    kind: OpKind,
    text: String,
    old_line: usize,
    new_line: usize,
}

fn line_diff(old_text: &str, new_text: &str) -> Vec<DiffOp> {
    let old_lines: Vec<String> = old_text.split('\n').map(|s| s.to_string()).collect();
    let new_lines: Vec<String> = new_text.split('\n').map(|s| s.to_string()).collect();
    if old_lines.len() * new_lines.len() > 360_000 {
        let mut prefix = 0usize;
        while prefix < old_lines.len()
            && prefix < new_lines.len()
            && old_lines[prefix] == new_lines[prefix]
        {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix < old_lines.len() - prefix
            && suffix < new_lines.len() - prefix
            && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let mut ops = Vec::new();
        for p in 0..prefix {
            ops.push(DiffOp {
                kind: OpKind::Same,
                text: old_lines[p].clone(),
                old_line: p + 1,
                new_line: p + 1,
            });
        }
        for d in prefix..old_lines.len() - suffix {
            ops.push(DiffOp {
                kind: OpKind::Del,
                text: old_lines[d].clone(),
                old_line: d + 1,
                new_line: prefix + 1,
            });
        }
        for a in prefix..new_lines.len() - suffix {
            ops.push(DiffOp {
                kind: OpKind::Add,
                text: new_lines[a].clone(),
                old_line: old_lines.len() - suffix + 1,
                new_line: a + 1,
            });
        }
        for s in (1..=suffix).rev() {
            ops.push(DiffOp {
                kind: OpKind::Same,
                text: old_lines[old_lines.len() - s].clone(),
                old_line: old_lines.len() - s + 1,
                new_line: new_lines.len() - s + 1,
            });
        }
        return ops;
    }
    let rows = old_lines.len() + 1;
    let cols = new_lines.len() + 1;
    let mut lcs = vec![vec![0usize; cols]; rows];
    for i in (0..old_lines.len()).rev() {
        for j in (0..new_lines.len()).rev() {
            lcs[i][j] = if old_lines[i] == new_lines[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let mut a = 0usize;
    let mut b = 0usize;
    while a < old_lines.len() && b < new_lines.len() {
        if old_lines[a] == new_lines[b] {
            ops.push(DiffOp {
                kind: OpKind::Same,
                text: old_lines[a].clone(),
                old_line: a + 1,
                new_line: b + 1,
            });
            a += 1;
            b += 1;
        } else if lcs[a + 1][b] >= lcs[a][b + 1] {
            ops.push(DiffOp {
                kind: OpKind::Del,
                text: old_lines[a].clone(),
                old_line: a + 1,
                new_line: b + 1,
            });
            a += 1;
        } else {
            ops.push(DiffOp {
                kind: OpKind::Add,
                text: new_lines[b].clone(),
                old_line: a + 1,
                new_line: b + 1,
            });
            b += 1;
        }
    }
    while a < old_lines.len() {
        ops.push(DiffOp {
            kind: OpKind::Del,
            text: old_lines[a].clone(),
            old_line: a + 1,
            new_line: b + 1,
        });
        a += 1;
    }
    while b < new_lines.len() {
        ops.push(DiffOp {
            kind: OpKind::Add,
            text: new_lines[b].clone(),
            old_line: a + 1,
            new_line: b + 1,
        });
        b += 1;
    }
    ops
}

struct DiffStats {
    added: usize,
    removed: usize,
    changed: Vec<usize>,
}

fn stats(saved: &str, value: &str) -> DiffStats {
    let ops = line_diff(saved, value);
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut changed = Vec::new();
    for op in ops {
        if op.kind == OpKind::Add {
            added += 1;
            changed.push(op.new_line);
        }
        if op.kind == OpKind::Del {
            removed += 1;
            changed.push(op.new_line);
        }
    }
    changed.sort_unstable();
    changed.dedup();
    DiffStats {
        added,
        removed,
        changed,
    }
}

fn line_count(value: &str) -> usize {
    value.split('\n').count()
}

fn clamp_line(value: &str, line: i64) -> usize {
    let total = line_count(value);
    let mut target = line;
    if target < 1 {
        target = 1;
    }
    if target as usize > total {
        target = total as i64;
    }
    target as usize
}

fn line_offset(value: &str, line: i64) -> usize {
    let target = clamp_line(value, line);
    if target == 1 {
        return 0;
    }
    let mut offset = 0usize;
    for _ in 1..target {
        match value[offset..].find('\n') {
            Some(next) => offset += next + 1,
            None => return value.len(),
        }
    }
    offset
}

fn line_end_offset(value: &str, line: i64) -> usize {
    let start = line_offset(value, line);
    match value[start..].find('\n') {
        Some(end) => start + end,
        None => value.len(),
    }
}

fn line_at_offset(value: &str, offset: i64) -> usize {
    let limit = if offset < 0 { 0 } else { offset as usize };
    let mut line = 1usize;
    for (index, ch) in value.chars().enumerate() {
        if index >= limit {
            break;
        }
        if ch == '\n' {
            line += 1;
        }
    }
    line
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Caret {
    start: usize,
    end: usize,
}

fn normalize_caret(value: &str, caret: Option<(i64, i64)>) -> Caret {
    let maximum = value.len();
    let (mut start, mut end) = match caret {
        Some((start, end)) => (start, end),
        None => (0, 0),
    };
    if start < 0 {
        start = 0;
    }
    if end < 0 {
        end = start;
    }
    if start as usize > maximum {
        start = maximum as i64;
    }
    if end as usize > maximum {
        end = maximum as i64;
    }
    if end < start {
        end = start;
    }
    Caret {
        start: start as usize,
        end: end as usize,
    }
}

fn change_index(changes: &[usize], line: usize) -> usize {
    for (index, entry) in changes.iter().enumerate() {
        if *entry == line {
            return index + 1;
        }
    }
    0
}

fn next_change_line(changes: &[usize], current: i64, delta: i64) -> usize {
    let mut unique = changes.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.is_empty() {
        return 0;
    }
    let mut line = current;
    if line < 1 {
        line = 1;
    }
    if delta < 0 {
        let before: Vec<usize> = unique
            .iter()
            .copied()
            .filter(|item| (*item as i64) < line)
            .collect();
        match before.last() {
            Some(value) => *value,
            None => *unique.last().unwrap_or(&0),
        }
    } else {
        let after: Vec<usize> = unique
            .iter()
            .copied()
            .filter(|item| (*item as i64) > line)
            .collect();
        match after.first() {
            Some(value) => *value,
            None => unique.first().copied().unwrap_or(0),
        }
    }
}

fn scroll_top_for_line(line: i64, line_height: i64, viewport: i64, content_height: i64) -> i64 {
    let target = if line < 1 { 1 } else { line };
    let height = if line_height > 0 { line_height } else { 18 };
    let visible = if viewport > 0 { viewport } else { 0 };
    let content = if content_height > 0 { content_height } else { 0 };
    let centred = (target - 1) * height - (visible - height) / 2;
    let maximum = (content - visible).max(0);
    centred.clamp(0, maximum)
}

#[derive(Clone)]
struct Textarea {
    value: String,
    selection_start: usize,
    selection_end: usize,
    scroll_top: i64,
    scroll_height: i64,
    client_height: i64,
}

#[derive(Clone)]
struct Buffer {
    path: String,
    value: String,
    saved: String,
    textarea: Textarea,
    caret: Caret,
    scroll: i64,
}

#[derive(Clone)]
struct ChangedRow {
    path: String,
    first_line: usize,
}

#[derive(Clone)]
struct CompareRow {
    line: usize,
    text: String,
    kind: OpKind,
}

#[derive(Clone)]
struct CompareOverlay {
    hidden: bool,
    rows: Vec<CompareRow>,
}

struct EditorModel {
    buffers: BTreeMap<String, Buffer>,
    active: String,
    tabs: Vec<String>,
    changed_rows: Vec<ChangedRow>,
    position_text: String,
    change_state: String,
    compare: Option<CompareOverlay>,
    focused_textarea: Option<String>,
}

impl EditorModel {
    fn boot() -> Self {
        Self {
            buffers: BTreeMap::new(),
            active: String::new(),
            tabs: Vec::new(),
            changed_rows: Vec::new(),
            position_text: String::new(),
            change_state: String::new(),
            compare: None,
            focused_textarea: None,
        }
    }

    fn contents(path: &str) -> Option<String> {
        match path {
            "a.txt" => Some("one\ntwo\nthree\nfour\nfive".to_string()),
            "b.txt" => Some("alpha\nbeta\ngamma\ndelta".to_string()),
            _ => None,
        }
    }

    fn active_buffer(&self) -> Option<&Buffer> {
        self.buffers.get(&self.active)
    }

    fn active_buffer_mut(&mut self) -> Option<&mut Buffer> {
        self.buffers.get_mut(&self.active)
    }

    fn show_state(&mut self, text: &str) {
        self.change_state = text.to_string();
    }

    fn open_vibe(&mut self, path: &str, line: Option<i64>) {
        if path.is_empty() {
            return;
        }
        if self.buffers.contains_key(path) {
            self.activate(path, line);
            return;
        }
        let Some(content) = Self::contents(path) else {
            return;
        };
        let buffer = Buffer {
            path: path.to_string(),
            value: content.clone(),
            saved: content.clone(),
            textarea: Textarea {
                value: content,
                selection_start: 0,
                selection_end: 0,
                scroll_top: 0,
                scroll_height: 1000,
                client_height: 300,
            },
            caret: Caret { start: 0, end: 0 },
            scroll: 0,
        };
        self.buffers.insert(path.to_string(), buffer);
        self.activate(path, line);
    }

    fn remember_position_for(&mut self, path: &str) {
        if let Some(buffer) = self.buffers.get_mut(path) {
            buffer.caret = Caret {
                start: buffer.textarea.selection_start,
                end: buffer.textarea.selection_end,
            };
            buffer.scroll = buffer.textarea.scroll_top;
        }
    }

    fn restore_position_for(&mut self, path: &str) {
        let caret_input = match self.buffers.get(path) {
            Some(buffer) => Some((
                buffer.value.clone(),
                buffer.caret,
                buffer.scroll,
                buffer.textarea.scroll_height,
                buffer.textarea.client_height,
            )),
            None => None,
        };
        let Some((value, caret, scroll, scroll_height, client_height)) = caret_input else {
            return;
        };
        let normalized = normalize_caret(&value, Some((caret.start as i64, caret.end as i64)));
        let maximum = (scroll_height - client_height).max(0);
        let clamped_scroll = scroll.clamp(0, maximum);
        if let Some(buffer) = self.buffers.get_mut(path) {
            buffer.textarea.selection_start = normalized.start;
            buffer.textarea.selection_end = normalized.end;
            buffer.textarea.scroll_top = clamped_scroll;
            buffer.caret = normalized;
            buffer.scroll = clamped_scroll;
        }
        self.focused_textarea = Some(path.to_string());
        self.update_position_for(path);
    }

    fn goto_line(&mut self, path: &str, line: i64) {
        let prepared = match self.buffers.get(path) {
            Some(buffer) => {
                let exact = clamp_line(&buffer.value, line);
                let start = line_offset(&buffer.value, exact as i64);
                let scroll = scroll_top_for_line(
                    exact as i64,
                    20,
                    buffer.textarea.client_height,
                    buffer.textarea.scroll_height,
                );
                Some((start, scroll))
            }
            None => None,
        };
        let Some((start, scroll)) = prepared else {
            return;
        };
        if let Some(buffer) = self.buffers.get_mut(path) {
            buffer.textarea.selection_start = start;
            buffer.textarea.selection_end = start;
            buffer.caret = Caret { start, end: start };
            buffer.scroll = scroll;
            buffer.textarea.scroll_top = scroll;
        }
        self.focused_textarea = Some(path.to_string());
        self.update_position_for(path);
    }

    fn update_position_for(&mut self, path: &str) {
        let (saved, value, selection_start) = match self.buffers.get(path) {
            Some(buffer) => (
                buffer.saved.clone(),
                buffer.value.clone(),
                buffer.textarea.selection_start,
            ),
            None => {
                self.position_text.clear();
                return;
            }
        };
        let info = stats(&saved, &value);
        let current = line_at_offset(&value, selection_start as i64);
        let line_label = format!("Line {current}");
        if info.changed.is_empty() {
            self.position_text = format!("{line_label} · No changes");
            return;
        }
        let index = change_index(&info.changed, current);
        if index > 0 {
            self.position_text = format!(
                "{line_label} · change {index} of {}",
                info.changed.len()
            );
        } else {
            self.position_text = format!(
                "{line_label} · {} changed line(s)",
                info.changed.len()
            );
        }
    }

    fn update_bar(&mut self) {
        if self.buffers.contains_key(&self.active) {
            let path = self.active.clone();
            self.update_position_for(&path);
        }
    }

    fn render_tabs(&mut self) {
        self.tabs = self.buffers.keys().cloned().collect();
    }

    fn render_changed_list(&mut self) {
        let mut dirty: Vec<String> = self
            .buffers
            .values()
            .filter(|buffer| buffer.value != buffer.saved)
            .map(|buffer| buffer.path.clone())
            .collect();
        dirty.sort();
        self.changed_rows = dirty
            .into_iter()
            .map(|path| {
                let buffer = self.buffers.get(&path);
                let first_line = match buffer {
                    Some(value) => {
                        let info = stats(&value.saved, &value.value);
                        info.changed.first().copied().unwrap_or(1)
                    }
                    None => 1,
                };
                ChangedRow { path, first_line }
            })
            .collect();
    }

    fn activate(&mut self, path: &str, line: Option<i64>) {
        if !self.buffers.contains_key(path) {
            return;
        }
        if !self.active.is_empty() && self.active != path {
            let previous = self.active.clone();
            self.remember_position_for(&previous);
        }
        self.active = path.to_string();
        self.render_tabs();
        self.render_changed_list();
        self.update_bar();
        if let Some(target_line) = line {
            self.goto_line(path, target_line);
        } else {
            self.restore_position_for(path);
        }
    }

    fn click_tab(&mut self, path: &str) {
        self.activate(path, None);
    }

    fn click_changed_row(&mut self, index: usize) {
        let Some(row) = self.changed_rows.get(index).cloned() else {
            return;
        };
        self.activate(&row.path, Some(row.first_line as i64));
    }

    fn step_change(&mut self, delta: i64) {
        let path = self.active.clone();
        let Some(buffer) = self.buffers.get(&path) else {
            return;
        };
        let info = stats(&buffer.saved, &buffer.value);
        if info.changed.is_empty() {
            self.show_state("No changes");
            self.update_position_for(&path);
            return;
        }
        let current = line_at_offset(&buffer.value, buffer.textarea.selection_start as i64) as i64;
        let target = next_change_line(&info.changed, current, delta);
        self.goto_line(&path, target as i64);
        self.show_state("");
    }

    fn toggle_compare(&mut self) {
        let path = self.active.clone();
        let (saved, value) = match self.buffers.get(&path) {
            Some(buffer) => (buffer.saved.clone(), buffer.value.clone()),
            None => return,
        };
        let compare_open = self.compare.as_ref().map(|c| !c.hidden).unwrap_or(false);
        if compare_open {
            if let Some(compare) = self.compare.as_mut() {
                compare.hidden = true;
            }
            self.restore_position_for(&path);
            return;
        }
        let operations: Vec<DiffOp> = line_diff(&saved, &value)
            .into_iter()
            .filter(|op| op.kind != OpKind::Same)
            .collect();
        let rows = operations
            .into_iter()
            .map(|op| CompareRow {
                line: if op.new_line > 0 { op.new_line } else { op.old_line },
                text: op.text,
                kind: op.kind,
            })
            .collect();
        self.compare = Some(CompareOverlay { hidden: false, rows });
    }

    fn compare_click_line(&mut self, line: usize) {
        let Some(compare) = self.compare.as_ref() else {
            return;
        };
        if !compare.rows.iter().any(|row| row.line == line) {
            return;
        }
        if let Some(compare) = self.compare.as_mut() {
            compare.hidden = true;
        }
        let path = self.active.clone();
        self.goto_line(&path, line as i64);
    }

    fn set_selection_range(&mut self, path: &str, start: usize, end: usize) {
        if let Some(buffer) = self.buffers.get_mut(path) {
            let maximum = buffer.value.len();
            let s = start.min(maximum);
            let e = end.min(maximum).max(s);
            buffer.textarea.selection_start = s;
            buffer.textarea.selection_end = e;
        }
    }

    fn set_scroll_top(&mut self, path: &str, value: i64) {
        if let Some(buffer) = self.buffers.get_mut(path) {
            buffer.textarea.scroll_top = value;
        }
    }

    fn set_value_and_input(&mut self, path: &str, value: &str) {
        let Some(buffer) = self.buffers.get_mut(path) else {
            return;
        };
        buffer.textarea.value = value.to_string();
        buffer.value = value.to_string();
        self.render_changed_list();
        self.update_bar();
    }

    fn keyup(&mut self, path: &str) {
        self.remember_position_for(path);
        if self.active == path {
            self.update_position_for(path);
        }
    }

    fn focus_textarea(&mut self, path: &str) {
        self.focused_textarea = Some(path.to_string());
    }

    fn keydown(&mut self, alt: bool, shift: bool, key: &str) -> bool {
        let focused = self.focused_textarea.as_deref() == Some(self.active.as_str());
        if !focused {
            return false;
        }
        if alt && shift && key.eq_ignore_ascii_case("c") {
            self.toggle_compare();
            return true;
        }
        if !alt || (key != "ArrowDown" && key != "ArrowUp") {
            return false;
        }
        let delta = if key == "ArrowDown" { 1 } else { -1 };
        self.step_change(delta);
        true
    }
}

#[test]
fn issue_3495_diff_nav_and_editor_contract() {
    let info = stats("one\ntwo\nthree\nfour\nfive", "one\nTWO\nthree\nFOUR\nfive");
    assert_eq!(info.changed, vec![2, 4]);
    assert_eq!(info.added, 2);
    assert_eq!(info.removed, 2);

    let text = "one\ntwo\nthree";
    assert_eq!(line_offset(text, 1), 0);
    assert_eq!(line_offset(text, 2), 4);
    assert_eq!(line_offset(text, 3), 8);
    assert_eq!(line_end_offset(text, 2), 7);
    assert_eq!(line_at_offset(text, 4), 2);
    assert_eq!(line_at_offset(text, 7), 2);
    assert_eq!(line_at_offset(text, 8), 3);
    assert_eq!(clamp_line(text, 99), 3);
    assert_eq!(
        normalize_caret(text, Some((99, 3))),
        Caret { start: 13, end: 13 }
    );
    assert_eq!(next_change_line(&[2, 4], 1, 1), 2);
    assert_eq!(next_change_line(&[2, 4], 2, 1), 4);
    assert_eq!(next_change_line(&[2, 4], 4, 1), 2);
    assert_eq!(next_change_line(&[2, 4], 2, -1), 4);
    assert_eq!(next_change_line(&[2, 4], 3, -1), 2);
    assert_eq!(change_index(&[2, 4], 4), 2);
    assert_eq!(change_index(&[2, 4], 3), 0);

    let mut editor = EditorModel::boot();
    editor.open_vibe("a.txt", None);
    assert!(editor.buffers.contains_key("a.txt"));
    let offset2 = line_offset("one\ntwo\nthree\nfour\nfive", 2);
    editor.set_selection_range("a.txt", offset2, offset2);
    editor.set_scroll_top("a.txt", 40);
    editor.keyup("a.txt");
    assert_eq!(editor.buffers["a.txt"].caret.start, 4);

    editor.open_vibe("b.txt", None);
    assert_eq!(editor.active, "b.txt");
    assert!(editor.tabs.iter().any(|tab| tab == "a.txt"));
    editor.click_tab("a.txt");
    assert_eq!(editor.active, "a.txt");
    assert_eq!(editor.buffers["a.txt"].textarea.selection_start, 4);
    assert_eq!(editor.buffers["a.txt"].textarea.scroll_top, 40);

    let b_offset3 = line_offset("alpha\nbeta\ngamma\ndelta", 3);
    editor.set_selection_range("b.txt", b_offset3, b_offset3);
    editor.set_scroll_top("b.txt", 25);
    editor.keyup("b.txt");
    editor.click_tab("b.txt");
    assert_eq!(editor.active, "b.txt");
    assert_eq!(editor.buffers["b.txt"].textarea.selection_start, b_offset3);
    assert_eq!(editor.buffers["b.txt"].textarea.scroll_top, 25);

    let mut editor = EditorModel::boot();
    editor.open_vibe("a.txt", None);
    let edited = "one\nTWO\nthree\nFOUR\nfive";
    editor.set_value_and_input("a.txt", edited);
    assert_eq!(editor.changed_rows.len(), 1);
    editor.click_changed_row(0);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 2)
    );
    assert_eq!(editor.position_text, "Line 2 · change 1 of 2");
    editor.step_change(1);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );
    assert_eq!(editor.position_text, "Line 4 · change 2 of 2");
    editor.step_change(1);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 2)
    );
    editor.step_change(-1);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );

    editor.toggle_compare();
    let overlay = editor.compare.as_ref();
    assert!(overlay.is_some());
    if let Some(overlay) = overlay {
        assert!(!overlay.hidden);
        assert!(overlay.rows.iter().any(|row| row.line == 4));
    }
    editor.compare_click_line(4);
    assert!(editor.compare.as_ref().map(|c| c.hidden).unwrap_or(false));
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );
    editor.focus_textarea("a.txt");
    assert!(editor.keydown(true, false, "ArrowDown"));
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 2)
    );
    assert!(editor.keydown(true, false, "ArrowUp"));
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );

    let mut editor = EditorModel::boot();
    editor.open_vibe("b.txt", Some(3));
    assert!(editor.buffers.contains_key("b.txt"));
    let b_value = editor.buffers["b.txt"].value.clone();
    assert_eq!(
        editor.buffers["b.txt"].textarea.selection_start,
        line_offset(&b_value, 3)
    );
    assert_eq!(editor.position_text, "Line 3 · No changes");
    editor.open_vibe("b.txt", Some(2));
    assert_eq!(
        editor.buffers["b.txt"].textarea.selection_start,
        line_offset(&b_value, 2)
    );

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in ["editor-change-line", "editor-change-index"] {
            assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
        }
    }
    let page = read("botui/ui/suite/editor.html");
    let mut previous: i64 = -1;
    for file in [
        "03b_editor_diff.js",
        "03c_editor_nav.js",
        "04_editor_changes.js",
        "04b_editor_navigation.js",
    ] {
        let at = page.find(file).map(|v| v as i64).unwrap_or(-1);
        assert!(at != -1, "{file} is loaded");
        assert!(at > previous, "{file} loads in order");
        previous = at;
    }
    let changes = read("botui/ui/suite/editor/modules/04_editor_changes.js");
    assert!(changes.contains("rememberPosition"));
    assert!(changes.contains("restorePosition"));
    assert!(changes.contains("closest(\".editor-diff-line\")"));
    assert!(changes.contains("openVibe(path, line)"));
    assert!(changes.contains("rememberCaret"));
    assert!(changes.contains("aria-keyshortcuts\", \"Alt+ArrowDown"));
    assert!(changes.contains("aria-keyshortcuts\", \"Alt+Shift+C"));
    let navigation = read("botui/ui/suite/editor/modules/04b_editor_navigation.js");
    assert!(navigation.contains("event.key !== \"ArrowDown\""));
    assert!(navigation.contains("event.shiftKey"));
    let ask = read("botui/ui/suite/editor/editor-ask.js");
    assert!(ask.contains(".editor-file-pane:not([hidden]) .editor-file-textarea"));
}
