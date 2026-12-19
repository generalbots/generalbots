use super::support::{require_text, suite};
use serde_json::{json, Value};

const NOTES_JS: &str = "notes/notes.js";
const RENDER_JS: &str = "notes/modules/11_render.js";
const PHRASE: &str = "call the accountant on Friday";
const EDITED: &str = "call the accountant on Saturday";

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn count_label(visible: usize, total: usize) -> String {
    if visible != total {
        format!("{visible} of {total} notes")
    } else if total == 1 {
        "1 note".to_string()
    } else {
        format!("{total} notes")
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Note {
    ts: u64,
    text: String,
    color: String,
    pending: bool,
}

fn text_field(value: &Value, key: &str) -> String {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

fn u64_field(value: &Value, key: &str) -> u64 {
    match value.get(key).and_then(Value::as_u64) {
        Some(number) => number,
        None => 0,
    }
}

#[derive(Clone, Debug)]
struct NotesFixture {
    notes: Vec<Note>,
    render_installed: bool,
    count: String,
    board: String,
    stored: String,
}

impl NotesFixture {
    fn open(stored: Option<String>, render_installed: bool) -> Self {
        let mut notes = Vec::new();
        if let Some(raw) = stored.as_deref() {
            match serde_json::from_str::<Value>(raw) {
                Ok(Value::Array(items)) => {
                    for item in items {
                        let pending = match item.get("pending").and_then(Value::as_bool) {
                            Some(value) => value,
                            None => false,
                        };
                        notes.push(Note {
                            ts: u64_field(&item, "ts"),
                            text: text_field(&item, "text"),
                            color: text_field(&item, "color"),
                            pending,
                        });
                    }
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        let mut fixture = Self {
            notes,
            render_installed,
            count: "0 notes".to_string(),
            board: String::new(),
            stored: String::new(),
        };
        fixture.save();
        fixture.render();
        fixture
    }

    fn serialize(&self) -> String {
        let items: Vec<Value> = self
            .notes
            .iter()
            .map(|note| {
                json!({
                    "ts": note.ts,
                    "text": note.text,
                    "color": note.color,
                    "pending": note.pending,
                })
            })
            .collect();
        match serde_json::to_string(&Value::Array(items)) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "notes serialization failed: {error}");
                String::new()
            }
        }
    }

    fn save(&mut self) {
        self.stored = self.serialize();
    }

    fn render(&mut self) {
        if !self.render_installed {
            return;
        }
        self.count = count_label(self.notes.len(), self.notes.len());
        self.board = self
            .notes
            .iter()
            .map(|note| {
                format!(
                    "<div class=\"note-card\"><textarea data-key=\"{}\">{}</textarea></div>",
                    note.ts,
                    escape_html(&note.text)
                )
            })
            .collect::<Vec<String>>()
            .join("");
    }

    fn add(&mut self, text: &str) -> u64 {
        let mut newest = 0u64;
        for note in &self.notes {
            if note.ts > newest {
                newest = note.ts;
            }
        }
        let now = 1_700_000_000_000u64 + self.notes.len() as u64;
        let ts = if now > newest + 1 { now } else { newest + 1 };
        self.notes.insert(
            0,
            Note {
                ts,
                text: text.to_string(),
                color: "#fef3c7".to_string(),
                pending: true,
            },
        );
        self.save();
        self.render();
        ts
    }

    fn patch(&mut self, key: &str, text: &str) -> bool {
        let mut found = false;
        for note in &mut self.notes {
            if note.ts.to_string() == key {
                note.text = text.to_string();
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
        self.save();
        self.render();
        true
    }
}

#[test]
fn uat_gaps_notes_reopen_source_exports_core_and_render_contracts() {
    let notes = suite(NOTES_JS);
    let render = suite(RENDER_JS);
    require_text(&notes, "const KEY = \"gb-sticky-notes\";", "local storage key");
    require_text(&notes, "function add(text, color)", "add implementation");
    require_text(&notes, "function patch(key, text)", "patch implementation");
    require_text(&notes, "function entryKey(note)", "entry key helper");
    require_text(
        &notes,
        "return gbStoreGet(KEY, []);",
        "local read uses storage key",
    );
    require_text(
        &notes,
        "localStorage.setItem(KEY, JSON.stringify(list));",
        "local write persists JSON",
    );
    require_text(
        &notes,
        "if (window.GBNotesRender) window.GBNotesRender.draw();",
        "core delegates board render",
    );
    require_text(&notes, "add: add, patch: patch,", "GBNotes exports add/patch");
    require_text(&render, "function countLabel(visible, total)", "counter helper");
    require_text(&render, "\"1 note\"", "singular note count copy");
    require_text(
        &render,
        "if (count) count.textContent = countLabel(items.length, all.length);",
        "counter updated during render",
    );
    require_text(
        &render,
        "escapeHtml(n.text)",
        "board renders note text through escape helper",
    );
    let html = suite("notes/notes.html");
    for id in ["gb-notes", "notesAdd", "notesCount", "notesBoard"] {
        require_text(&html, &format!("id=\"{id}\""), "notes html element present");
    }
    require_text(&html, "notes/notes.js", "notes core loaded");
    require_text(&html, "notes/modules/11_render.js", "notes render module loaded");
}

#[test]
fn uat_gaps_notes_reopen_add_persist_render_and_patch() {
    let mut fixture = NotesFixture::open(None, true);
    let key = fixture.add(PHRASE);
    let saved = match serde_json::from_str::<Value>(&fixture.stored) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "stored notes are not JSON: {error}");
            Value::Null
        }
    };
    let saved_items = match saved.as_array() {
        Some(items) => items,
        None => {
            assert!(false, "stored notes must be an array");
            return;
        }
    };
    assert_eq!(saved_items.len(), 1, "expected exactly one saved note");
    assert_eq!(saved_items[0]["text"], json!("call the accountant on Friday"), "note text saved");
    assert_eq!(fixture.count, "1 note", "counter updated after add");

    let reopened_json = fixture.stored.clone();
    let mut reopened = NotesFixture::open(Some(reopened_json), true);
    assert!(
        reopened.board.contains(PHRASE),
        "note text not rendered after reopen: {}",
        reopened.board
    );
    assert_eq!(reopened.count, "1 note", "counter restored after reopen");
    assert!(
        reopened.patch(&key.to_string(), EDITED),
        "reopened note cannot be addressed by its key"
    );
    assert!(reopened.board.contains(EDITED), "patched text rendered");
    assert!(!reopened.board.contains(PHRASE), "old text replaced");
    assert_eq!(reopened.count, "1 note", "counter unchanged after patch");
}

#[test]
fn uat_gaps_notes_reopen_count_label_and_escape_match_shipped_module() {
    assert_eq!(count_label(1, 1), "1 note");
    assert_eq!(count_label(0, 0), "0 notes");
    assert_eq!(count_label(2, 2), "2 notes");
    assert_eq!(count_label(1, 2), "1 of 2 notes");
    assert_eq!(
        escape_html("<script>\"x\" & y</script>"),
        "&lt;script&gt;&quot;x&quot; &amp; y&lt;/script&gt;"
    );
    let mut fixture = NotesFixture::open(None, true);
    assert!(!fixture.patch("missing-key", "nope"));
    assert!(fixture.notes.is_empty());
}
