//! Virtual editor clipboard, print cycle, projections and docs nav simulation.

use super::virtual_editor::{PrintPrep, PrintWrapper, VirtualEditor};
use super::virtual_model::{global_offset, offset_to_block, Model};
use super::virtual_ops::{
    copy_range, measure_article_lines, page_segments, print_html, stats, CopyPayload, LineInfo,
    PageSegment, Stats,
};
use super::virtual_search::SearchOptions;
use std::collections::BTreeMap;

impl VirtualEditor {
    pub(super) fn copy_all(&self) -> CopyPayload {
        copy_range(&self.model, 0, self.model.text_length)
    }

    pub(super) fn copy_range(&self, start: i64, end: i64) -> CopyPayload {
        copy_range(&self.model, start, end)
    }

    pub(super) fn stats(&self) -> Stats {
        stats(&self.model)
    }

    pub(super) fn word_count(&self) -> i64 {
        stats(&self.model).words
    }

    pub(super) fn pages(&self) -> Vec<PageSegment> {
        page_segments(&self.model)
    }

    pub(super) fn print_html(&self) -> String {
        print_html(&self.model)
    }

    pub(super) fn measure_lines(&self) -> Vec<LineInfo> {
        measure_article_lines(&self.model)
    }

    pub(super) fn dispatch_ctrl_a(&mut self) {
        self.select_all_range = true;
        if let Some(win) = &self.window {
            if win.start < win.end {
                self.set_selection_range(win.start, 0, 0);
            }
        }
    }

    pub(super) fn dispatch_copy(&mut self) -> CopyEvent {
        let mut event = CopyEvent { data: BTreeMap::new(), default_prevented: false };
        let whole = self.select_all_range || match &self.selection {
            Some(saved) => {
                saved.start_global == 0 && saved.end_global >= self.model.text_length
            }
            None => false,
        };
        if !whole {
            return event;
        }
        let payload = copy_range(&self.model, 0, self.model.text_length);
        event.data.insert("text/plain".to_string(), payload.text);
        event.data.insert("text/html".to_string(), payload.html);
        event.default_prevented = true;
        event
    }

    pub(super) fn prepare_print(&mut self) -> Option<PrintPrep> {
        if self.printing {
            return Some(PrintPrep {
                pages: self.model.page_count,
                blocks: self.model.blocks.len(),
            });
        }
        self.printing = true;
        self.print_window = self.window.clone();
        self.print_scroll_top = self.scroll_top;
        self.print_wrappers.clear();
        let pages = page_segments(&self.model);
        for page in &pages {
            let mut blocks = Vec::new();
            let mut text = String::new();
            for index in page.start..page.end {
                if let Some(block) = self.model.blocks.get(index) {
                    if block.kind == "page-break" {
                        continue;
                    }
                    blocks.push(index);
                    text.push_str(&block.text);
                    text.push(' ');
                }
            }
            self.print_wrappers.push(PrintWrapper { page: page.page, blocks, text });
        }
        Some(PrintPrep { pages: self.model.page_count, blocks: self.model.blocks.len() })
    }

    pub(super) fn finish_print(&mut self) -> bool {
        if !self.printing {
            return false;
        }
        self.printing = false;
        self.print_wrappers.clear();
        if let Some(win) = self.print_window.take() {
            self.mount_window(win);
        } else {
            self.refresh_mount();
        }
        self.scroll_top = self.print_scroll_top;
        true
    }

    pub(super) fn print_block_count(&self) -> usize {
        let mut total = 0usize;
        for wrapper in &self.print_wrappers {
            total += wrapper.blocks.len();
        }
        total
    }

    pub(super) fn offset_to_block(&self, offset: i64) -> (usize, i64) {
        offset_to_block(&self.model, offset)
    }

    pub(super) fn global_offset(&self, index: usize, local: i64) -> i64 {
        global_offset(&self.model, index, local)
    }
}

pub(super) struct CopyEvent {
    pub(super) data: BTreeMap<String, String>,
    pub(super) default_prevented: bool,
}

pub(super) struct NavSim {
    undo: Option<Model>,
}

impl NavSim {
    pub(super) fn new() -> Self {
        Self { undo: None }
    }

    pub(super) fn replace_all(
        &mut self,
        editor: &mut VirtualEditor,
        query: &str,
        replacement: &str,
    ) -> usize {
        self.undo = Some(editor.model.clone());
        let result = editor.replace_in(query, &SearchOptions::default(), replacement, "all", None);
        result.count
    }

    pub(super) fn undo_replace(&mut self, editor: &mut VirtualEditor) -> bool {
        let previous = match self.undo.take() {
            Some(value) => value,
            None => return false,
        };
        editor.model = previous;
        editor.refresh_mount();
        true
    }
}

pub(super) fn open_virtual(html: &str) -> (VirtualEditor, usize) {
    let editor = VirtualEditor::attach(html);
    let mounted = editor.mounted_indices().len();
    (editor, mounted)
}
