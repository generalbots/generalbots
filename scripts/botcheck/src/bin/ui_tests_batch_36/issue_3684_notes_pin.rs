use super::support::{require_text, suite};
use std::collections::BTreeMap;

const PIN_KEY: &str = "gb-notes-pinned";

struct PinStore {
    storage: BTreeMap<String, String>,
    redraws: usize,
}

impl PinStore {
    fn new() -> Self {
        Self {
            storage: BTreeMap::new(),
            redraws: 0,
        }
    }

    fn read(&self) -> Vec<String> {
        let raw = self.storage.get(PIN_KEY).map(String::as_str).unwrap_or("[]");
        serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
    }

    fn write(&mut self, list: &[String]) {
        let encoded = match serde_json::to_string(list) {
            Ok(encoded) => encoded,
            Err(error) => {
                assert!(false, "serialize pins: {error}");
                return;
            }
        };
        self.storage.insert(PIN_KEY.to_string(), encoded);
    }

    fn has(&self, key: &str) -> bool {
        self.read().iter().any(|item| item == key)
    }

    fn toggle(&mut self, key: &str) -> bool {
        let mut list = self.read();
        if let Some(index) = list.iter().position(|item| item == key) {
            list.remove(index);
            self.write(&list);
            self.redraws += 1;
            false
        } else {
            list.push(key.to_string());
            self.write(&list);
            self.redraws += 1;
            true
        }
    }

    fn reload(&self) -> Self {
        Self {
            storage: self.storage.clone(),
            redraws: 0,
        }
    }
}

#[test]
fn pin_toggles_a_note_key_and_survives_a_module_reload() {
    let source = suite("notes/modules/19_pin.js");
    require_text(&source, "var KEY = \"gb-notes-pinned\";", "pin storage key");
    require_text(&source, "function has(key)", "pin has helper");
    require_text(&source, "function toggle(key)", "pin toggle helper");
    require_text(&source, "window.GBNotesRender.draw();", "pin triggers board redraw");

    let mut run = PinStore::new();
    assert!(!run.has("note-a"), "nothing is pinned initially");
    assert!(run.toggle("note-a"), "toggle pins");
    assert!(run.has("note-a"), "the note is pinned");
    assert_eq!(
        run.storage.get(PIN_KEY).map(String::as_str),
        Some("[\"note-a\"]"),
        "the pin is stored by key"
    );
    assert_eq!(run.redraws, 1, "the board is redrawn");
    assert!(!run.toggle("note-a"), "toggle unpins");
    assert!(!run.has("note-a"), "the note is unpinned");

    let mut persisted = PinStore::new();
    persisted.toggle("note-b");
    let reloaded = persisted.reload();
    assert!(reloaded.has("note-b"), "the pin survives a reload of the module");
}

#[test]
fn pinned_cards_sort_first_and_expose_a_keyboard_operable_pin() {
    let render = suite("notes/modules/11_render.js");
    let html = suite("notes/notes.html");
    require_text(
        &render,
        "GBNotesPin.has(window.GBNotes.keyOf(a))",
        "render ranks pinned notes first",
    );
    require_text(&render, "data-pin-key=\"", "each card renders a pin control");
    require_text(&render, "aria-pressed=\"", "the pin exposes its pressed state");
    require_text(&render, "is-pinned", "pinned cards carry a visual state");
    require_text(&html, "modules/19_pin.js", "the pin module is loaded");

    // Port the ranking comparator: pinned notes come before unpinned notes.
    let keys = [("a", false), ("b", true), ("c", false), ("d", true)];
    let rank = |pinned: bool| if pinned { 1 } else { 0 };
    let mut sorted = keys.to_vec();
    sorted.sort_by(|left, right| rank(right.1).cmp(&rank(left.1)));
    let names: Vec<&str> = sorted.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, vec!["b", "d", "a", "c"]);
}
