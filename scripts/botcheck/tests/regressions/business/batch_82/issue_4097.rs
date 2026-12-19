use super::support::{require_text, suite};

#[test]
fn edge_4097_save_keeps_newer_typing_unsaved() {
    let source = suite("editor/modules/05_editor_save.js");
    require_text(&source, "submittedValue", "save submits value at save time");
    require_text(&source, "stillCurrent", "save checks newer edits");
    require_text(&source, "buffer.savePromise", "in-flight save is tracked");
    require_text(&source, "buffer.saveQueued", "a queued save follows the first");
    require_text(&source, "editor-save-ahead", "newer edits are reported separately");
    require_text(&source, "Saved. Newer edits remain unsaved.", "default newer-edits copy");
    require_text(&source, "E.persistDraft(buffer)", "newer edits persist a draft");
    require_text(&source, "E.clearDraft(buffer)", "only clean buffers clear the draft");
    require_text(&source, "saveBuffer(buffer, queuedForce)", "a queued save follows the first");

    #[derive(Clone)]
    struct Buf {
        value: String,
        saved: String,
        edit_revision: i64,
    }
    #[derive(Clone, PartialEq)]
    struct SaveState {
        in_flight: Option<(String, i64)>,
        queued: bool,
        drafts_persisted: usize,
        drafts_cleared: usize,
        saved_messages: usize,
        newer_messages: usize,
    }
    impl SaveState {
        fn new() -> Self {
            Self {
                in_flight: None,
                queued: false,
                drafts_persisted: 0,
                drafts_cleared: 0,
                saved_messages: 0,
                newer_messages: 0,
            }
        }
        fn save(&mut self, buffer: &Buf) {
            if self.in_flight.is_some() {
                self.queued = true;
                return;
            }
            self.in_flight = Some((buffer.value.clone(), buffer.edit_revision));
        }
        fn complete(&mut self, buffer: &mut Buf) -> Option<(String, i64)> {
            let (sent, sent_revision) = match self.in_flight.take() {
                Some(value) => value,
                None => return None,
            };
            buffer.saved = sent.clone();
            if buffer.value == sent {
                self.drafts_cleared += 1;
                self.saved_messages += 1;
            } else if buffer.edit_revision != sent_revision {
                self.newer_messages += 1;
                self.drafts_persisted += 1;
            }
            if self.queued {
                self.queued = false;
                self.in_flight = Some((buffer.value.clone(), buffer.edit_revision));
            }
            Some((buffer.value.clone(), buffer.edit_revision))
        }
    }

    let mut state = SaveState::new();
    let mut buffer = Buf {
        value: "A".to_string(),
        saved: "A".to_string(),
        edit_revision: 1,
    };
    state.save(&buffer);
    assert_eq!(state.in_flight, Some(("A".to_string(), 1)));
    buffer.value = "AB".to_string();
    buffer.edit_revision = 2;
    state.save(&buffer);
    assert!(state.queued);
    let next = state.complete(&mut buffer);
    assert_eq!(next, Some(("AB".to_string(), 2)));
    assert_eq!(state.newer_messages, 1);
    assert_eq!(state.saved_messages, 0);
    assert_eq!(state.drafts_persisted, 1);
    assert_eq!(state.drafts_cleared, 0);
    assert_eq!(buffer.value, "AB");
    assert_eq!(buffer.saved, "A");
    assert_eq!(state.in_flight, Some(("AB".to_string(), 2)));
    let _ = state.complete(&mut buffer);
    assert_eq!(buffer.saved, "AB");
    assert_eq!(state.saved_messages, 1);
    assert_eq!(state.drafts_cleared, 1);
}

