use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: Option<String>,
    pub text: String,
    pub color: String,
    pub ts: u64,
    pub x: i32,
    pub y: i32,
    pub role: String,
    pub mine: bool,
}

impl Note {
    pub fn key(&self) -> String {
        match &self.id {
            Some(value) if !value.is_empty() => value.clone(),
            _ => self.ts.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub key: String,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub key: String,
    pub text: String,
    pub left: Option<i32>,
    pub top: Option<i32>,
    pub z: i32,
    pub match_mark: bool,
    pub current_mark: bool,
    pub selection_start: usize,
    pub selection_end: usize,
    pub read_only: bool,
    pub focused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    Body,
    FindButton,
    Input,
    Editor(String),
}

pub struct NotesEnv {
    pub notes: Vec<Note>,
    pub cards: Vec<Card>,
    pub server_mode: bool,
    pub find_open: bool,
    pub query: String,
    pub matches: Vec<Match>,
    pub at: i32,
    pub revealed: bool,
    pub source: Focus,
    pub panel_hidden: bool,
    pub expanded: bool,
    pub input_value: String,
    pub count_text: String,
    pub results_inner: String,
    pub result_rows: Vec<(usize, bool)>,
    pub status_text: String,
    pub focus: Focus,
    pub board_scroll_top: i32,
    pub board_scroll_left: i32,
    pub list_mode: bool,
    pub hidden_board: bool,
    pub board_min_height: String,
    pub board_inner: String,
    pub undo_size: usize,
    pub chat_calls: usize,
    pub fetch_calls: Vec<(String, String)>,
    pub command_registered: bool,
    pub command_label: String,
    pub command_fallback: String,
    pub command_shortcut: String,
    pub button_decorated: bool,
    pub prevent_default: bool,
    pub selected_update_count: usize,
    pub source_writes: usize,
}

pub const CAFE: &str = "Plan the offsite agenda and remember the café at the corner. Café closes at six.";
pub const MENU: &str = "CAFÉ menu draft for the week";
pub const LONG_KEY: &str = "1700000000011";

pub fn seed_notes() -> Vec<Note> {
    let mut notes = Vec::new();
    for index in 0..30i32 {
        notes.push(Note {
            id: None,
            text: format!("Note number {index}"),
            color: "#fef3c7".to_string(),
            ts: 1700000000000 + index as u64,
            x: 16 + (index % 4) * 240,
            y: 16 + (index / 4) * 160,
            role: String::new(),
            mine: false,
        });
    }
    notes[3].text = "Budget supplies for the quarter".to_string();
    notes[7].text = "Budget supplies for the week".to_string();
    notes[11].text = CAFE.to_string();
    notes[12].text = MENU.to_string();
    notes
}

fn fold_chars(source: &str) -> (Vec<char>, Vec<usize>) {
    let mut folded = Vec::new();
    let mut map = Vec::new();
    for (index, ch) in source.chars().enumerate() {
        let base = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => "a".to_string(),
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => "e".to_string(),
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => "i".to_string(),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => "o".to_string(),
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => "u".to_string(),
            'ç' | 'Ç' => "c".to_string(),
            other => other.to_lowercase().collect::<String>(),
        };
        for part in base.chars() {
            folded.push(part);
            map.push(index);
        }
    }
    (folded, map)
}

pub fn fold_string(value: &str) -> String {
    fold_chars(value).0.into_iter().collect()
}

pub fn char_index_of(text: &str, needle: &str) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    let target: Vec<char> = needle.chars().collect();
    if target.is_empty() || target.len() > chars.len() {
        return None;
    }
    for start in 0..=chars.len() - target.len() {
        if chars[start..start + target.len()] == target[..] {
            return Some(start);
        }
    }
    None
}

impl NotesEnv {
    pub fn load() -> Self {
        let mut env = Self {
            notes: seed_notes(),
            cards: Vec::new(),
            server_mode: false,
            find_open: false,
            query: String::new(),
            matches: Vec::new(),
            at: -1,
            revealed: false,
            source: Focus::FindButton,
            panel_hidden: true,
            expanded: false,
            input_value: String::new(),
            count_text: String::new(),
            results_inner: String::new(),
            result_rows: Vec::new(),
            status_text: String::new(),
            focus: Focus::Body,
            board_scroll_top: 0,
            board_scroll_left: 0,
            list_mode: false,
            hidden_board: false,
            board_min_height: String::new(),
            board_inner: String::new(),
            undo_size: 0,
            chat_calls: 0,
            fetch_calls: Vec::new(),
            command_registered: true,
            command_label: "notes-find".to_string(),
            command_fallback: "Find notes".to_string(),
            command_shortcut: "Control+F".to_string(),
            button_decorated: true,
            prevent_default: false,
            selected_update_count: 0,
            source_writes: 0,
        };
        env.render();
        env
    }

    pub fn key_for_ts(ts: u64) -> String {
        ts.to_string()
    }

    pub fn render(&mut self) {
        let all_len = self.notes.len() as i32;
        let mut bottom = 0i32;
        let mut cards = Vec::new();
        for (index, note) in self.notes.iter().enumerate() {
            let key = note.key();
            let z = 10 + (all_len - index as i32);
            let (left, top) = if self.list_mode {
                (None, None)
            } else {
                bottom = bottom.max(note.y + 140);
                (Some(note.x), Some(note.y))
            };
            let editable = !self.server_mode
                || matches!(note.role.as_str(), "owner" | "editor")
                || note.mine;
            cards.push(Card {
                key,
                text: note.text.clone(),
                left,
                top,
                z,
                match_mark: false,
                current_mark: false,
                selection_start: 0,
                selection_end: 0,
                read_only: !editable,
                focused: false,
            });
        }
        self.cards = cards;
        if self.list_mode {
            self.board_min_height = String::new();
            self.board_inner = "<div class=\"note-card\"></div>".to_string();
        } else {
            self.board_min_height = format!("{}px", (bottom + 16).max(600));
            self.board_inner =
                "<div class=\"note-card\" style=\"position:absolute\"></div>".to_string();
        }
        if self.find_open {
            self.mark_all();
        }
    }

    fn matches_for(&self, query: &str) -> Vec<Match> {
        let (needle, _) = fold_chars(query);
        if needle.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for note in &self.notes {
            let text = note.text.clone();
            let (hay, map) = fold_chars(&text);
            let mut from = 0;
            while from + needle.len() <= hay.len() {
                let mut found = None;
                for start in from..=hay.len().saturating_sub(needle.len()) {
                    if hay[start..start + needle.len()] == needle[..] {
                        found = Some(start);
                        break;
                    }
                }
                let at = match found {
                    Some(value) => value,
                    None => break,
                };
                let start = map[at];
                let end = map[at + needle.len() - 1] + 1;
                out.push(Match {
                    key: note.key(),
                    start,
                    end,
                    text: text.clone(),
                });
                from = at + needle.len();
            }
        }
        out
    }

    fn hidden(&self) -> bool {
        self.hidden_board
    }

    pub fn mark_all(&mut self) -> usize {
        let keys: Vec<String> = self.matches.iter().map(|item| item.key.clone()).collect();
        let current = if self.at >= 0 {
            self.matches
                .get(self.at as usize)
                .map(|item| item.key.clone())
        } else {
            None
        };
        let off = self.hidden();
        let mut marked = 0;
        for card in &mut self.cards {
            let is_match = !off && keys.iter().any(|key| key == &card.key);
            let is_current =
                !off && current.as_ref().map_or(false, |key| key == &card.key);
            card.match_mark = is_match;
            card.current_mark = is_current;
            if is_match {
                marked += 1;
            }
        }
        marked
    }

    fn render_results(&mut self) -> usize {
        if self.hidden() || self.query.is_empty() || self.matches.is_empty() {
            self.results_inner.clear();
            self.result_rows.clear();
            return 0;
        }
        let rows: Vec<Match> = self.matches.iter().take(20).cloned().collect();
        let mut html = String::new();
        let mut result_rows = Vec::new();
        for (index, item) in rows.iter().enumerate() {
            let piece = excerpt(item);
            let is_current = index as i32 == self.at;
            html.push_str(&format!(
                "<button type=\"button\" class=\"notes-find-result{}{}\" role=\"option\" aria-selected=\"{}\" data-find-at=\"{index}\"><span class=\"notes-find-excerpt\">{}<mark>{}</mark>{}</span></button>",
                if is_current { " is-current" } else { "" },
                "",
                if is_current { "true" } else { "false" },
                escape_html(&piece.0),
                escape_html(&piece.1),
                escape_html(&piece.2),
            ));
            result_rows.push((index, is_current));
        }
        self.results_inner = html;
        self.result_rows = result_rows;
        rows.len()
    }

    fn update_count(&mut self) {
        if self.hidden() {
            self.count_text = "Show the board to see search results.".to_string();
        } else if self.query.is_empty() {
            self.count_text.clear();
        } else if self.matches.is_empty() {
            self.count_text = "No notes match.".to_string();
        } else {
            self.count_text = format!("Match {} of {}", self.at + 1, self.matches.len());
        }
    }

    fn reveal(&mut self, item: Match) -> bool {
        if self.hidden() {
            return false;
        }
        let card = match self.cards.iter_mut().find(|card| card.key == item.key) {
            Some(value) => value,
            None => return false,
        };
        if let Some(top) = card.top {
            self.board_scroll_top = (top - 16).max(0);
        }
        if let Some(left) = card.left {
            self.board_scroll_left = (left - 16).max(0);
        }
        card.selection_start = item.start;
        card.selection_end = item.end;
        card.focused = true;
        let key = card.key.clone();
        self.focus = Focus::Editor(key);
        true
    }

    pub fn jump(&mut self, index: i32) -> bool {
        if self.matches.is_empty() {
            self.at = -1;
            self.mark_all();
            self.render_results();
            self.update_count();
            return false;
        }
        let total = self.matches.len() as i32;
        self.at = ((index % total) + total) % total;
        self.mark_all();
        self.render_results();
        self.update_count();
        if self.hidden() {
            return false;
        }
        let item = self.matches[self.at as usize].clone();
        self.revealed = self.reveal(item);
        self.revealed
    }

    pub fn next(&mut self) -> bool {
        if !self.revealed {
            return self.jump(if self.at < 0 { 0 } else { self.at });
        }
        self.jump(self.at + 1)
    }

    pub fn prev(&mut self) -> bool {
        if !self.revealed {
            return self.jump(if self.at < 0 { 0 } else { self.at });
        }
        self.jump(self.at - 1)
    }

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

fn excerpt(item: &Match) -> (String, String, String) {
    let chars: Vec<char> = item.text.chars().collect();
    let start = item.start.min(chars.len());
    let end = item.end.min(chars.len());
    let lead_start = start.saturating_sub(32);
    let mut lead: String = chars[lead_start..start].iter().collect();
    if start > 32 {
        lead = format!("…{lead}");
    }
    let hit: String = chars[start..end].iter().collect();
    let tail_end = (end + 32).min(chars.len());
    let mut tail: String = chars[end..tail_end].iter().collect();
    if chars.len() > end + 32 {
        tail.push('…');
    }
    (lead, hit, tail)
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn char_selection_for(text: &str, needle: &str) -> (usize, usize) {
    let start = char_index_of(text, needle).unwrap_or(0);
    (start, start + needle.chars().count())
}
