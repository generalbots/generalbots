use super::placement::placement_assign;
use super::{BoardAction, BoardChild, Card, Group, GroupRow, RowButton, SelectOption};
use std::collections::BTreeMap;

impl super::Env {
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    pub fn card_for(&self, key: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.key == key)
    }

    pub fn coords(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for card in &self.cards {
            out.insert(card.key.clone(), format!("{},{}", card.left, card.top));
        }
        out
    }

    pub fn render(&mut self) {
        let all = self.notes_list();
        let state = self.read_groups_state();
        let items = self.filter_notes_with(&state, &all);
        self.notes_count = if items.len() != all.len() {
            format!("{} of {} notes", items.len(), all.len())
        } else if all.len() == 1 {
            "1 note".to_string()
        } else {
            format!("{} notes", all.len())
        };
        self.board_children.clear();
        self.cards.clear();
        if all.is_empty() {
            self.editor_refresh();
            return;
        }
        if items.is_empty() {
            self.board_children.push(BoardChild {
                text: "No notes in this group".to_string(),
                action: BoardAction::None,
            });
            self.board_children.push(BoardChild {
                text: "Show all notes".to_string(),
                action: BoardAction::ShowAllNotes,
            });
            self.editor_refresh();
            return;
        }
        let positions = if self.list_view {
            BTreeMap::new()
        } else {
            placement_assign(&all)
        };
        for note in &items {
            let key = Self::key_of(note);
            let (left, top) = match positions.get(&key) {
                Some((x, y)) => (format!("{x}px"), format!("{y}px")),
                None => (String::new(), String::new()),
            };
            let current = self.group_of_with(&state, &key);
            let mut options = vec![SelectOption {
                value: String::new(),
                label: "Ungrouped".to_string(),
                selected: current.is_none(),
            }];
            for group in &state.groups {
                let selected = match &current {
                    Some(value) => value == &group.id,
                    None => false,
                };
                options.push(SelectOption {
                    value: group.id.clone(),
                    label: group.name.clone(),
                    selected,
                });
            }
            let select_value = match options.iter().find(|option| option.selected) {
                Some(option) => option.value.clone(),
                None => String::new(),
            };
            let mut attrs = BTreeMap::new();
            attrs.insert("data-key".to_string(), key.clone());
            self.cards.push(Card {
                key,
                left,
                top,
                attrs,
                options,
                select_value,
            });
        }
        self.editor_refresh();
    }

    pub fn select_card_group(&mut self, note_key: &str, value: &str) -> bool {
        // Group membership is independent of the current filter: the shipped
        // store moves a note by key even when its card is hidden by the
        // selected group, then re-renders the visible cards.
        let group = if value.is_empty() { None } else { Some(value) };
        self.group_move(note_key, group)
    }

    pub fn click_board_child(&mut self, text: &str) -> bool {
        let action = match self.board_children.iter().find(|child| child.text == text) {
            Some(child) => child.action,
            None => return false,
        };
        if action == BoardAction::ShowAllNotes {
            self.group_set_selected("all");
            return true;
        }
        false
    }

    pub fn reset_form(&mut self) {
        self.editing_id.clear();
        self.group_name_value.clear();
        self.group_create_text = "Create group".to_string();
        self.cancel_hidden = true;
    }

    pub fn begin_rename(&mut self, group: &Group) {
        self.editing_id = group.id.clone();
        self.group_name_value = group.name.clone();
        self.group_create_text = "Save".to_string();
        self.cancel_hidden = false;
    }

    pub fn editor_dissolve(&mut self, group: &Group) {
        let question = format!(
            "Dissolve \"{}\"? Its notes return to Ungrouped.",
            group.name
        );
        self.confirmations.push(question);
        self.group_dissolve(&group.id);
        self.reset_form();
    }

    pub fn editor_submit(&mut self) {
        let name = self.group_name_value.clone();
        let done = if self.editing_id.is_empty() {
            self.group_create(&name).is_some()
        } else {
            let id = self.editing_id.clone();
            self.group_rename(&id, &name)
        };
        if done {
            self.reset_form();
        }
    }

    pub fn editor_toggle(&mut self) -> bool {
        if !self.panel_hidden {
            self.panel_hidden = true;
            return false;
        }
        self.panel_hidden = false;
        self.editor_refresh();
        true
    }

    pub fn editor_editing(&self) -> String {
        self.editing_id.clone()
    }

    pub fn set_group_name(&mut self, name: &str) {
        self.group_name_value = name.to_string();
    }

    pub fn editor_create_click(&mut self) {
        self.editor_submit();
    }

    pub fn setup_rename(&mut self, group_id: &str) {
        let state = self.read_groups_state();
        if let Some(group) = state.groups.iter().find(|group| group.id == group_id) {
            self.begin_rename(group);
        }
    }

    pub fn click_row_button(&mut self, group_id: &str, prefix: &str) -> bool {
        let has_button = self.rows.iter().any(|row| {
            row.group_id == group_id
                && row.buttons.iter().any(|button| button.aria_label.starts_with(prefix))
        });
        if !has_button {
            return false;
        }
        let state = self.read_groups_state();
        let group = match state.groups.iter().find(|group| group.id == group_id) {
            Some(value) => value.clone(),
            None => return false,
        };
        if prefix == "Rename" {
            self.begin_rename(&group);
            return true;
        }
        if prefix == "Dissolve" {
            self.editor_dissolve(&group);
            return true;
        }
        false
    }

    pub fn editor_refresh(&mut self) {
        let state = self.read_groups_state();
        let totals = self.groups_count(&self.notes_list());
        let mut rows = Vec::new();
        for group in &state.groups {
            let count = match totals.groups.get(&group.id) {
                Some(value) => *value,
                None => 0,
            };
            let count_text = if count == 1 {
                "1 note".to_string()
            } else {
                format!("{count} notes")
            };
            rows.push(GroupRow {
                group_id: group.id.clone(),
                name: group.name.clone(),
                count_text,
                buttons: vec![
                    RowButton {
                        label: "Rename".to_string(),
                        aria_label: format!("Rename {}", group.name),
                    },
                    RowButton {
                        label: "Dissolve".to_string(),
                        aria_label: format!("Dissolve {}", group.name),
                    },
                ],
            });
        }
        self.rows = rows;
        self.switch_value = state.selected.clone();
        if !self.editing_id.is_empty()
            && !state.groups.iter().any(|group| group.id == self.editing_id)
        {
            self.reset_form();
        }
    }
}
