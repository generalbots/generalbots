use std::collections::BTreeMap;

#[path = "diff_viewer_part2.rs"]
mod diff_viewer_part2;
#[path = "diff_nav_and_editor_contract.rs"]
mod diff_nav_and_editor_contract;
use diff_viewer_part2::*;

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
