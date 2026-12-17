use super::html::Document;
use super::support::{
    composer_and_sheet_fragment, require_absent, require_match, suite,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    Dictation,
    Duplex,
}

struct Fixture {
    doc: Document,
    storage: BTreeMap<String, String>,
    opener: Option<usize>,
    consent_kind: String,
    voice_opener: Option<usize>,
    pending: Option<Pending>,
    recording: bool,
    duplex: bool,
    voice_started: usize,
    was_active: bool,
    recording_home: Option<usize>,
    recording_anchor: Option<usize>,
}

impl Fixture {
    fn new() -> Self {
        let fragment = composer_and_sheet_fragment();
        let mut doc = Document::from_fragment(&fragment);
        let body = doc.body;
        let drive = doc.create_element("button");
        doc.set_id(drive, "driveAttachBtn");
        doc.set_attr(drive, "aria-label", "Attach from Drive");
        doc.append_child(body, drive);
        let mut fixture = Self {
            doc,
            storage: BTreeMap::new(),
            opener: None,
            consent_kind: String::new(),
            voice_opener: None,
            pending: None,
            recording: false,
            duplex: false,
            voice_started: 0,
            was_active: false,
            recording_home: None,
            recording_anchor: None,
        };
        fixture.build_voice();
        fixture.bind_voice();
        fixture
    }

    fn get_storage(&self, key: &str) -> Option<&str> {
        self.storage.get(key).map(String::as_str)
    }

    fn set_storage(&mut self, key: &str, value: &str) {
        self.storage.insert(key.to_string(), value.to_string());
    }

    fn remove_storage(&mut self, key: &str) {
        self.storage.remove(key);
    }

    fn intake_nodes(&mut self) {
        if self.doc.by_id("gbIntakePhotosInput").is_none() {
            let input = self.doc.create_element("input");
            self.doc.set_attr(input, "type", "file");
            self.doc.set_attr(input, "accept", "image/*");
            self.doc.set_id(input, "gbIntakePhotosInput");
            self.doc.nodes[input].style_display = "none".to_string();
            let body = self.doc.body;
            self.doc.append_child(body, input);
        }
    }

    fn set_intake_status(&mut self, text: &str) {
        self.intake_nodes();
        if let Some(status) = self.doc.by_id("gbIntakeStatus") {
            self.doc.set_text(status, text);
        }
    }

    fn hide_intake_consent(&mut self) {
        self.intake_nodes();
        if let Some(consent) = self.doc.by_id("gbIntakeConsent") {
            self.doc.set_hidden(consent, true);
        }
    }

    fn show_intake_consent(&mut self, kind: &str) -> bool {
        self.intake_nodes();
        let Some(consent) = self.doc.by_id("gbIntakeConsent") else {
            return false;
        };
        self.consent_kind = kind.to_string();
        if let Some(kind_node) = self.doc.by_id("gbIntakeConsentKind") {
            self.doc.nodes[kind_node].value = kind.to_string();
        }
        if let Some(title) = self.doc.by_id("gbIntakeConsentTitle") {
            let text = if kind == "camera" {
                "Allow camera access?"
            } else {
                "Allow microphone access?"
            };
            self.doc.set_text(title, text);
        }
        if let Some(detail) = self.doc.by_id("gbIntakeConsentDetail") {
            let text = if kind == "camera" {
                "Chat needs your camera to take a photo."
            } else {
                "Chat needs your microphone to record a voice message."
            };
            self.doc.set_text(detail, text);
        }
        self.doc.set_hidden(consent, false);
        if let Some(allow) = self.doc.query(consent, "[data-gb-intake-allow]") {
            self.doc.focus(allow);
        }
        true
    }

    fn intake_open(&mut self) {
        self.intake_nodes();
        let Some(sheet) = self.doc.by_id("gbIntakeSheet") else {
            return;
        };
        if !self.doc.nodes[sheet].hidden {
            return;
        }
        self.opener = self.doc.active_element;
        self.hide_intake_consent();
        self.set_intake_status("");
        self.doc.set_hidden(sheet, false);
        if let Some(first) = self
            .doc
            .query(sheet, r#".gb-intake-row[data-gb-intake="camera"]"#)
        {
            self.doc.focus(first);
        }
    }

    fn intake_close(&mut self) {
        self.intake_nodes();
        let Some(sheet) = self.doc.by_id("gbIntakeSheet") else {
            return;
        };
        self.doc.set_hidden(sheet, true);
        self.hide_intake_consent();
        self.set_intake_status("");
        if let Some(opener) = self.opener {
            self.doc.focus(opener);
        }
        self.opener = None;
    }

    fn file_btn_click(&mut self) {
        let file = self.doc.one_id("fileBtn");
        self.doc.focus(file);
        self.doc.click_node(file);
        self.intake_open();
    }

    fn open_camera(&mut self) {
        self.intake_nodes();
        if let Some(trigger) = self.doc.by_id("cameraBtn") {
            self.intake_close();
            self.doc.click_node(trigger);
        }
    }

    fn intake_row_click(&mut self, action: &str) {
        self.intake_nodes();
        let sheet = self.doc.one_id("gbIntakeSheet");
        if self.doc.nodes[sheet].hidden {
            return;
        }
        if action == "camera" {
            if self.get_storage("gb-intake-consent-camera") == Some("allowed") {
                self.open_camera();
            } else {
                self.show_intake_consent("camera");
            }
        } else if action == "photos" {
            self.intake_close();
            if let Some(photos) = self.doc.by_id("gbIntakePhotosInput") {
                self.doc.click_node(photos);
            }
        } else if action == "file" {
            if self.doc.by_id("messageFile").is_some() {
                self.intake_close();
                let message_file = self.doc.one_id("messageFile");
                self.doc.click_node(message_file);
            } else {
                self.set_intake_status("This option is not available on this device.");
            }
        } else if action == "drive" {
            if let Some(button) = self.doc.by_id("driveAttachBtn") {
                self.intake_close();
                self.doc.click_node(button);
            } else {
                self.set_intake_status("Drive is not available in this workspace.");
            }
        }
    }

    fn intake_allow_click(&mut self) {
        self.intake_nodes();
        let kind = self.consent_kind.clone();
        self.set_storage(&format!("gb-intake-consent-{kind}"), "allowed");
        self.hide_intake_consent();
        if kind == "camera" {
            self.open_camera();
        }
    }

    fn intake_ready(&mut self) {
        self.intake_nodes();
    }
}

#[path = "issue_3708_chat_media_inputs/part2.rs"]
mod part2;

#[path = "issue_3708_chat_media_inputs/part3.rs"]
mod part3;
