use super::*;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

impl RemindersEnv {
    pub(super) fn prune(&mut self) -> bool {
        let mut map = self.read_map();
        if self.notes.is_empty() {
            return true;
        }
        let mut known = BTreeSet::new();
        for note in &self.notes {
            known.insert(Self::key_of(note));
        }
        let mut changed = false;
        let keys = map.keys().cloned().collect::<Vec<_>>();
        for key in keys {
            if !known.contains(&key) {
                map.remove(&key);
                changed = true;
            }
        }
        if changed {
            self.write_map(&map)
        } else {
            true
        }
    }

    pub(super) fn preview(text: &str) -> String {
        let mut out = String::new();
        let mut previous_space = false;
        for character in text.chars() {
            if character.is_whitespace() {
                if !previous_space && !out.is_empty() {
                    out.push(' ');
                }
                previous_space = true;
            } else {
                out.push(character);
                previous_space = false;
            }
        }
        let trimmed = out.trim().to_string();
        if trimmed.is_empty() {
            return "Untitled note".to_string();
        }
        if trimmed.chars().count() <= 30 {
            return trimmed;
        }
        let cut = trimmed.chars().take(30).collect::<String>();
        format!("{}…", cut.trim())
    }

    pub(super) fn mark_cards(&mut self, items: &[Overdue]) {
        let mut due = BTreeSet::new();
        for item in items {
            due.insert(item.key.clone());
        }
        for card in &mut self.cards {
            if due.contains(&card.key) {
                card.attrs
                    .insert("data-remind-due".to_string(), "1".to_string());
            } else {
                card.attrs.remove("data-remind-due");
            }
        }
    }

    pub fn reminder_refresh_banner(&mut self, now: Option<i64>) -> Vec<Overdue> {
        let at = match now {
            Some(value) => value,
            None => NOW,
        };
        let items = self.reminder_overdue(at);
        self.mark_cards(&items);
        if items.len() != self.last_banner_count {
            self.last_banner_count = items.len();
            if !items.is_empty() {
                self.announce("Reminders to recover");
            }
        }
        if items.is_empty() {
            self.banner_hidden = true;
            self.banner_title.clear();
            self.banner_rows.clear();
            return items;
        }
        self.banner_hidden = false;
        self.banner_title = "Reminders to recover".to_string();
        self.banner_rows.clear();
        for item in &items {
            let title = Self::preview(&item.note_text);
            let time = format_time(item.entry.due_at_ms);
            self.banner_rows.push(BannerRow {
                key: item.key.clone(),
                text: format!("{title} was due {time}"),
                buttons: vec![
                    BannerButton {
                        label: "Recover".to_string(),
                        action: "recover".to_string(),
                    },
                    BannerButton {
                        label: "Snooze 10 minutes".to_string(),
                        action: "snooze".to_string(),
                    },
                    BannerButton {
                        label: "Clear reminder".to_string(),
                        action: "clear".to_string(),
                    },
                ],
            });
        }
        items
    }

    pub fn reminder_reconcile(&mut self, now: i64) -> Vec<Overdue> {
        self.prune();
        self.reminder_refresh_banner(Some(now))
    }

    pub(super) fn render_cards(&mut self) {
        self.cards.clear();
        for note in self.notes.clone() {
            let key = Self::key_of(&note);
            let mut attrs = BTreeMap::new();
            attrs.insert("data-key".to_string(), key.clone());
            let ts = match note.get("ts") {
                Some(value) => value.to_string(),
                None => String::new(),
            };
            attrs.insert("data-ts".to_string(), ts);
            let has_due = match self.reminder_entry(&key) {
                Some(entry) => entry.due_at_ms <= NOW,
                None => false,
            };
            if has_due {
                attrs.insert("data-remind-due".to_string(), "1".to_string());
            }
            self.cards.push(ReminderCard {
                key,
                attrs,
                editor_focused: false,
            });
        }
    }

    pub(super) fn redraw(&mut self) {
        self.render_cards();
        self.reminder_refresh_banner(None);
        if let Some(key) = self.pending_focus_key.take() {
            if let Some(card) = self.cards.iter_mut().find(|card| card.key == key) {
                card.editor_focused = true;
            }
        }
    }

    pub fn cards(&self) -> &[ReminderCard] {
        &self.cards
    }

    pub fn card_for(&self, key: &str) -> Option<&ReminderCard> {
        self.cards
            .iter()
            .find(|card| card.attrs.get("data-key").map(String::as_str) == Some(key))
    }

    pub fn click_banner_action(&mut self, row: usize, action: &str) -> bool {
        let key = match self.banner_rows.get(row) {
            Some(found) => found.key.clone(),
            None => return false,
        };
        match action {
            "recover" => self.reminder_recover(&key),
            "clear" => self.reminder_clear(&key),
            "snooze" => self.reminder_snooze(&key, Some(SNOOZE_MS), None),
            _ => false,
        }
    }

    pub fn snooze_ms(&self) -> i64 {
        SNOOZE_MS
    }

    pub fn editor_open(&mut self, card_key: &str) -> bool {
        if self.card_for(card_key).is_none() {
            return false;
        }
        let input_value = match self.reminder_entry(card_key) {
            Some(entry) => input_value(entry.due_at_ms),
            None => input_value(NOW + 60 * 60 * 1000),
        };
        self.editor_panel = Some(EditorPanel {
            card_key: card_key.to_string(),
            input_value,
            attached: true,
            parent_none: false,
        });
        self.panel_parent_none = false;
        true
    }

    pub fn editor_panel_attached(&self, card_key: &str) -> bool {
        match &self.editor_panel {
            Some(panel) => panel.attached && panel.card_key == card_key,
            None => false,
        }
    }

    pub fn editor_set_input(&mut self, value: &str) {
        if let Some(panel) = &mut self.editor_panel {
            panel.input_value = value.to_string();
        }
    }

    pub fn editor_save_click(&mut self) {
        let panel = match self.editor_panel.clone() {
            Some(value) => value,
            None => return,
        };
        let when = match parse_input_value(&panel.input_value) {
            Some(value) => value,
            None => {
                self.announce("Pick a valid date and time.");
                return;
            }
        };
        if !self.reminder_set(&panel.card_key, when) {
            return;
        }
        if let Some(open) = &mut self.editor_panel {
            open.attached = false;
            open.parent_none = true;
        }
        self.panel_parent_none = true;
    }

    pub fn panel_parent_none(&self) -> bool {
        self.panel_parent_none
    }
}
