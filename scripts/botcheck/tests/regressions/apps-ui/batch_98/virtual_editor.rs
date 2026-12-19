//! Virtual editor controller core.

use super::virtual_model::{
    anchor_for, build, global_offset, scroll_for_anchor, serialize, window_for, Model, Window,
    WindowOptions, PAGE_H,
};
use super::virtual_search::{replace, search, ReplaceResult, SearchOptions, SearchMatch};
use super::virtual_ops::{replace_block_html, should_virtualize};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct SelectionSaved {
    pub(super) anchor_block: usize,
    pub(super) anchor_local: i64,
    pub(super) anchor_global: i64,
    pub(super) focus_block: usize,
    pub(super) focus_local: i64,
    pub(super) focus_global: i64,
    pub(super) start_block: usize,
    pub(super) start_local: i64,
    pub(super) start_global: i64,
    pub(super) end_block: usize,
    pub(super) end_local: i64,
    pub(super) end_global: i64,
    pub(super) backward: bool,
}

#[derive(Clone, Debug)]
enum UndoEntry {
    Block { index: usize, before: String, after: String },
    Range { start: usize, before: Vec<String>, after: Vec<String> },
}

#[derive(Clone, Debug)]
struct PendingInput {
    index: usize,
    before_html: String,
}

#[derive(Clone, Debug)]
pub(super) struct PrintWrapper {
    pub(super) page: usize,
    pub(super) blocks: Vec<usize>,
    pub(super) text: String,
}

#[derive(Clone, Debug)]
pub(super) struct PrintPrep {
    pub(super) pages: usize,
    pub(super) blocks: usize,
}

pub(super) struct VirtualEditor {
    pub(super) model: Model,
    pub(super) viewport: i64,
    pub(super) window: Option<Window>,
    pub(super) scroll_top: i64,
    pub(super) mounted_texts: BTreeMap<usize, String>,
    pub(super) selection: Option<SelectionSaved>,
    pub(super) undo_stack: Vec<UndoEntry>,
    pub(super) redo_stack: Vec<UndoEntry>,
    pub(super) select_all_range: bool,
    pub(super) printing: bool,
    pub(super) print_window: Option<Window>,
    pub(super) print_scroll_top: i64,
    pub(super) print_wrappers: Vec<PrintWrapper>,
    pub(super) pending_input: Option<PendingInput>,
    pub(super) pending_split: Option<(usize, String)>,
}

impl VirtualEditor {
    pub(super) fn mount_window(&mut self, win: Window) {
        self.mounted_texts.clear();
        for index in win.start..win.end {
            if let Some(block) = self.model.blocks.get(index) {
                self.mounted_texts.insert(index, block.text.clone());
            }
        }
        self.window = Some(win);
    }

    pub(super) fn refresh_mount(&mut self) {
        let win = window_for(
            &self.model,
            self.scroll_top,
            self.viewport,
            WindowOptions::default(),
        );
        self.mount_window(win);
    }

    pub(super) fn attach(html: &str) -> Self {
        let model = build(html, Some(PAGE_H));
        let mut editor = Self {
            model,
            viewport: 800,
            window: None,
            scroll_top: 0,
            mounted_texts: BTreeMap::new(),
            selection: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            select_all_range: false,
            printing: false,
            print_window: None,
            print_scroll_top: 0,
            print_wrappers: Vec::new(),
            pending_input: None,
            pending_split: None,
        };
        let win = window_for(&editor.model, 0, editor.viewport, WindowOptions::default());
        editor.mount_window(win);
        editor
    }

    pub(super) fn after_load(html: &str, force: bool, marker: &mut Option<String>) -> Option<Self> {
        let model = build(html, Some(PAGE_H));
        if !force && !should_virtualize(&model) {
            return None;
        }
        *marker = Some("true".to_string());
        Some(Self::attach(html))
    }

    pub(super) fn render(&mut self, scroll_top: i64) -> Window {
        self.scroll_top = scroll_top.max(0);
        let anchor = anchor_for(&self.model, self.scroll_top);
        let win = window_for(
            &self.model,
            self.scroll_top,
            self.viewport,
            WindowOptions::default(),
        );
        self.mount_window(win.clone());
        let settled = scroll_for_anchor(&self.model, anchor);
        if settled >= 0 {
            self.scroll_top = settled;
        }
        win
    }

    pub(super) fn mounted_indices(&self) -> Vec<usize> {
        match &self.window {
            Some(win) => (win.start..win.end).collect(),
            None => Vec::new(),
        }
    }

    pub(super) fn mounted_text(&self, index: usize) -> String {
        match self.mounted_texts.get(&index) {
            Some(value) => value.clone(),
            None => match self.model.blocks.get(index) {
                Some(block) => block.text.clone(),
                None => String::new(),
            },
        }
    }

    pub(super) fn set_selection_range(&mut self, block_index: usize, start_local: i64, end_local: i64) {
        let start_global = global_offset(&self.model, block_index, start_local);
        let end_global = global_offset(&self.model, block_index, end_local);
        self.selection = Some(SelectionSaved {
            anchor_block: block_index,
            anchor_local: start_local,
            anchor_global: start_global,
            focus_block: block_index,
            focus_local: end_local,
            focus_global: end_global,
            start_block: block_index,
            start_local: start_local,
            start_global,
            end_block: block_index,
            end_local: end_local,
            end_global,
            backward: false,
        });
    }

    pub(super) fn capture_selection(&self) -> Option<SelectionSaved> {
        if let Some(selection) = &self.selection {
            return Some(selection.clone());
        }
        let win = self.window.as_ref()?;
        if win.start >= win.end {
            return None;
        }
        let block_index = win.start;
        let point = |local: i64, block: usize| {
            let global = global_offset(&self.model, block, local);
            (block, local, global)
        };
        let (start_block, start_local, start_global) = point(0, block_index);
        let (end_block, end_local, end_global) = point(0, block_index);
        Some(SelectionSaved {
            anchor_block: start_block,
            anchor_local: start_local,
            anchor_global: start_global,
            focus_block: end_block,
            focus_local: end_local,
            focus_global: end_global,
            start_block,
            start_local,
            start_global,
            end_block,
            end_local,
            end_global,
            backward: false,
        })
    }

    pub(super) fn restore_selection(&mut self, saved: SelectionSaved) -> bool {
        let mounted = match &self.window {
            Some(win) => {
                saved.start_block >= win.start
                    && saved.start_block < win.end
                    && saved.end_block >= win.start
                    && saved.end_block < win.end
            }
            None => false,
        };
        if !mounted {
            return false;
        }
        self.selection = Some(saved);
        true
    }

    pub(super) fn selection_text(&self) -> String {
        let selection = match &self.selection {
            Some(value) => value,
            None => return String::new(),
        };
        let block = match self.model.blocks.get(selection.start_block) {
            Some(value) => value,
            None => return String::new(),
        };
        let start = selection.start_local.max(0).min(block.text.len() as i64) as usize;
        let end = selection.end_local.max(0).min(block.text.len() as i64) as usize;
        if start <= end && end <= block.text.len() {
            block.text[start..end].to_string()
        } else {
            String::new()
        }
    }

    pub(super) fn begin_input(&mut self, input_type: &str, index: usize) {
        if input_type.is_empty() {
            return;
        }
        let before = match self.model.blocks.get(index) {
            Some(block) => block.html.clone(),
            None => String::new(),
        };
        self.pending_input = Some(PendingInput {
            index,
            before_html: before,
        });
    }

    pub(super) fn append_mounted_text(&mut self, index: usize, suffix: &str) {
        let current = self.mounted_text(index);
        let next = format!("{current}{suffix}");
        self.mounted_texts.insert(index, next);
    }

    pub(super) fn insert_split_after(&mut self, index: usize, text: &str) {
        self.pending_split = Some((index, text.to_string()));
    }

    pub(super) fn commit_input(&mut self) -> bool {
        let pending = match self.pending_input.take() {
            Some(value) => value,
            None => return false,
        };
        if let Some((index, text)) = self.pending_split.take() {
            let html = format!("<p>{text}</p>");
            let mut block = super::virtual_ops::make_block_from_html(&html);
            let insert_at = (index + 1).min(self.model.blocks.len());
            block.id = format!("vb-{insert_at}");
            self.model.blocks.insert(insert_at, block);
            super::virtual_model::reindex(&mut self.model);
            self.undo_stack.push(UndoEntry::Range {
                start: insert_at,
                before: Vec::new(),
                after: vec![html],
            });
            self.redo_stack.clear();
            self.refresh_mount();
            return true;
        }
        let text = self.mounted_text(pending.index);
        let next_html = format!("<p>{text}</p>");
        if next_html == pending.before_html {
            return false;
        }
        if let Some(block) = self.model.blocks.get_mut(pending.index) {
            block.html = next_html.clone();
            block.text = super::virtual_model::flat_text(&next_html);
            block.kind = super::virtual_model::kind_of(&next_html);
            block.measured_height = 0;
        }
        super::virtual_model::reindex(&mut self.model);
        self.undo_stack.push(UndoEntry::Block {
            index: pending.index,
            before: pending.before_html,
            after: next_html,
        });
        self.redo_stack.clear();
        self.refresh_mount();
        true
    }

    fn apply_entry(&mut self, entry: &UndoEntry, before: bool) {
        match entry {
            UndoEntry::Block { index, before: old, after: new } => {
                let html = if before { old } else { new };
                replace_block_html(&mut self.model, *index, html);
            }
            UndoEntry::Range { start, before: old, after: new } => {
                let (target, other_len) = if before {
                    (old.clone(), new.len())
                } else {
                    (new.clone(), old.len())
                };
                let start_index = (*start).min(self.model.blocks.len());
                let mut removed = 0usize;
                while removed < other_len && start_index < self.model.blocks.len() {
                    self.model.blocks.remove(start_index);
                    removed += 1;
                }
                for (offset, html) in target.iter().enumerate() {
                    let mut block = super::virtual_ops::make_block_from_html(html);
                    block.id = format!("vb-{}", start_index + offset);
                    let insert_at = (start_index + offset).min(self.model.blocks.len());
                    self.model.blocks.insert(insert_at, block);
                }
                super::virtual_model::reindex(&mut self.model);
            }
        }
        self.refresh_mount();
    }

    pub(super) fn undo(&mut self) -> bool {
        let entry = match self.undo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        self.redo_stack.push(entry.clone());
        self.apply_entry(&entry, true);
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        let entry = match self.redo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        self.undo_stack.push(entry.clone());
        self.apply_entry(&entry, false);
        true
    }

    pub(super) fn apply_block_html(&mut self, index: usize, html: &str) {
        replace_block_html(&mut self.model, index, html);
        self.refresh_mount();
    }

    pub(super) fn serialize(&self) -> String {
        serialize(&self.model)
    }

    pub(super) fn search_in(&self, query: &str, options: &SearchOptions) -> Vec<SearchMatch> {
        search(&self.model, query, options)
    }

    pub(super) fn replace_in(
        &mut self,
        query: &str,
        options: &SearchOptions,
        replacement: &str,
        mode: &str,
        target: Option<(usize, usize, usize)>,
    ) -> ReplaceResult {
        let result = replace(&mut self.model, query, options, replacement, mode, target);
        self.refresh_mount();
        result
    }
}
