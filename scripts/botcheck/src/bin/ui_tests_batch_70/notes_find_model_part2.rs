use super::*;

impl NotesEnv {
    pub fn search(&mut self, value: &str) -> usize {
        self.query = value.to_string();
        self.matches = self.matches_for(value);
        self.at = if self.matches.is_empty() { -1 } else { 0 };
        self.revealed = false;
        self.mark_all();
        self.render_results();
        self.update_count();
        self.selected_update_count += 1;
        self.matches.len()
    }

    pub fn clear_find(&mut self) {
        self.query.clear();
        self.matches.clear();
        self.at = -1;
        self.revealed = false;
        self.input_value.clear();
        self.results_inner.clear();
        self.result_rows.clear();
        self.count_text.clear();
        self.mark_all();
    }

    fn open(&mut self) {
        if !self.find_open {
            self.source = self.focus.clone();
        }
        self.find_open = true;
        self.panel_hidden = false;
        self.expanded = true;
        self.input_value = self.query.clone();
        self.focus = Focus::Input;
        self.update_count();
        self.render_results();
    }

    fn close(&mut self) -> bool {
        let was = self.find_open;
        self.find_open = false;
        self.panel_hidden = true;
        self.expanded = false;
        self.clear_find();
        if !was {
            return false;
        }
        let target = self.source.clone();
        self.source = Focus::FindButton;
        if target != Focus::Body {
            self.focus = target;
        }
        true
    }

    pub fn open_find(&mut self) {
        self.focus = Focus::FindButton;
        self.click_find_button();
    }

    pub fn click_find_button(&mut self) {
        if self.find_open {
            self.close();
        } else {
            self.open();
        }
    }

    pub fn search_input(&mut self, query: &str) {
        self.input_value = query.to_string();
        self.search(query);
    }

    pub fn press(&mut self, key: &str, shift: bool) {
        if key == "Escape" {
            self.prevent_default = true;
            self.close();
            return;
        }
        if key != "Enter" {
            return;
        }
        self.prevent_default = true;
        if shift {
            self.prev();
        } else {
            self.next();
        }
    }

    pub fn escape(&mut self) {
        if !self.find_open {
            return;
        }
        self.prevent_default = true;
        self.close();
    }

    pub fn ctrl_f(&mut self) {
        self.prevent_default = true;
        self.open();
    }

    pub fn set_list(&mut self, on: bool) {
        self.list_mode = on;
        self.render();
    }

    pub fn set_hidden(&mut self, on: bool) {
        self.hidden_board = on;
    }

    pub fn click_row(&mut self, index: usize) {
        self.jump(index as i32);
    }

    pub fn card_for(&self, key: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.key == key)
    }

    pub fn move_note(&mut self, key: &str, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 {
            return false;
        }
        let mut found = false;
        for note in &mut self.notes {
            if note.key() == key {
                note.x = x;
                note.y = y;
                found = true;
                break;
            }
        }
        if found {
            self.render();
        }
        found
    }

    pub fn sync_server(&mut self, incoming: Vec<Note>) {
        self.fetch_calls
            .push(("/api/notes".to_string(), "GET".to_string()));
        self.notes = incoming;
        self.server_mode = true;
        self.render();
    }

    pub fn notes_rows_json(&self) -> Value {
        Value::Array(
            self.notes
                .iter()
                .map(|note| {
                    json!({
                        "id": note.id,
                        "text": note.text,
                        "color": note.color,
                        "ts": note.ts,
                        "x": note.x,
                        "y": note.y,
                        "role": note.role,
                        "mine": note.mine
                    })
                })
                .collect(),
        )
    }

}
