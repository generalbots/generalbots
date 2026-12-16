use super::support::json_i64;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub const REMINDER_KEY: &str = "gb-sticky-notes-reminders";
pub const SNOOZE_MS: i64 = 10 * 60 * 1000;
pub const NOW: i64 = 1_700_000_000_000;
pub const DUE: i64 = NOW + 60 * 60 * 1000;
pub const BEFORE: i64 = DUE - 60 * 1000;
pub const AFTER: i64 = DUE + 10 * 60 * 1000;

pub struct ReminderStoreData {
    pub map: BTreeMap<String, String>,
    pub fail: bool,
}

pub type ReminderStorage = Rc<RefCell<ReminderStoreData>>;

pub fn new_store() -> ReminderStorage {
    Rc::new(RefCell::new(ReminderStoreData {
        map: BTreeMap::new(),
        fail: false,
    }))
}

pub fn reminder_store_keys(store: &ReminderStorage) -> Vec<String> {
    let raw = match store.borrow().map.get(REMINDER_KEY) {
        Some(text) => text.clone(),
        None => return Vec::new(),
    };
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Object(object)) => object.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

fn seed_notes() -> Vec<Value> {
    vec![
        json!({
            "id": "n1",
            "ts": 1700000001000i64,
            "text": "Call the shift lead",
            "color": "#fef3c7",
            "role": "owner",
            "mine": true
        }),
        json!({
            "id": "n2",
            "ts": 1700000002000i64,
            "text": "Call the shift lead",
            "color": "#bfdbfe",
            "role": "owner",
            "mine": true
        }),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReminderEntry {
    pub due_at_ms: i64,
    pub tz_offset_min: i32,
    pub tz_name: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct Overdue {
    pub key: String,
    pub note_text: String,
    pub entry: ReminderEntry,
}

#[derive(Clone, Debug)]
pub struct ReminderCard {
    pub key: String,
    pub attrs: BTreeMap<String, String>,
    pub editor_focused: bool,
}

#[derive(Clone, Debug)]
pub struct BannerButton {
    pub label: String,
    pub action: String,
}

#[derive(Clone, Debug)]
pub struct BannerRow {
    pub key: String,
    pub text: String,
    pub buttons: Vec<BannerButton>,
}

#[derive(Clone, Debug)]
struct EditorPanel {
    card_key: String,
    input_value: String,
    attached: bool,
    parent_none: bool,
}

pub struct RemindersEnv {
    pub storage: ReminderStorage,
    pub cards: Vec<ReminderCard>,
    pub banner_hidden: bool,
    pub banner_title: String,
    pub banner_rows: Vec<BannerRow>,
    pub status_text: String,
    pub status_hidden: bool,
    notes: Vec<Value>,
    last_banner_count: usize,
    pending_focus_key: Option<String>,
    editor_panel: Option<EditorPanel>,
    panel_parent_none: bool,
}

pub fn build_env(storage: ReminderStorage) -> RemindersEnv {
    let mut env = RemindersEnv {
        storage,
        cards: Vec::new(),
        banner_hidden: true,
        banner_title: String::new(),
        banner_rows: Vec::new(),
        status_text: String::new(),
        status_hidden: true,
        notes: Vec::new(),
        last_banner_count: 0,
        pending_focus_key: None,
        editor_panel: None,
        panel_parent_none: false,
    };
    env.reconcile(NOW);
    env
}

impl RemindersEnv {
    pub fn sync(&mut self) {
        self.notes = seed_notes();
        self.redraw();
    }

    pub fn storage_fail(&mut self, on: bool) {
        self.storage.borrow_mut().fail = on;
    }

    pub fn notes_list(&self) -> Vec<Value> {
        self.notes.clone()
    }

    fn note_text(note: &Value) -> String {
        match note.get("text").and_then(Value::as_str) {
            Some(text) => text.to_string(),
            None => String::new(),
        }
    }

    fn key_of(note: &Value) -> String {
        if let Some(id) = note.get("id").and_then(Value::as_str) {
            if !id.is_empty() {
                return id.to_string();
            }
        }
        match note.get("ts") {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(text)) => text.clone(),
            Some(value) => value.to_string(),
            None => String::new(),
        }
    }

    fn announce(&mut self, text: &str) {
        self.status_text = text.to_string();
        self.status_hidden = false;
    }

    fn read_map(&self) -> Map<String, Value> {
        let raw = match self.storage.borrow().map.get(REMINDER_KEY) {
            Some(text) => text.clone(),
            None => return Map::new(),
        };
        match serde_json::from_str::<Value>(&raw) {
            Ok(Value::Object(object)) => object,
            _ => Map::new(),
        }
    }

    fn write_map(&mut self, map: &Map<String, Value>) -> bool {
        let failing = self.storage.borrow().fail;
        if failing {
            self.announce("Could not save the reminder in this browser.");
            return false;
        }
        let text = match serde_json::to_string(&Value::Object(map.clone())) {
            Ok(value) => value,
            Err(_) => return false,
        };
        self.storage
            .borrow_mut()
            .map
            .insert(REMINDER_KEY.to_string(), text);
        true
    }

    fn parse_entry(value: &Value) -> Option<ReminderEntry> {
        let object = value.as_object()?;
        let status = match object.get("status").and_then(Value::as_str) {
            Some(text) if text == "scheduled" => text.to_string(),
            _ => return None,
        };
        let due_at_ms = match object.get("dueAtMs") {
            Some(value) => match value.as_i64() {
                Some(number) => number,
                None => value.as_f64()? as i64,
            },
            None => return None,
        };
        if due_at_ms <= 0 {
            return None;
        }
        let tz_offset_min = json_i64(object.get("tzOffsetMin")) as i32;
        let tz_name = match object.get("tzName").and_then(Value::as_str) {
            Some(text) => text.to_string(),
            None => String::new(),
        };
        Some(ReminderEntry {
            due_at_ms,
            tz_offset_min,
            tz_name,
            status,
        })
    }

    pub fn reminder_entry(&self, key: &str) -> Option<ReminderEntry> {
        let map = self.read_map();
        let value = map.get(key)?;
        Self::parse_entry(value)
    }

    pub fn local_offset_min(&self) -> i32 {
        0
    }

    fn note_exists(&self, key: &str) -> bool {
        self.notes.iter().any(|note| Self::key_of(note) == key)
    }

    fn entry_value(due: i64, snoozed_from: Option<Option<i64>>) -> Value {
        let mut object = Map::new();
        object.insert("dueAtMs".to_string(), json!(due));
        object.insert(
            "tzOffsetMin".to_string(),
            json!(0),
        );
        object.insert("tzName".to_string(), json!("UTC"));
        object.insert("status".to_string(), json!("scheduled"));
        object.insert("setAtMs".to_string(), json!(NOW));
        if let Some(previous) = snoozed_from {
            match previous {
                Some(value) => {
                    object.insert("snoozedFromMs".to_string(), json!(value));
                }
                None => {
                    object.insert("snoozedFromMs".to_string(), Value::Null);
                }
            }
        }
        Value::Object(object)
    }

    fn remap(
        &mut self,
        key: &str,
        when: i64,
        snoozed_from: Option<Option<i64>>,
    ) -> Option<ReminderEntry> {
        if key.is_empty() || !self.note_exists(key) {
            return None;
        }
        let mut map = self.read_map();
        let value = Self::entry_value(when, snoozed_from);
        map.insert(key.to_string(), value.clone());
        if !self.write_map(&map) {
            return None;
        }
        Self::parse_entry(&value)
    }

    pub fn reminder_set(&mut self, key: &str, due_at_ms: i64) -> bool {
        if due_at_ms <= 0 {
            self.announce("Pick a valid date and time.");
            return false;
        }
        let saved = match self.remap(key, due_at_ms, None) {
            Some(value) => value,
            None => return false,
        };
        let time = format_time(saved.due_at_ms);
        self.announce(&format!("Reminder set for {time}."));
        self.redraw();
        true
    }

    fn drop_key(&mut self, key: &str, message: &str) -> bool {
        let mut map = self.read_map();
        if !map.contains_key(key) {
            return false;
        }
        map.remove(key);
        if !self.write_map(&map) {
            return false;
        }
        self.announce(message);
        self.redraw();
        true
    }

    pub fn reminder_clear(&mut self, key: &str) -> bool {
        self.drop_key(key, "Reminder cleared. The note stays on the board.")
    }

    pub fn reminder_dismiss(&mut self, key: &str) -> bool {
        self.drop_key(key, "Reminder dismissed. The note stays on the board.")
    }

    pub fn reminder_snooze(&mut self, key: &str, ms: Option<i64>, now: Option<i64>) -> bool {
        let base = match now {
            Some(value) => value,
            None => NOW,
        };
        let span = match ms {
            Some(value) if value > 0 => value,
            _ => SNOOZE_MS,
        };
        let previous = self.reminder_entry(key).map(|entry| entry.due_at_ms);
        let saved = match self.remap(key, base + span, Some(previous)) {
            Some(value) => value,
            None => return false,
        };
        let time = format_time(saved.due_at_ms);
        self.announce(&format!("Reminder snoozed until {time}."));
        self.redraw();
        true
    }

    pub fn reminder_recover(&mut self, key: &str) -> bool {
        let mut map = self.read_map();
        if !map.contains_key(key) {
            return false;
        }
        map.remove(key);
        if !self.write_map(&map) {
            return false;
        }
        self.announce("Reminder recovered. The note is on the board.");
        self.pending_focus_key = Some(key.to_string());
        self.redraw();
        true
    }

    pub fn reminder_overdue(&self, now: i64) -> Vec<Overdue> {
        let map = self.read_map();
        let mut found = Vec::new();
        for note in &self.notes {
            let key = Self::key_of(note);
            let entry = match map.get(&key) {
                Some(value) => match Self::parse_entry(value) {
                    Some(parsed) => parsed,
                    None => continue,
                },
                None => continue,
            };
            if entry.due_at_ms > now {
                continue;
            }
            found.push(Overdue {
                key,
                note_text: Self::note_text(note),
                entry,
            });
        }
        found.sort_by_key(|item| item.entry.due_at_ms);
        found
    }

    fn prune(&mut self) -> bool {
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

    fn preview(text: &str) -> String {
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

    fn mark_cards(&mut self, items: &[Overdue]) {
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

    fn render_cards(&mut self) {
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

    fn redraw(&mut self) {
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

fn format_time(ms: i64) -> String {
    let total_minutes = ms.div_euclid(60_000);
    let minutes = total_minutes.rem_euclid(1440);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

pub fn input_value(ms: i64) -> String {
    let total_minutes = ms.div_euclid(60_000);
    let days = total_minutes.div_euclid(1440);
    let minutes = total_minutes.rem_euclid(1440);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}",
        minutes / 60,
        minutes % 60
    )
}

pub fn parse_input_value(text: &str) -> Option<i64> {
    let (date_part, time_part) = text.split_once('T')?;
    let mut date_parts = date_part.split('-');
    let year = date_parts.next()?.parse::<i64>().ok()?;
    let month = date_parts.next()?.parse::<i64>().ok()?;
    let day = date_parts.next()?.parse::<i64>().ok()?;
    let mut time_parts = time_part.split(':');
    let hour = time_parts.next()?.parse::<i64>().ok()?;
    let minute = time_parts.next()?.parse::<i64>().ok()?;
    let days = days_from_civil(year, month, day);
    let total_minutes = days * 1440 + hour * 60 + minute;
    Some(total_minutes * 60_000)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
