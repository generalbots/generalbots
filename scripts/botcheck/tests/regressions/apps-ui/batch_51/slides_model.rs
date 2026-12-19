//! Minimal Rust state machine for the slides outline shared kit
//! (`20_outline_shared.js`) and bulk actions (`24_bulk_ops.js`) used by the two
//! #3806 offline suites.
//!
//! The model keeps the same observable state as the Node VM fixture: thumb
//! identity, model order, `.sl-thumb-rail` / windowed-rail restoration,
//! persisted order, selection by thumb key and the history stacks.

use std::collections::BTreeMap;

const STORE_KEY: &str = "slides-outline:bulk-order:deck-3806";

#[derive(Clone)]
struct SlideNode {
    key: String,
    index: u32,
    title_attr: String,
    title_element: Option<String>,
}

#[derive(Clone)]
struct Row {
    node_id: usize,
    index: u32,
    key: String,
    label: String,
    checked: bool,
}

#[derive(Clone)]
pub(super) struct HistoryAction {
    pub(super) label: String,
    pub(super) undo_order: Vec<usize>,
    pub(super) redo_order: Vec<usize>,
    pub(super) selection_keys: Vec<String>,
    pub(super) reselect_on_redo: bool,
}

pub struct SlidesModel {
    nodes: Vec<SlideNode>,
    pub(super) order: Vec<usize>,
    rows: Vec<Row>,
    windowed: bool,
    window_reject: bool,
    pub(super) sidebar_present: bool,
    pub(super) status: String,
    pub(super) undo_stack: Vec<HistoryAction>,
    pub(super) redo_stack: Vec<HistoryAction>,
    history_pushes: usize,
    undo_disabled: bool,
    pub(super) pending_delete: bool,
    storage: BTreeMap<String, String>,
}

fn short_title(title: &str) -> String {
    if title.chars().count() > 60 {
        let mut cut: String = title.chars().take(57).collect();
        loop {
            match cut.chars().last() {
                Some(ch) if ch.is_whitespace() => {
                    cut.pop();
                }
                _ => break,
            }
        }
        format!("{cut}…")
    } else {
        title.to_string()
    }
}

impl SlidesModel {
    fn build(titles: &[&str], with_title_elements: bool, thumb_keys: Option<&[&str]>) -> Self {
        let mut nodes = Vec::new();
        for (index, title) in titles.iter().enumerate() {
            let key = match thumb_keys {
                Some(keys) => keys.get(index).copied().unwrap_or("").to_string(),
                None => index.to_string(),
            };
            nodes.push(SlideNode {
                key,
                index: index as u32,
                title_attr: (*title).to_string(),
                title_element: if with_title_elements {
                    Some((*title).to_string())
                } else {
                    None
                },
            });
        }
        let order: Vec<usize> = (0..nodes.len()).collect();
        Self {
            nodes,
            order,
            rows: Vec::new(),
            windowed: false,
            window_reject: false,
            sidebar_present: true,
            status: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            history_pushes: 0,
            undo_disabled: true,
            pending_delete: false,
            storage: BTreeMap::new(),
        }
    }

    pub fn new_rail_fixture() -> Self {
        Self::build(&["A", "B", "C", "D"], false, Some(&["a", "b", "c", "d"]))
    }

    pub fn new_reorder_fixture(titles: &[&str]) -> Self {
        Self::build(titles, true, None)
    }

    pub fn set_windowed(&mut self, windowed: bool) {
        self.windowed = windowed;
    }

    pub fn set_window_reject(&mut self, reject: bool) {
        self.window_reject = reject;
    }

    pub fn set_sidebar_present(&mut self, present: bool) {
        self.sidebar_present = present;
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn undo_disabled(&self) -> bool {
        self.undo_disabled
    }

    pub fn history_pushes(&self) -> usize {
        self.history_pushes
    }

    pub fn sidebar_direct_thumbs(&self) -> usize {
        0
    }

    pub fn rail_child_count(&self) -> usize {
        self.order.len()
    }

    pub fn node_order(&self) -> Vec<usize> {
        self.order.clone()
    }

    pub fn order_string(&self) -> String {
        self.order
            .iter()
            .map(|id| self.nodes[*id].title_attr.as_str())
            .collect::<Vec<_>>()
            .join("")
    }

    pub fn key_order_string(&self) -> String {
        self.order
            .iter()
            .map(|id| self.nodes[*id].key.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn persisted(&self) -> Option<Vec<String>> {
        let raw = self.storage.get(STORE_KEY)?;
        serde_json::from_str::<Vec<String>>(raw).ok()
    }

    pub fn panel_labels(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.label.clone()).collect()
    }

    pub fn checked_keys(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| row.key.clone())
            .collect()
    }

    pub fn checked_indices(&self) -> Vec<u32> {
        self.rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| row.index)
            .collect()
    }

    pub(super) fn update_undo_ui(&mut self) {
        self.undo_disabled = self.undo_stack.is_empty();
    }

    pub(super) fn render_rows(&mut self) {
        let order = self.order.clone();
        let mut rows = Vec::new();
        for id in order {
            let node = self.nodes[id].clone();
            let label = match &node.title_element {
                Some(title) if !title.is_empty() => {
                    format!("Slide {} — {}", node.index + 1, short_title(title))
                }
                _ => format!("Slide {}", node.index + 1),
            };
            rows.push(Row {
                node_id: id,
                index: node.index,
                key: node.key,
                label,
                checked: false,
            });
        }
        self.rows = rows;
    }

    pub(super) fn reselect_keys(&mut self, keys: &[String]) {
        for row in &mut self.rows {
            row.checked = keys.iter().any(|key| key == &row.key);
        }
    }

    pub fn open_panel(&mut self) {
        self.status.clear();
        self.render_rows();
        self.update_undo_ui();
    }

    pub fn select(&mut self, indices: &[u32]) {
        for row in &mut self.rows {
            row.checked = false;
        }
        for index in indices {
            for row in &mut self.rows {
                if row.index == *index {
                    row.checked = true;
                }
            }
        }
    }

    fn persist_order(&mut self) {
        let keys: Vec<String> = self
            .order
            .iter()
            .map(|id| self.nodes[*id].key.clone())
            .collect();
        if let Ok(raw) = serde_json::to_string(&keys) {
            self.storage.insert(STORE_KEY.to_string(), raw);
        }
    }

    pub(super) fn restore_order(&mut self, ordered: &[usize]) -> bool {
        if !self.sidebar_present || ordered.is_empty() {
            return false;
        }
        if self.windowed {
            if self.window_reject {
                return false;
            }
            let mut missing = 0usize;
            for index in 0..self.nodes.len() {
                if !ordered.contains(&index) {
                    missing += 1;
                }
            }
            if missing > 0 {
                return false;
            }
            self.order = ordered.to_vec();
            self.persist_order();
            return true;
        }
        self.order = ordered.to_vec();
        self.persist_order();
        true
    }

    pub(super) fn push_undo(&mut self, action: HistoryAction) {
        self.history_pushes += 1;
        self.undo_stack.push(action);
        self.redo_stack.clear();
        self.update_undo_ui();
    }

    pub(super) fn selected_entries(&self) -> Vec<(usize, String)> {
        self.rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| (row.node_id, row.key.clone()))
            .collect()
    }

    pub(super) fn same_order(first: &[usize], second: &[usize]) -> bool {
        first == second
    }

    pub(super) fn swap(nodes: &mut [usize], at: usize) {
        nodes.swap(at, at + 1);
    }

    pub(super) fn reordered(nodes: &[usize], moving: &[usize], direction: i32) -> Vec<usize> {
        let mut next = nodes.to_vec();
        if direction > 0 {
            if next.len() < 2 {
                return next;
            }
            let mut i = next.len() - 2;
            loop {
                if moving.contains(&next[i]) && !moving.contains(&next[i + 1]) {
                    Self::swap(&mut next, i);
                }
                if i == 0 {
                    break;
                }
                i -= 1;
            }
        } else {
            for i in 1..next.len() {
                if moving.contains(&next[i]) && !moving.contains(&next[i - 1]) {
                    Self::swap(&mut next, i - 1);
                }
            }
        }
        next
    }

    pub(super) fn moved_positions(after: &[usize], moving: &[usize]) -> String {
        let positions: Vec<String> = after
            .iter()
            .enumerate()
            .filter_map(|(index, id)| {
                if moving.contains(id) {
                    Some((index + 1).to_string())
                } else {
                    None
                }
            })
            .collect();
        positions.join(", ")
    }
}
