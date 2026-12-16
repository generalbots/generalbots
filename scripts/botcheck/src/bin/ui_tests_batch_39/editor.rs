use super::anchors::ensure_anchors;
use super::model::{
    char_len, clamp_i64, flat_text, kind_of, make_block, slice_chars, Model, SnapshotSummary, Window,
};
use super::support::regex;

#[derive(Clone, Debug)]
pub struct Selection {
    pub start_block: usize,
    pub start_local: usize,
    pub end_block: usize,
    pub end_local: usize,
    pub backward: bool,
}

impl Selection {
    pub fn quote(&self, model: &Model) -> String {
        let start = match model.blocks.get(self.start_block) {
            Some(block) => block,
            None => return String::new(),
        };
        if self.start_block == self.end_block {
            return slice_chars(
                &start.text,
                self.start_local.min(char_len(&start.text)),
                self.end_local.min(char_len(&start.text)),
            );
        }
        let end = match model.blocks.get(self.end_block) {
            Some(block) => block,
            None => return String::new(),
        };
        let mut parts = Vec::new();
        parts.push(slice_chars(&start.text, self.start_local, char_len(&start.text)));
        if self.end_block > self.start_block + 1 {
            for block in &model.blocks[self.start_block + 1..self.end_block] {
                if !block.text.is_empty() {
                    parts.push(block.text.clone());
                }
            }
        }
        parts.push(slice_chars(&end.text, 0, self.end_local.min(char_len(&end.text))));
        parts.join("\n")
    }
}

#[derive(Clone, Debug)]
pub struct MountedNode {
    pub index: usize,
    pub tag: String,
    pub text: String,
    pub source_html: String,
    pub offset_height: i64,
    pub rect_height: f64,
    pub listeners_load: usize,
    pub dirty: bool,
    pub review_anchor: String,
}

#[derive(Clone, Debug)]
struct UndoEntry {
    block_index: usize,
    before: String,
    after: String,
}

#[derive(Clone, Debug)]
struct PendingInput {
    index: usize,
    before: String,
}

pub struct Editor {
    pub model: Model,
    pub host_scroll_top: i64,
    pub viewport_height: i64,
    pub client_height: i64,
    pub article_offset: i64,
    pub mounted: Vec<MountedNode>,
    pub selection: Option<Selection>,
    pub pending_selection: Option<Selection>,
    pub revision: u64,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
    pending_input: Option<PendingInput>,
    pub immediate_timeouts: bool,
}

fn node_text(html: &str) -> String {
    let tags = regex("<[^>]*>");
    let spaced = tags.replace_all(html, " ");
    spaced
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn start_tag(html: &str) -> String {
    let trimmed = html.trim_start().to_lowercase();
    if trimmed.starts_with("<figure") || trimmed.starts_with("<img") {
        "img".to_string()
    } else {
        "p".to_string()
    }
}

impl Editor {
    pub fn open(html: &str) -> Self {
        let model = Model::build(html);
        let revision = model.revision;
        let mut editor = Self {
            model,
            host_scroll_top: 0,
            viewport_height: 800,
            client_height: 800,
            article_offset: 0,
            mounted: Vec::new(),
            selection: None,
            pending_selection: None,
            revision,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_input: None,
            immediate_timeouts: false,
        };
        let win = editor.model.window_for(0, editor.viewport_height);
        editor.mount_window(win);
        editor
    }

    pub fn mount_window(&mut self, win: Window) {
        ensure_anchors(&mut self.model);
        let mut nodes = Vec::new();
        for index in win.start..win.end {
            if let Some(block) = self.model.blocks.get(index) {
                let tag = start_tag(&block.html);
                let listeners = if tag == "img" { 1 } else { 0 };
                nodes.push(MountedNode {
                    index,
                    tag,
                    text: node_text(&block.html),
                    source_html: block.html.clone(),
                    offset_height: 0,
                    rect_height: 0.0,
                    listeners_load: listeners,
                    dirty: false,
                    review_anchor: block.anchor_id.clone(),
                });
            }
        }
        self.mounted = nodes;
        self.sync_anchors();
    }

    pub fn sync_anchors(&mut self) {
        ensure_anchors(&mut self.model);
        let ids: Vec<String> = self
            .mounted
            .iter()
            .map(|node| {
                self.model
                    .blocks
                    .get(node.index)
                    .map(|block| block.anchor_id.clone())
                    .unwrap_or_default()
            })
            .collect();
        for (node, id) in self.mounted.iter_mut().zip(ids) {
            node.review_anchor = id;
        }
    }

    pub fn render(&mut self, scroll_top: Option<i64>, anchor_enabled: bool) -> Window {
        let host_top = scroll_top.unwrap_or(self.host_scroll_top);
        let content_top = (host_top - self.article_offset).max(0);
        let anchor = if anchor_enabled {
            Some(self.model.anchor_for(content_top))
        } else {
            None
        };
        let viewport = if self.viewport_height > 0 {
            self.viewport_height
        } else {
            self.model.page_h
        };
        let win = self.model.window_for(content_top, viewport);
        self.mount_window(win.clone());
        match anchor {
            Some(value) => {
                self.host_scroll_top =
                    (self.model.scroll_for_anchor(&value) + self.article_offset).max(0);
            }
            None => {
                self.host_scroll_top = (host_top + self.article_offset).max(0);
            }
        }
        win
    }

    pub fn sync_mounted(&mut self) {
        let mut changed = false;
        for node in &mut self.mounted {
            if !node.dirty {
                continue;
            }
            let html = if node.tag == "img" {
                node.source_html.clone()
            } else {
                format!("<{}>{}</{}>", node.tag, node.text, node.tag)
            };
            if let Some(block) = self.model.blocks.get_mut(node.index) {
                if block.html != html {
                    block.html = html;
                    changed = true;
                }
                let kind = kind_of(&block.html);
                let text = flat_text(&block.html);
                block.kind = kind;
                block.text = text;
            }
            node.dirty = false;
        }
        if changed {
            self.model.reindex();
        }
    }

    pub fn begin_input(&mut self, index: usize) {
        self.sync_mounted();
        let before = self
            .model
            .blocks
            .get(index)
            .map(|block| block.html.clone())
            .unwrap_or_default();
        self.pending_input = Some(PendingInput { index, before });
        for node in &mut self.mounted {
            if node.index == index {
                node.dirty = true;
            }
        }
    }

    pub fn modify_node_text(&mut self, mounted_pos: usize, suffix: &str) {
        if let Some(node) = self.mounted.get_mut(mounted_pos) {
            node.text.push_str(suffix);
        }
    }

    pub fn commit_input(&mut self) -> bool {
        let pending = match self.pending_input.take() {
            Some(value) => value,
            None => {
                self.sync_mounted();
                return false;
            }
        };
        self.sync_mounted();
        let after = match self.model.blocks.get(pending.index) {
            Some(block) => block.html.clone(),
            None => return false,
        };
        if after == pending.before {
            return false;
        }
        self.undo_stack.push(UndoEntry {
            block_index: pending.index,
            before: pending.before,
            after,
        });
        self.redo_stack.clear();
        self.model.bump("edit");
        self.revision = self.model.revision;
        true
    }

    fn apply_block_html(&mut self, index: usize, html: &str) {
        let old_id = match self.model.blocks.get(index) {
            Some(block) => block.id.clone(),
            None => return,
        };
        let uid = self.model.alloc_uid();
        let mut block = make_block(html, index, uid);
        block.id = old_id;
        self.model.blocks[index] = block;
        self.model.reindex();
        let start = self.model.blocks[index].start_y;
        self.render(Some(start), false);
    }

    pub fn undo(&mut self) -> bool {
        self.commit_input();
        let entry = match self.undo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        let index = entry.block_index;
        let before = entry.before.clone();
        self.redo_stack.push(entry);
        self.apply_block_html(index, &before);
        self.model.bump("undo");
        self.revision = self.model.revision;
        true
    }

    pub fn redo(&mut self) -> bool {
        let entry = match self.redo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        let index = entry.block_index;
        let after = entry.after.clone();
        self.undo_stack.push(entry);
        self.apply_block_html(index, &after);
        self.model.bump("redo");
        self.revision = self.model.revision;
        true
    }

    pub fn serialize(&mut self) -> String {
        self.sync_mounted();
        self.model.serialize()
    }

    pub fn assign_inner_html(&mut self, html: &str) -> SnapshotSummary {
        self.apply_remote(html, None)
    }

    pub fn apply_remote(&mut self, html: &str, revision: Option<u64>) -> SnapshotSummary {
        self.sync_mounted();
        if let Some(rev) = revision {
            if rev == self.model.revision && self.model.serialize() == html {
                return SnapshotSummary {
                    revision: self.model.revision,
                    applied: false,
                    changed: Vec::new(),
                    changed_from: 0,
                    changed_to: 0,
                    reused: 0,
                    added: 0,
                    removed: 0,
                    blocks: self.model.blocks.len(),
                };
            }
        }
        let content_top = (self.host_scroll_top - self.article_offset).max(0);
        let anchor_index = self.model.block_at_y(content_top);
        let anchor_block = self.model.blocks.get(anchor_index).cloned();
        let delta = anchor_block
            .as_ref()
            .map(|block| (content_top - block.start_y).max(0))
            .unwrap_or(0);
        let selection = self.selection.clone();
        let start_id = selection
            .as_ref()
            .and_then(|sel| self.model.blocks.get(sel.start_block))
            .map(|block| block.id.clone());
        let end_id = selection
            .as_ref()
            .and_then(|sel| self.model.blocks.get(sel.end_block))
            .map(|block| block.id.clone());
        let summary = self.model.apply_snapshot(html, revision);
        self.revision = self.model.revision;
        let kept_index = anchor_block
            .as_ref()
            .map(|block| self.model.index_of_id(&block.id, anchor_index));
        let top = match kept_index.and_then(|index| self.model.blocks.get(index)) {
            Some(kept) => (kept.start_y + delta.min(kept.height.max(0))).max(0),
            None => content_top,
        };
        self.render(Some(top + self.article_offset), false);
        if let Some(sel) = selection {
            if let (Some(sid), Some(eid)) = (start_id, end_id) {
                let start_block = self.model.index_of_id(&sid, sel.start_block);
                let end_block = self.model.index_of_id(&eid, sel.end_block);
                let start_len = self
                    .model
                    .blocks
                    .get(start_block)
                    .map(|block| char_len(&block.text))
                    .unwrap_or(0);
                let end_len = self
                    .model
                    .blocks
                    .get(end_block)
                    .map(|block| char_len(&block.text))
                    .unwrap_or(0);
                self.selection = Some(Selection {
                    start_block,
                    start_local: clamp_i64(sel.start_local as i64, 0, start_len),
                    end_block,
                    end_local: clamp_i64(sel.end_local as i64, 0, end_len),
                    backward: sel.backward,
                });
            }
        }
        summary
    }
}
