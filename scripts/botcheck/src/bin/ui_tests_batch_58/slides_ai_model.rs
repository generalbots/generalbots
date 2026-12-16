use serde_json::Value;

pub const RESULT_MODULE: &str = "slides/modules/04b_ai_result.js";
pub const EVENTS_MODULE: &str = "slides/modules/04_events.js";
pub const STALE: &str = "The deck or slide changed. Check the selection and try again.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideWrite {
    pub presentation_id: String,
    pub slide_index: i64,
    pub notes: String,
}

pub struct SlidesEnv {
    pub deck_id: String,
    pub slide_index: i64,
    pub elements: Vec<String>,
    pub notes_value: String,
    pub prompt_value: String,
    pub focus: String,
    pub response_text: String,
    pub proposal_attr: String,
    pub card: bool,
    pub card_state: Option<String>,
    pub card_deck: String,
    pub card_slide: i64,
    pub card_notes: String,
    pub card_title: String,
    pub preview: String,
    pub current_text: String,
    pub apply_disabled: bool,
    pub discard_disabled: bool,
    pub undo_disabled: bool,
    pub status_role: String,
    pub status_text: String,
    pub writes: Vec<SlideWrite>,
    pub busy: bool,
    pub applied: bool,
    pub before_notes: String,
    pub fail_next: bool,
    pub hold_saves: bool,
    pub pending_save: bool,
    snapshot_deck: String,
    snapshot_index: i64,
    snapshot_identity: String,
}

fn identity(elements: &[String]) -> String {
    elements.join(",")
}

impl SlidesEnv {
    pub fn new() -> Self {
        Self {
            deck_id: "deck-A".to_string(),
            slide_index: 2,
            elements: Vec::new(),
            notes_value: String::new(),
            prompt_value: "draft the notes".to_string(),
            focus: String::new(),
            response_text: String::new(),
            proposal_attr: String::new(),
            card: false,
            card_state: None,
            card_deck: String::new(),
            card_slide: 0,
            card_notes: String::new(),
            card_title: String::new(),
            preview: String::new(),
            current_text: String::new(),
            apply_disabled: false,
            discard_disabled: false,
            undo_disabled: true,
            status_role: String::new(),
            status_text: String::new(),
            writes: Vec::new(),
            busy: false,
            applied: false,
            before_notes: String::new(),
            fail_next: false,
            hold_saves: false,
            pending_save: false,
            snapshot_deck: String::new(),
            snapshot_index: 0,
            snapshot_identity: String::new(),
        }
    }

    pub fn setup(before: &str) -> Self {
        let mut env = Self::new();
        env.notes_value = before.to_string();
        env
    }

    fn stale_reason(&self) -> &'static str {
        if !self.card {
            return "";
        }
        if self.snapshot_deck != self.deck_id
            || self.snapshot_index != self.slide_index
            || self.snapshot_identity != identity(&self.elements)
        {
            return STALE;
        }
        ""
    }

    fn same_view(&self) -> bool {
        self.stale_reason().is_empty()
    }

    fn update_field(&mut self, text: &str) {
        if self.same_view() {
            self.notes_value = text.to_string();
        }
        self.current_text = if text.trim().is_empty() {
            "No current notes".to_string()
        } else {
            text.to_string()
        };
    }

    pub fn deliver(&mut self, payload: &Value) {
        self.response_text = payload
            .get("response")
            .or_else(|| payload.get("result"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.card = false;
        self.card_state = None;
        self.busy = false;
        self.applied = false;
        self.apply_disabled = false;
        self.discard_disabled = false;
        self.undo_disabled = true;
        self.status_text.clear();
        self.status_role.clear();
        self.proposal_attr = "none".to_string();

        if payload.get("action").and_then(Value::as_str) != Some("slides.slide.notes") {
            return;
        }
        let Some(fields) = payload.get("data").and_then(Value::as_object) else {
            return;
        };
        let notes = ["notes", "speaker_notes", "text"]
            .iter()
            .find_map(|key| {
                fields
                    .get(*key)
                    .and_then(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .map(str::to_string)
            });
        let Some(notes) = notes else {
            return;
        };
        let index = fields
            .get("slide_index")
            .and_then(|value| {
                value
                    .as_i64()
                    .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
            })
            .unwrap_or(self.slide_index);
        if index < 0 {
            return;
        }
        let deck = if !self.deck_id.is_empty() {
            self.deck_id.clone()
        } else {
            fields
                .get("presentation_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        if deck.is_empty() {
            return;
        }
        self.proposal_attr = "notes".to_string();
        self.card = true;
        self.card_deck = deck;
        self.card_slide = index;
        self.card_notes = notes.clone();
        self.card_title = format!("Review notes for slide {}", index + 1);
        self.preview = notes;
        self.before_notes = self.notes_value.clone();
        self.current_text = if self.before_notes.trim().is_empty() {
            "No current notes".to_string()
        } else {
            self.before_notes.clone()
        };
        self.status_role = "status".to_string();
        self.snapshot_deck = self.deck_id.clone();
        self.snapshot_index = self.slide_index;
        self.snapshot_identity = identity(&self.elements);
    }

    fn check_stale(&mut self) -> bool {
        if self.busy || self.applied || !self.card {
            return false;
        }
        let reason = self.stale_reason();
        if reason.is_empty() {
            return false;
        }
        self.apply_disabled = true;
        self.card_state = Some("stale".to_string());
        self.status_text = reason.to_string();
        true
    }

    pub fn apply_click(&mut self) {
        if self.busy || self.applied {
            return;
        }
        if self.check_stale() {
            return;
        }
        self.busy = true;
        self.discard_disabled = true;
        self.apply_disabled = true;
        self.undo_disabled = true;
        self.status_text = "Applying the proposed notes…".to_string();
        self.writes.push(SlideWrite {
            presentation_id: self.card_deck.clone(),
            slide_index: self.card_slide,
            notes: self.card_notes.clone(),
        });
        if self.hold_saves {
            self.pending_save = true;
            return;
        }
        if self.fail_next {
            self.fail_save();
        } else {
            self.finish_apply();
        }
    }

    pub fn release_save(&mut self) {
        if self.pending_save {
            self.pending_save = false;
            self.finish_apply();
        }
    }

    fn finish_apply(&mut self) {
        self.applied = true;
        self.busy = false;
        self.discard_disabled = false;
        self.apply_disabled = true;
        self.undo_disabled = false;
        let notes = self.card_notes.clone();
        self.update_field(&notes);
        self.status_text = format!("Notes applied to slide {}.", self.card_slide + 1);
    }

    fn fail_save(&mut self) {
        self.busy = false;
        self.discard_disabled = false;
        self.apply_disabled = false;
        self.undo_disabled = true;
        self.status_text = "The notes could not be saved. Try again.".to_string();
    }

    pub fn undo_click(&mut self) {
        if self.busy || !self.applied {
            return;
        }
        self.busy = true;
        self.discard_disabled = true;
        self.apply_disabled = true;
        self.undo_disabled = true;
        self.status_text = "Restoring the previous notes…".to_string();
        self.writes.push(SlideWrite {
            presentation_id: self.card_deck.clone(),
            slide_index: self.card_slide,
            notes: self.before_notes.clone(),
        });
        self.applied = false;
        self.busy = false;
        self.discard_disabled = false;
        self.apply_disabled = false;
        self.undo_disabled = true;
        let before = self.before_notes.clone();
        self.update_field(&before);
        self.status_text = "The previous notes were restored.".to_string();
    }

    pub fn discard_click(&mut self) {
        if self.busy {
            return;
        }
        self.card = false;
        self.proposal_attr = "discarded".to_string();
        self.focus = "prompt".to_string();
    }

    pub fn after_swap(&mut self) {
        self.check_stale();
    }

    pub fn set_slide(&mut self, index: i64) {
        self.slide_index = index;
    }

    pub fn set_elements(&mut self, ids: &[&str]) {
        self.elements = ids.iter().map(|value| (*value).to_string()).collect();
    }
}

pub fn proposal() -> Value {
    serde_json::json!({
        "response": "Review",
        "action": "slides.slide.notes",
        "data": { "slide_index": 2, "notes": "XYZ" }
    })
}
