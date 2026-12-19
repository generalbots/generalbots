use serde_json::{json, Value};

pub const PT_ADDING: &str = "Adicionando nota…";
pub const PT_ADDED_COUNT: &str = "Nota adicionada. Notas no quadro: {count}.";

#[derive(Clone, Debug)]
struct Note {
    id: String,
    ts: i64,
    text: String,
    color: String,
    role: String,
    mine: bool,
    x: Option<i64>,
    y: Option<i64>,
}

impl Note {
    fn key(&self) -> String {
        if self.id.is_empty() {
            self.ts.to_string()
        } else {
            self.id.clone()
        }
    }
}

#[derive(Clone, Debug)]
struct LocalStored {
    text: String,
    color: String,
    ts: i64,
    pending: bool,
    x: Option<i64>,
    y: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub key: String,
    pub editor_focused: bool,
    pub editor_scrolled: bool,
}

struct PendingAdd {
    id: String,
    text: String,
    color: String,
    slot: Option<(i64, i64)>,
}

pub struct NotesModel {
    store_initialized: bool,
    server_mode: bool,
    server_notes: Vec<Note>,
    storage: Vec<LocalStored>,
    sync_in_flight: bool,
    hold_sync: bool,
    add_in_flight: bool,
    add_bound: bool,
    pub add_handlers: usize,
    pub cards: Vec<Card>,
    pending_focus: Option<String>,
    pub notes_count_text: String,
    pub add_status_text: String,
    deferred_count: bool,
    pub posts: usize,
    requests: Vec<(String, String)>,
    pending_add: Option<PendingAdd>,
    next_ts: i64,
}

impl NotesModel {
    pub fn new() -> Self {
        Self {
            store_initialized: false,
            server_mode: false,
            server_notes: Vec::new(),
            storage: Vec::new(),
            sync_in_flight: false,
            hold_sync: false,
            add_in_flight: false,
            add_bound: false,
            add_handlers: 0,
            cards: Vec::new(),
            pending_focus: None,
            notes_count_text: String::new(),
            add_status_text: String::new(),
            deferred_count: false,
            posts: 0,
            requests: Vec::new(),
            pending_add: None,
            next_ts: 1_700_000_010_000,
        }
    }

    fn seed_notes() -> Vec<Note> {
        vec![
            Note {
                id: "n2".to_string(),
                ts: 1_700_000_002_000,
                text: "second".to_string(),
                color: "#bfdbfe".to_string(),
                role: "owner".to_string(),
                mine: true,
                x: Some(16),
                y: Some(168),
            },
            Note {
                id: "n1".to_string(),
                ts: 1_700_000_001_000,
                text: "first".to_string(),
                color: "#fef3c7".to_string(),
                role: "owner".to_string(),
                mine: true,
                x: Some(16),
                y: Some(16),
            },
        ]
    }

    fn count_label(total: usize) -> String {
        if total == 1 {
            "1 note".to_string()
        } else {
            format!("{total} notes")
        }
    }

    fn render(&mut self) {
        let keys: Vec<String> = if self.server_mode {
            self.server_notes.iter().map(Note::key).collect()
        } else {
            self.storage.iter().map(|note| note.ts.to_string()).collect()
        };
        self.notes_count_text = Self::count_label(keys.len());
        let focus = self.pending_focus.take();
        self.cards = keys
            .into_iter()
            .map(|key| {
                let focused = match &focus {
                    Some(target) => target == &key,
                    None => false,
                };
                Card {
                    key,
                    editor_focused: focused,
                    editor_scrolled: focused,
                }
            })
            .collect();
    }

    fn attach(&mut self) {
        if !self.add_bound {
            self.add_bound = true;
            self.add_handlers = 1;
        }
        self.render();
    }

    fn announce_adding(&mut self) {
        self.add_status_text = PT_ADDING.to_string();
    }

    fn announce_added(&mut self) {
        self.deferred_count = false;
        let count = self.cards.len().to_string();
        self.add_status_text = PT_ADDED_COUNT.replace("{count}", &count);
    }

    fn merge_pending(&mut self) {
        let pending: Vec<LocalStored> = self
            .storage
            .iter()
            .filter(|note| note.pending)
            .cloned()
            .collect();
        for note in pending {
            let merged = Note {
                id: format!("pending-{}", note.ts),
                ts: note.ts,
                text: note.text,
                color: note.color,
                role: "owner".to_string(),
                mine: true,
                x: None,
                y: None,
            };
            self.server_notes.insert(0, merged);
        }
    }

    fn flush_pending(&mut self) {
        let queue: Vec<LocalStored> = self
            .storage
            .iter()
            .filter(|note| note.pending)
            .cloned()
            .collect();
        for note in queue {
            self.storage.retain(|entry| !(entry.pending && entry.ts == note.ts));
            self.posts += 1;
            self.requests
                .push(("/api/notes".to_string(), "POST".to_string()));
            let id = format!("new-{}", self.posts);
            let pending_id = format!("pending-{}", note.ts);
            if let Some(index) = self
                .server_notes
                .iter()
                .position(|entry| entry.id == pending_id)
            {
                self.server_notes.remove(index);
            }
            let created = Note {
                id,
                ts: 1_700_000_010_000 + self.posts as i64,
                text: note.text,
                color: note.color,
                role: "owner".to_string(),
                mine: true,
                x: note.x.or(Some(16)),
                y: note.y.or(Some(16)),
            };
            self.server_notes.insert(0, created);
            self.render();
        }
    }

    fn complete_sync(&mut self) {
        self.server_notes = Self::seed_notes();
        self.merge_pending();
        self.server_mode = true;
        self.sync_in_flight = false;
        self.render();
        if self.deferred_count {
            self.announce_added();
        }
        self.flush_pending();
    }

    fn start_sync(&mut self, hold: bool) {
        self.requests
            .push(("/api/notes".to_string(), "GET".to_string()));
        if hold {
            self.sync_in_flight = true;
            self.hold_sync = true;
            return;
        }
        self.complete_sync();
    }

    pub fn open_and_close_share(&mut self) {}

    pub fn inject_notes(&mut self, hold: bool) {
        self.cards.clear();
        self.notes_count_text.clear();
        self.add_status_text.clear();
        self.add_bound = false;
        self.add_handlers = 0;
        if !self.store_initialized {
            self.store_initialized = true;
            self.attach();
            self.start_sync(hold);
        } else {
            self.attach();
            self.start_sync(false);
        }
    }

    pub fn release_notes(&mut self) {
        if self.hold_sync && self.sync_in_flight {
            self.hold_sync = false;
            self.complete_sync();
        }
    }

    pub fn click_add(&mut self) {
        if self.add_in_flight {
            return;
        }
        let text = String::new();
        let color = "#fef3c7".to_string();
        if self.server_mode {
            self.add_in_flight = true;
            self.announce_adding();
            self.posts += 1;
            self.requests
                .push(("/api/notes".to_string(), "POST".to_string()));
            self.pending_add = Some(PendingAdd {
                id: format!("new-{}", self.posts),
                text,
                color,
                slot: Some((480, 16)),
            });
            return;
        }
        let mut newest = 0i64;
        for note in &self.storage {
            if note.ts > newest {
                newest = note.ts;
            }
        }
        let ts = if newest > self.next_ts {
            newest + 1
        } else {
            self.next_ts
        };
        self.next_ts = ts + 1;
        self.announce_adding();
        self.storage.insert(
            0,
            LocalStored {
                text,
                color,
                ts,
                pending: true,
                x: Some(480),
                y: Some(16),
            },
        );
        self.pending_focus = Some(ts.to_string());
        self.render();
        if self.sync_in_flight {
            self.deferred_count = true;
        } else {
            self.announce_added();
        }
    }

    pub fn tick(&mut self) {
        if let Some(pending) = self.pending_add.take() {
            self.add_in_flight = false;
            self.server_notes.insert(
                0,
                Note {
                    id: pending.id.clone(),
                    ts: 1_700_000_010_000 + self.posts as i64,
                    text: pending.text,
                    color: pending.color,
                    role: "owner".to_string(),
                    mine: true,
                    x: pending.slot.map(|slot| slot.0),
                    y: pending.slot.map(|slot| slot.1),
                },
            );
            self.pending_focus = Some(pending.id);
            self.render();
            self.announce_added();
        }
    }

    pub fn stored_json(&self) -> Value {
        Value::Array(
            self.storage
                .iter()
                .map(|note| {
                    json!({
                        "text": note.text,
                        "color": note.color,
                        "ts": note.ts,
                        "pending": note.pending,
                    })
                })
                .collect(),
        )
    }

    pub fn create_request_count(&self) -> usize {
        self.requests
            .iter()
            .filter(|request| request.0 == "/api/notes" && request.1 == "POST")
            .count()
    }
}
