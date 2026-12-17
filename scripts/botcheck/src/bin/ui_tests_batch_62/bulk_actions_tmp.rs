impl BulkWorld {
    fn selected_entries(&self) -> Vec<Entry> {
        let checked = self
            .rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| row.key.clone())
            .collect::<BTreeSet<_>>();
        if checked.is_empty() {
            return Vec::new();
        }
        self.entries()
            .into_iter()
            .filter(|entry| checked.contains(&entry.key))
            .collect()
    }

    fn reselect_keys(&mut self, keys: &[String]) {
        let wanted = keys.iter().cloned().collect::<BTreeSet<_>>();
        for row in &mut self.rows {
            if wanted.contains(&row.key) {
                row.checked = true;
            }
        }
    }

    fn selected_labels(&self, entries: &[Entry]) -> Vec<String> {
        entries.iter().map(|entry| self.label_for(entry)).collect()
    }

    pub fn press(&mut self, key: &str) {
        match key {
            "slides-outline-bulk-move-up" => self.move_selection(-1),
            "slides-outline-bulk-move-down" => self.move_selection(1),
            "slides-outline-bulk-delete" => self.confirm_delete(),
            "slides-outline-bulk-hide" => self.confirm_hide(),
            _ => {}
        }
    }

    fn confirm_action(&mut self, kind: &str) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-none",
                "Select at least one slide first",
                &[],
            );
            return;
        }
        let detail = self.selected_labels(&entries);
        self.confirm_detail = Some(detail);
        if !self.confirm_auto_apply {
            return;
        }
        let keys = entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect::<Vec<_>>();
        match kind {
            "delete" => self.apply_delete(&entries, &keys),
            "hide" => self.apply_hide(&entries),
            _ => {}
        }
    }

    fn confirm_delete(&mut self) {
        self.confirm_action("delete");
    }

    fn confirm_hide(&mut self) {
        self.confirm_action("hide");
    }

    fn apply_delete(&mut self, entries: &[Entry], keys: &[String]) {
        let before = self.rail_order.clone();
        for entry in entries {
            if let Some(thumb) = self.thumbs.get_mut(entry.thumb_idx) {
                thumb.attached = false;
            }
            self.rail_order.retain(|idx| *idx != entry.thumb_idx);
        }
        self.undo_stack.push(UndoAction::Restore {
            order: before,
            selected_keys: keys.to_vec(),
        });
        self.status = self.provider.translate(
            "slides-outline-bulk-deleted",
            "Slides removed locally",
            &[],
        );
        self.render_rows();
    }

    fn apply_hide(&mut self, entries: &[Entry]) {
        let before = self.rail_order.clone();
        let keys = entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect::<Vec<_>>();
        self.undo_stack.push(UndoAction::Restore {
            order: before,
            selected_keys: keys,
        });
        self.status = self.provider.translate(
            "slides-outline-bulk-hidden",
            "Slides hidden locally",
            &[],
        );
    }

    fn reordered(nodes: &[usize], moving: &[usize], direction: i64) -> Vec<usize> {
        let mut next = nodes.to_vec();
        if direction > 0 {
            if next.len() >= 2 {
                for index in (0..next.len() - 1).rev() {
                    if moving.contains(&next[index]) && !moving.contains(&next[index + 1]) {
                        next.swap(index, index + 1);
                    }
                }
            }
        } else {
            for index in 1..next.len() {
                if moving.contains(&next[index]) && !moving.contains(&next[index - 1]) {
                    next.swap(index - 1, index);
                }
            }
        }
        next
    }

    fn move_selection(&mut self, direction: i64) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-none",
                "Select at least one slide first",
                &[],
            );
            return;
        }
        let nodes = self.rail_order.clone();
        if nodes.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-empty",
                "No slides loaded",
                &[],
            );
            return;
        }
        let mut moving = Vec::new();
        for entry in &entries {
            if nodes.contains(&entry.thumb_idx) && !moving.contains(&entry.thumb_idx) {
                moving.push(entry.thumb_idx);
            }
        }
        if moving.is_empty() {
            self.status = self.provider.translate(
                "slides-outline-bulk-empty",
                "No slides loaded",
                &[],
            );
            return;
        }
        let before = nodes.clone();
        let after = Self::reordered(&nodes, &moving, direction);
        if before == after {
            self.status = self.provider.translate(
                "slides-outline-fr-no-changes",
                "Nothing changed",
                &[],
            );
            return;
        }
        self.rail_order = after.clone();
        let keys = entries
            .iter()
            .map(|entry| entry.key.clone())
            .collect::<Vec<_>>();
        self.render_rows();
        self.reselect_keys(&keys);
        self.undo_stack.push(UndoAction::Move {
            before,
            selected_keys: keys,
        });
        let positions = after
            .iter()
            .enumerate()
            .filter(|(_, node)| moving.contains(node))
            .map(|(index, _)| (index + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        self.status = self.provider.translate(
            "slides-outline-bulk-moved-positions",
            "Moved to positions {positions}",
            &[("positions", positions.as_str())],
        );
    }

    pub fn undo(&mut self) {
        let Some(action) = self.undo_stack.pop() else {
            return;
        };
        match action {
            UndoAction::Move {
                before,
                selected_keys,
            } => {
                self.rail_order = before;
                self.render_rows();
                self.reselect_keys(&selected_keys);
            }
            UndoAction::Restore {
                order,
                selected_keys,
            } => {
                self.rail_order = order;
                for (index, thumb) in self.thumbs.iter_mut().enumerate() {
                    thumb.attached = self.rail_order.contains(&index);
                }
                self.render_rows();
                self.reselect_keys(&selected_keys);
            }
        }
    }

    pub fn set_provider(&mut self, provider: Provider) {
        self.provider = provider;
    }

    pub fn emit_locale_changed(&mut self) {
        let keys = self.checked_keys();
        self.render_rows();
        self.reselect_keys(&keys);
    }

    pub fn a11y_open(&mut self) {
        let missing = self
            .rail_order
            .iter()
            .filter(|index| match self.thumbs.get(**index) {
                Some(thumb) => thumb.image,
                None => false,
            })
            .count();
        let count = missing.to_string();
        let summary = self.provider.translate(
            "slides-outline-a11y-summary",
            "{n} item(s) need a text alternative",
            &[("n", count.as_str())],
        );
        let review = self.provider.translate(
            "slides-outline-a11y-status",
            "{n} item(s) need review",
            &[("n", count.as_str())],
        );
        self.a11y_summary = Some(summary);
        self.status = review;
    }
}
