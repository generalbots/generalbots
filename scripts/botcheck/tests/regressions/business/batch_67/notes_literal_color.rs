//! Port of `issue_3964_notes_literal_color_words_offline.js`.
//!
//! Reproduces the notes store and command-delta add path in Rust and checks
//! that the shipped files keep the literal body separate from the color field.

use super::common::{read_text, Checks};
use std::path::Path;

const COLORS: [&str; 6] = [
    "#fef3c7", "#fde68a", "#d9f99d", "#a7f3d0", "#bfdbfe", "#fbcfe8",
];

pub struct Note {
    pub text: String,
    pub color: String,
}

pub struct NotesEnv {
    notes: Vec<Note>,
    next_palette: usize,
}

impl NotesEnv {
    pub fn new() -> Self {
        Self {
            notes: Vec::new(),
            next_palette: 0,
        }
    }

    fn color_value(&self, color: Option<&str>) -> Option<String> {
        let raw = color?;
        if raw.is_empty() {
            return None;
        }
        match raw.to_lowercase().as_str() {
            "yellow" => Some("#fef3c7".to_string()),
            "amber" => Some("#fde68a".to_string()),
            "green" => Some("#d9f99d".to_string()),
            "cyan" => Some("#a7f3d0".to_string()),
            "blue" => Some("#bfdbfe".to_string()),
            "pink" | "purple" => Some("#fbcfe8".to_string()),
            _ => Some(raw.to_string()),
        }
    }

    pub fn add(&mut self, text: &str, color: Option<&str>) {
        let chosen = self.color_value(color);
        let pick = match chosen {
            Some(value) => value,
            None => {
                let value = COLORS[self.next_palette % COLORS.len()].to_string();
                self.next_palette += 1;
                value
            }
        };
        self.notes.insert(
            0,
            Note {
                text: text.to_string(),
                color: pick,
            },
        );
    }

    pub fn apply_delta_add(&mut self, text: &str, color: Option<&str>) {
        self.add(text, color);
    }

    pub fn record(&self) -> &[Note] {
        &self.notes
    }

    pub fn colors(&self) -> &[&str] {
        &COLORS
    }
}

pub fn run(root: &Path, checks: &mut Checks) {
    let notes_source = read_text(root, "botui/ui/suite/notes/notes.js");
    let delta_source = read_text(root, "botui/ui/suite/notes/modules/13_delta.js");

    checks.contains_in(
        &notes_source,
        "const clean = typeof text === \"string\" ? text : \"\";",
        "notes.add keeps the body literal",
    );
    checks.contains_in(
        &notes_source,
        "const chosen = colorValue(color);",
        "notes.add reads color only from the separate field",
    );
    checks.contains_in(
        &notes_source,
        "\"#fef3c7\", \"#fde68a\", \"#d9f99d\", \"#a7f3d0\", \"#bfdbfe\", \"#fbcfe8\"",
        "the shipped palette matches the fixture",
    );
    checks.contains_in(
        &notes_source,
        "amber: \"#fde68a\"",
        "named colors are resolved through COLOR_NAMES",
    );
    checks.rejects_in(
        &notes_source,
        r"clean\.(match|replace|split|indexOf)\(",
        "the body is not scanned or stripped for color words",
    );
    checks.contains_in(
        &delta_source,
        "notes.add(textOf(op), typeof op.color === \"string\" ? op.color : null);",
        "the delta handler forwards the explicit color field",
    );

    let mut env = NotesEnv::new();

    env.add("Order blue folders for Friday", Some("#fde68a"));
    let note = env.record().first();
    checks.check(
        note.map(|value| value.text.as_str()) == Some("Order blue folders for Friday"),
        "a sentence with a color word keeps every word and respects explicit color",
    );
    checks.check(
        note.map(|value| value.color.as_str()) == Some("#fde68a"),
        "the explicit color is stored on the note",
    );

    env.add("blue", None);
    let note = env.record().first();
    checks.check(
        note.map(|value| value.text.as_str()) == Some("blue"),
        "a one-word color note stays literal without an explicit color",
    );
    checks.check(
        note.map(|value| env.colors().contains(&value.color.as_str()))
            == Some(true),
        "the card gets a palette color",
    );

    env.add("Green", Some("green"));
    let note = env.record().first();
    checks.check(
        note.map(|value| value.text.as_str()) == Some("Green"),
        "a capitalized one-word color stays literal",
    );
    checks.check(
        note.map(|value| value.color.as_str()) == Some("#d9f99d"),
        "a capitalized one-word color plus explicit named color",
    );

    let body = "Red alert:\n  call Ana, then pay the blue invoice!";
    env.add(body, Some("#fbcfe8"));
    let note = env.record().first();
    checks.check(
        note.map(|value| value.text.as_str()) == Some(body),
        "multiline punctuation and spacing survive unchanged",
    );
    checks.check(
        note.map(|value| value.color.as_str()) == Some("#fbcfe8"),
        "explicit pink color is preserved on multiline content",
    );

    env.apply_delta_add("Order blue folders for Friday", Some("amber"));
    let note = env.record().first();
    checks.check(
        note.map(|value| value.text.as_str()) == Some("Order blue folders for Friday"),
        "a command delta keeps the literal text and applies its color field",
    );
    checks.check(
        note.map(|value| value.color.as_str()) == Some("#fde68a"),
        "the command delta's named color resolves to amber",
    );

    env.apply_delta_add("Pay red invoice", None);
    let note = env.record().first();
    checks.check(
        note.map(|value| value.text.as_str()) == Some("Pay red invoice"),
        "a command delta without a color does not turn a color word into color",
    );
    checks.check(
        note.map(|value| env.colors().contains(&value.color.as_str()))
            == Some(true),
        "the command delta card gets a palette color",
    );
}
