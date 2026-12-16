//! Bulk move/delete/undo/redo operations for `SlidesModel`.

use super::slides_model::{HistoryAction, SlidesModel};

impl SlidesModel {
    fn move_selection(&mut self, direction: i32) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.status = "Select at least one slide first".to_string();
            return;
        }
        if self.order.is_empty() || !self.sidebar_present {
            self.status = "No slides loaded".to_string();
            return;
        }
        let before = self.order.clone();
        let mut moving = Vec::new();
        for (node_id, _) in &entries {
            if before.contains(node_id) && !moving.contains(node_id) {
                moving.push(*node_id);
            }
        }
        if moving.is_empty() {
            self.status = "No slides loaded".to_string();
            return;
        }
        let after = Self::reordered(&before, &moving, direction);
        if Self::same_order(&before, &after) {
            self.status = "Nothing changed".to_string();
            return;
        }
        if !self.restore_order(&after) {
            self.status = "Could not change the slide order".to_string();
            return;
        }
        self.render_rows();
        let keys: Vec<String> = entries.iter().map(|(_, key)| key.clone()).collect();
        self.reselect_keys(&keys);
        self.push_undo(HistoryAction {
            label: "move slides".to_string(),
            undo_order: before,
            redo_order: after.clone(),
            selection_keys: keys,
            reselect_on_redo: true,
        });
        self.status = format!(
            "Moved to positions {}",
            Self::moved_positions(&after, &moving)
        );
    }

    fn request_delete(&mut self) {
        if self.selected_entries().is_empty() {
            self.status = "Select at least one slide first".to_string();
            return;
        }
        self.pending_delete = true;
    }

    pub fn cancel_delete(&mut self) {
        self.pending_delete = false;
    }

    pub fn confirm_delete(&mut self) {
        if !self.pending_delete {
            return;
        }
        self.pending_delete = false;
        let entries = self.selected_entries();
        if entries.is_empty() {
            return;
        }
        let before = self.order.clone();
        let removed_ids: Vec<usize> = entries.iter().map(|(node_id, _)| *node_id).collect();
        let after: Vec<usize> = before
            .iter()
            .copied()
            .filter(|id| !removed_ids.contains(id))
            .collect();
        let keys: Vec<String> = entries.iter().map(|(_, key)| key.clone()).collect();
        self.order = after.clone();
        self.push_undo(HistoryAction {
            label: "delete slides".to_string(),
            undo_order: before,
            redo_order: after,
            selection_keys: keys,
            reselect_on_redo: false,
        });
        self.status = "Slides removed locally".to_string();
        self.render_rows();
        self.update_undo_ui();
    }

    pub fn run_action(&mut self, key: &str) {
        match key {
            "slides-outline-bulk-move-up" => self.move_selection(-1),
            "slides-outline-bulk-move-down" => self.move_selection(1),
            "slides-outline-bulk-delete" => self.request_delete(),
            _ => {}
        }
    }

    pub fn undo(&mut self) {
        let action = match self.undo_stack.last() {
            Some(action) => action.clone(),
            None => {
                self.status = "Nothing to undo".to_string();
                return;
            }
        };
        if !self.restore_order(&action.undo_order) {
            self.status = "Undo failed".to_string();
            self.update_undo_ui();
            return;
        }
        self.undo_stack.pop();
        self.render_rows();
        self.reselect_keys(&action.selection_keys);
        self.redo_stack.push(action.clone());
        self.status = format!("Undone: {}", action.label);
        self.update_undo_ui();
    }

    pub fn redo(&mut self) {
        let action = match self.redo_stack.last() {
            Some(action) => action.clone(),
            None => {
                self.status = "Nothing to redo".to_string();
                return;
            }
        };
        if !self.restore_order(&action.redo_order) {
            self.status = "Redo failed".to_string();
            self.update_undo_ui();
            return;
        }
        self.redo_stack.pop();
        self.render_rows();
        if action.reselect_on_redo {
            self.reselect_keys(&action.selection_keys);
        }
        self.undo_stack.push(action.clone());
        self.status = format!("Redone: {}", action.label);
        self.update_undo_ui();
    }
}
