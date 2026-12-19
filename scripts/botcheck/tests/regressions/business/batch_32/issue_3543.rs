use crate::business::batch_32::batch_common::common::{ensure, locale_text, read_repo, read_suite, re_match, LOCALES};

const GRID: f64 = 20.0;
const THRESHOLD: f64 = 6.0;
const CARD_W: f64 = 220.0;
const CARD_H: f64 = 140.0;
const PAD: f64 = 16.0;
const GAP: f64 = 12.0;

#[derive(Clone, Debug)]
struct Note {
    key: String,
    ts: u64,
    text: String,
    x: f64,
    y: f64,
    color: String,
}

#[derive(Clone, Debug)]
enum UndoEntry {
    Text { key: String, before: String },
    Delete { note: Note },
    Layout { before: Vec<(String, f64, f64)> },
}

#[derive(Clone, Copy, Debug)]
struct SnapResult {
    x: f64,
    y: f64,
    guide_x: Option<f64>,
    guide_y: Option<f64>,
}

fn clamp0(value: f64) -> f64 {
    if value < 0.0 {
        0.0
    } else {
        value
    }
}

fn note_overlaps(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn closest_snap(start: f64, size: f64, targets: &[(f64, f64)]) -> (Option<f64>, Option<f64>, f64) {
    let mut best_delta: Option<f64> = None;
    let mut best_at: Option<f64> = None;
    let mut best_value = start;
    let mut consider = |position: f64, line: f64| {
        let delta = line - position;
        if delta.abs() > THRESHOLD {
            return;
        }
        if best_delta.map(|current| delta.abs() < current.abs()).unwrap_or(true) {
            best_delta = Some(delta);
            best_at = Some(line);
            best_value = start + delta;
        }
    };
    consider(start, (start / GRID).round() * GRID);
    for &(target_start, target_size) in targets {
        consider(start, target_start);
        consider(start + size / 2.0, target_start + target_size / 2.0);
        consider(start + size, target_start + target_size);
    }
    (best_delta, best_at, best_value)
}

fn snap_for(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    boxes: &[(f64, f64, f64, f64)],
    board: (f64, f64),
) -> SnapResult {
    let mut horizontal: Vec<(f64, f64)> = boxes.iter().map(|b| (b.0, b.2)).collect();
    let mut vertical: Vec<(f64, f64)> = boxes.iter().map(|b| (b.1, b.3)).collect();
    horizontal.push((0.0, board.0));
    vertical.push((0.0, board.1));
    let snapped_x = closest_snap(x, width, &horizontal);
    let snapped_y = closest_snap(y, height, &vertical);
    SnapResult {
        x: clamp0(snapped_x.2),
        y: clamp0(snapped_y.2),
        guide_x: if snapped_x.0.is_some() { snapped_x.1 } else { None },
        guide_y: if snapped_y.0.is_some() { snapped_y.1 } else { None },
    }
}

struct NotesEnv {
    notes: Vec<Note>,
    now_ts: u64,
    text_bases: std::collections::BTreeMap<String, String>,
    recover_stack: Vec<UndoEntry>,
    board_html: String,
    board_hidden: bool,
    list_mode: bool,
    hidden_note_text: String,
    hidden_note_hidden: bool,
    rendered_positions: Vec<(String, f64, f64)>,
}

impl NotesEnv {
    fn new() -> Self {
        Self {
            notes: Vec::new(),
            now_ts: 1000,
            text_bases: std::collections::BTreeMap::new(),
            recover_stack: Vec::new(),
            board_html: String::new(),
            board_hidden: false,
            list_mode: false,
            hidden_note_text: String::new(),
            hidden_note_hidden: true,
            rendered_positions: Vec::new(),
        }
    }

    fn rows(&self) -> &[Note] {
        &self.notes
    }

    fn find(&self, key: &str) -> Option<&Note> {
        self.notes.iter().find(|note| note.key == key)
    }

    fn find_index(&self, key: &str) -> Option<usize> {
        self.notes.iter().position(|note| note.key == key)
    }

    fn free_slot(&self) -> (f64, f64) {
        if self.list_mode {
            return (PAD, PAD);
        }
        let width = 1200.0;
        let columns = ((width - PAD * 2.0 + GAP) / (CARD_W + GAP)).floor().max(1.0) as i64;
        let occupied: Vec<(f64, f64, f64, f64)> = self
            .rendered_positions
            .iter()
            .map(|(_, x, y)| (*x, *y, CARD_W, CARD_H))
            .collect();
        for row in 0..60 {
            for col in 0..columns {
                let mut x = PAD + col as f64 * (CARD_W + GAP);
                let y = PAD + row as f64 * (CARD_H + GAP);
                if width > 0.0 && x + CARD_W > width {
                    x = (width - PAD - CARD_W).max(PAD);
                }
                let candidate = (x, y, CARD_W, CARD_H);
                if !occupied.iter().any(|box_| note_overlaps(candidate, *box_)) {
                    return (x, y);
                }
            }
        }
        let bottom = occupied
            .iter()
            .fold(0.0_f64, |max, b| max.max(b.1 + b.3));
        (PAD, (bottom + GAP).round())
    }

    fn render(&mut self) {
        let mut html = String::new();
        let mut positions = Vec::new();
        let total = self.notes.len();
        for (index, note) in self.notes.iter().enumerate() {
            let z_index = 10 + (total - index);
            let pos_style = if !self.list_mode {
                positions.push((note.key.clone(), note.x, note.y));
                format!(
                    "position:absolute;left:{}px;top:{}px;width:220px;z-index:{};cursor:grab;",
                    note.x, note.y, z_index
                )
            } else {
                String::new()
            };
            html.push_str(&format!(
                "<div class=\"note-card\" style=\"background:{};{}\" data-key=\"{}\" data-ts=\"{}\" data-z=\"{}\"><textarea data-key=\"{}\" data-gb-field=\"text\">{}</textarea></div>",
                note.color, pos_style, note.key, note.ts, z_index, note.key, note.text
            ));
        }
        self.board_html = html;
        self.rendered_positions = positions;
    }

    fn notes_add(&mut self, text: &str) -> String {
        let slot = self.free_slot();
        let newest = self.notes.iter().map(|note| note.ts).max().unwrap_or(0);
        let ts = self.now_ts.max(newest + 1);
        let note = Note {
            key: ts.to_string(),
            ts,
            text: text.to_string(),
            x: slot.0,
            y: slot.1,
            color: "#fef3c7".to_string(),
        };
        let key = note.key.clone();
        self.notes.insert(0, note);
        self.render();
        key
    }

    fn record_undo(&mut self, entry: UndoEntry) {
        self.recover_stack.push(entry);
        if self.recover_stack.len() > 20 {
            self.recover_stack.remove(0);
        }
    }

    fn recover_size(&self) -> usize {
        self.recover_stack.len()
    }

    fn recover_undo(&mut self) -> bool {
        let Some(entry) = self.recover_stack.pop() else {
            return false;
        };
        let done = match &entry {
            UndoEntry::Text { key, before } => self.notes_patch(key, before),
            UndoEntry::Delete { note } => {
                let copy = note.clone();
                self.notes.push(copy);
                self.notes.sort_by(|a, b| b.ts.cmp(&a.ts));
                self.render();
                true
            }
            UndoEntry::Layout { before } => {
                for (key, x, y) in before.clone() {
                    let _ = self.notes_move(&key, x, y);
                }
                true
            }
        };
        if !done {
            self.recover_stack.push(entry);
        }
        done
    }

    fn notes_remove(&mut self, key: &str, record: bool) -> bool {
        let Some(at) = self.find_index(key) else {
            return false;
        };
        let snapshot = self.notes.remove(at);
        if record {
            self.record_undo(UndoEntry::Delete { note: snapshot });
        }
        self.render();
        true
    }

    fn notes_text_changed(&mut self, key: &str, value: &str) -> bool {
        let Some(at) = self.find_index(key) else {
            return false;
        };
        let old = self.notes[at].text.clone();
        self.text_bases.entry(key.to_string()).or_insert_with(|| old.clone());
        if self.text_bases.get(key).map(String::as_str) == Some(value) {
            return true;
        }
        self.notes[at].text = value.to_string();
        true
    }

    fn notes_flush_text(&mut self, key: &str) -> bool {
        let Some(before) = self.text_bases.remove(key) else {
            return false;
        };
        let Some(at) = self.find_index(key) else {
            return false;
        };
        let after = self.notes[at].text.clone();
        if before == after {
            return false;
        }
        self.record_undo(UndoEntry::Text {
            key: key.to_string(),
            before,
        });
        true
    }

    fn notes_patch(&mut self, key: &str, text: &str) -> bool {
        let Some(at) = self.find_index(key) else {
            return false;
        };
        self.notes[at].text = text.to_string();
        self.render();
        true
    }

    fn notes_move(&mut self, key: &str, x: f64, y: f64) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let nx = (x.round()).max(0.0);
        let ny = (y.round()).max(0.0);
        let Some(at) = self.find_index(key) else {
            return false;
        };
        self.notes[at].x = nx;
        self.notes[at].y = ny;
        self.render();
        true
    }

    fn arrange(&mut self) -> bool {
        if self.list_mode {
            self.list_mode = false;
            self.render();
        }
        let width = 1200.0_f64;
        if self.notes.is_empty() {
            return false;
        }
        let before: Vec<(String, f64, f64)> = self
            .notes
            .iter()
            .map(|note| (note.key.clone(), note.x, note.y))
            .collect();
        let columns = ((width - PAD * 2.0 + GAP) / (CARD_W + GAP)).floor().max(1.0) as i64;
        let mut after = Vec::new();
        let items: Vec<(String, f64, f64)> = self
            .notes
            .iter()
            .enumerate()
            .map(|(index, note)| {
                let x = PAD + (index as i64 % columns) as f64 * (CARD_W + GAP);
                let y = PAD + (index as i64 / columns) as f64 * (CARD_H + GAP);
                (note.key.clone(), x, y)
            })
            .collect();
        for (key, x, y) in items {
            if self.notes_move(&key, x, y) {
                after.push((key, x, y));
            }
        }
        if after.is_empty() {
            return false;
        }
        self.record_undo(UndoEntry::Layout { before });
        true
    }

    fn view_set_list(&mut self, on: bool) {
        self.list_mode = on;
        self.render();
    }

    fn view_is_list(&self) -> bool {
        self.list_mode
    }

    fn view_set_hidden(&mut self, on: bool) {
        self.board_hidden = on;
        self.hidden_note_hidden = !on;
        self.hidden_note_text = if on {
            "Board hidden. Use Show board to bring it back.".to_string()
        } else {
            String::new()
        };
    }
}

#[path = "issue_3543/part2.rs"]
mod part2;

pub use self::part2::*;
