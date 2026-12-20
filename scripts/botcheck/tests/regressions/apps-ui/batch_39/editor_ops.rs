use super::anchors::{anchor_id_for, ensure_anchors, resolve, ModelAnchor, Resolved};
use super::editor::{Editor, Selection};
use super::heights::{self, MeasureResult};
use super::model::{char_len, clamp_i64, slice_chars};
use super::outline::{self, Section};

impl Editor {
    pub fn set_selection_in_block(&mut self, block_index: usize, start: usize, end: usize) {
        self.selection = Some(Selection {
            start_block: block_index,
            start_local: start,
            end_block: block_index,
            end_local: end,
            backward: false,
        });
    }

    pub fn capture_selection(&self) -> Option<Selection> {
        self.selection.clone()
    }

    pub fn restore_selection(&mut self, selection: Selection) -> bool {
        let start_block = match self.model.blocks.get(selection.start_block) {
            Some(block) => char_len(&block.text),
            None => return false,
        };
        let end_block = match self.model.blocks.get(selection.end_block) {
            Some(block) => char_len(&block.text),
            None => return false,
        };
        self.selection = Some(Selection {
            start_block: selection.start_block,
            start_local: clamp_i64(selection.start_local as i64, 0, start_block),
            end_block: selection.end_block,
            end_local: clamp_i64(selection.end_local as i64, 0, end_block),
            backward: selection.backward,
        });
        true
    }

    pub fn selection_quote(&self) -> String {
        match &self.selection {
            Some(sel) => sel.quote(&self.model),
            None => String::new(),
        }
    }

    pub fn capture_anchor(&mut self) -> Option<ModelAnchor> {
        ensure_anchors(&mut self.model);
        let saved = self.capture_selection()?;
        let start_block = self.model.blocks.get(saved.start_block)?.clone();
        let end_block = self.model.blocks.get(saved.end_block)?.clone();
        let start_id = anchor_id_for(&mut self.model, saved.start_block);
        let end_id = anchor_id_for(&mut self.model, saved.end_block);
        let start_local = clamp_i64(saved.start_local as i64, 0, char_len(&start_block.text));
        let end_local = clamp_i64(saved.end_local as i64, 0, char_len(&end_block.text));
        let quote = if saved.start_block == saved.end_block {
            slice_chars(&start_block.text, start_local, end_local)
        } else {
            let sel = Selection {
                start_block: saved.start_block,
                start_local,
                end_block: saved.end_block,
                end_local,
                backward: false,
            };
            sel.quote(&self.model)
        };
        let quote: String = quote.chars().take(240).collect();
        Some(ModelAnchor {
            anchor_id: start_id,
            offset: start_local,
            end_anchor_id: Some(end_id),
            end_offset: Some(end_local),
            block_index: Some(saved.start_block),
            end_block_index: Some(saved.end_block),
            start_global: self.model.global_offset(saved.start_block, start_local),
            end_global: self.model.global_offset(saved.end_block, end_local),
            backward: saved.backward,
            quote,
        })
    }

    pub fn span(&mut self, anchor: &ModelAnchor) -> Option<Resolved> {
        resolve(&mut self.model, anchor)
    }

    pub fn reveal(&mut self, anchor: &ModelAnchor) -> Option<Resolved> {
        let found = resolve(&mut self.model, anchor)?;
        let block_start = self
            .model
            .blocks
            .get(found.block_index)
            .map(|block| block.start_y)
            .unwrap_or(0);
        let viewport = if self.client_height > 0 {
            self.client_height
        } else {
            self.model.page_h
        };
        let win = self.model.window_for(block_start, viewport);
        self.mount_window(win);
        self.host_scroll_top = (block_start + self.article_offset).max(0);
        self.selection = Some(Selection {
            start_block: found.block_index,
            start_local: found.offset,
            end_block: found.block_index,
            end_local: found.end_offset,
            backward: false,
        });
        Some(found)
    }

    pub fn measure_heights(&mut self) -> MeasureResult {
        let content_top = (self.host_scroll_top - self.article_offset).max(0);
        let anchor_index = self.model.block_at_y(content_top);
        let anchor_block = self.model.blocks.get(anchor_index).cloned();
        let delta = anchor_block
            .as_ref()
            .map(|block| (content_top - block.start_y).max(0))
            .unwrap_or(0);
        let heights: Vec<(usize, i64)> = self
            .mounted
            .iter()
            .map(|node| {
                (
                    node.index,
                    heights::node_height(Some(node.rect_height), node.offset_height),
                )
            })
            .collect();
        let result = heights::measure_mounted(&heights, &mut self.model);
        if result.changed == 0 {
            return result;
        }
        let kept_index = anchor_block
            .as_ref()
            .map(|block| self.model.index_of_id(&block.id, anchor_index));
        let top = match kept_index.and_then(|index| self.model.blocks.get(index)) {
            Some(kept) => (kept.start_y + delta).max(0),
            None => content_top,
        };
        self.render(Some(top + self.article_offset), false);
        self.host_scroll_top = (top + self.article_offset).max(0);
        result
    }

    pub fn dispatch_image_load(&mut self) -> bool {
        if !self
            .mounted
            .iter()
            .any(|node| node.tag == "img" && node.listeners_load > 0)
        {
            return false;
        }
        if self.immediate_timeouts {
            self.measure_heights();
            return true;
        }
        false
    }

    pub fn outline_sections(&mut self) -> Vec<Section> {
        outline::sections(&mut self.model)
    }

    pub fn outline_active(&mut self) -> Option<String> {
        let content_top = (self.host_scroll_top - self.article_offset).max(0);
        outline::active_id(&mut self.model, content_top)
    }

    pub fn outline_go_to(&mut self, id: &str) -> bool {
        let sections = outline::sections(&mut self.model);
        let section = match sections.iter().find(|section| section.id == id) {
            Some(found) => found.clone(),
            None => return false,
        };
        let block = match self.model.blocks.get(section.block_index) {
            Some(found) => found.clone(),
            None => return false,
        };
        let is_mounted = self
            .mounted
            .iter()
            .any(|node| node.index == section.block_index);
        if !is_mounted {
            let viewport = if self.client_height > 0 {
                self.client_height
            } else {
                self.model.page_h
            };
            let win = self.model.window_for(block.start_y, viewport);
            self.mount_window(win);
        }
        self.host_scroll_top = (block.start_y + self.article_offset).max(0);
        true
    }

    pub fn mounted_indices(&self) -> Vec<usize> {
        self.mounted.iter().map(|node| node.index).collect()
    }
}
