use super::*;

impl FindModel {
    pub fn open_find(&mut self, find: &str, replace: &str, cases: bool, whole: bool) {
        if !self.state_deck.is_empty() && self.state_deck != self.deck_id {
            self.state_matches.clear();
            self.state_deck = self.deck_id.clone();
        }
        self.find = find.to_string();
        self.replace = replace.to_string();
        self.cases = cases;
        self.whole = whole;
        self.find_impl(false);
    }

    pub fn click_find(&mut self) {
        self.find_impl(false);
    }

    pub fn set_find_without_dispatch(&mut self, value: &str) {
        self.find = value.to_string();
    }

    fn invalidate_preview(&mut self) {
        self.state_matches.clear();
        self.status = if !self.find.is_empty() {
            count_msg(0)
        } else {
            "Type text to find".to_string()
        };
    }

    pub fn change_query(&mut self, value: &str) {
        self.find = value.to_string();
        self.invalidate_preview();
    }

    pub fn set_replace(&mut self, value: &str) {
        self.replace = value.to_string();
    }

    pub fn change_case(&mut self, checked: bool) {
        self.cases = checked;
        self.invalidate_preview();
    }

    pub fn matches_len(&self) -> usize {
        self.state_matches.len()
    }

    pub fn match_at(&self, index: usize) -> Match {
        self.state_matches[index].clone()
    }

    fn push_undo(&mut self, action: HistoryAction) {
        self.undo_stack.push(action);
        self.redo_stack.clear();
    }

    pub fn replace_match(&mut self, preview: &Match) {
        if self.stale_deck() {
            return;
        }
        let inputs = self.read_inputs();
        self.find = inputs.find.clone();
        self.replace = inputs.replace.clone();
        self.cases = inputs.cases;
        self.whole = inputs.whole;
        let current = self.collect(&inputs);
        self.state_matches = current.clone();
        let target = current
            .iter()
            .find(|candidate| same_target(preview, candidate))
            .cloned();
        let Some(target) = target else {
            self.status = if self.state_matches.is_empty() {
                "No matches to replace".to_string()
            } else {
                count_msg(self.state_matches.len())
            };
            return;
        };
        let before = target.ref_.text.clone();
        let after = apply_preview(&before, &[(target.start, target.end)], &inputs.replace);
        self.write_ref(&target.ref_, &before, &after);
        self.push_undo(HistoryAction {
            label: "replace one match".to_string(),
            changes: vec![Change { ref_: target.ref_.clone(), before, after }],
        });
        self.find_impl(true);
        self.status = "Replaced one match".to_string();
    }

    pub fn replace_one(&mut self, index: usize) {
        let preview = self.state_matches[index].clone();
        self.replace_match(&preview);
    }

    pub fn replace_all(&mut self) {
        if self.stale_deck() {
            return;
        }
        let inputs = self.read_inputs();
        self.find = inputs.find.clone();
        self.replace = inputs.replace.clone();
        self.cases = inputs.cases;
        self.whole = inputs.whole;
        let current = self.collect(&inputs);
        self.state_matches = current.clone();
        if self.find.is_empty() {
            self.status = "Type text to find".to_string();
            return;
        }
        if current.is_empty() {
            self.status = "No matches to replace".to_string();
            return;
        }
        let mut groups: Vec<(String, RefTarget, Vec<(usize, usize)>)> = Vec::new();
        for hit in &current {
            let key = key_for(&hit.ref_);
            if let Some(group) = groups.iter_mut().find(|group| group.0 == key) {
                group.2.push((hit.start, hit.end));
            } else {
                groups.push((key, hit.ref_.clone(), vec![(hit.start, hit.end)]));
            }
        }
        let mut changes = Vec::new();
        let mut replaced = 0usize;
        for (_, ref_, spans) in groups {
            let before = ref_.text.clone();
            let after = apply_preview(&before, &spans, &inputs.replace);
            let changed = spans
                .iter()
                .filter(|(start, end)| {
                    let slice: String = before
                        .chars()
                        .skip(*start)
                        .take(*end - *start)
                        .collect();
                    slice != inputs.replace
                })
                .count();
            if changed > 0 && after != before {
                changes.push(Change {
                    ref_: ref_.clone(),
                    before: before.clone(),
                    after: after.clone(),
                });
                replaced += changed;
                self.write_ref(&ref_, &before, &after);
            }
        }
        if changes.is_empty() {
            self.status = "Nothing changed".to_string();
            return;
        }
        self.push_undo(HistoryAction {
            label: "replace all matches".to_string(),
            changes,
        });
        self.find_impl(true);
        self.status = format!("Replaced {replaced} item(s) — undo in one step");
    }

    pub fn undo(&mut self) {
        let Some(action) = self.undo_stack.last().cloned() else {
            self.status = "Nothing to undo".to_string();
            return;
        };
        for change in &action.changes {
            self.write_ref(&change.ref_, &change.after, &change.before);
        }
        self.undo_stack.pop();
        self.redo_stack.push(action.clone());
        self.status = format!("Undone: {}", action.label);
    }

    pub fn redo(&mut self) {
        let Some(action) = self.redo_stack.last().cloned() else {
            self.status = "Nothing to redo".to_string();
            return;
        };
        for change in &action.changes {
            self.write_ref(&change.ref_, &change.before, &change.after);
        }
        self.redo_stack.pop();
        self.undo_stack.push(action.clone());
        self.status = format!("Redone: {}", action.label);
    }

    pub fn status(&self) -> &str {
        &self.status
    }
}
