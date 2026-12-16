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

    fn recording_hidden(&self) -> bool {
        self.doc
            .by_id("gbVoiceRecording")
            .map(|node| self.doc.nodes[node].hidden)
            .unwrap_or(true)
    }

    fn build_voice(&mut self) {
        let mut doc = std::mem::replace(&mut self.doc, Document::new());
        let overlay = doc.create_element("div");
        doc.set_class_name(overlay, "gb-voice-settings");
        doc.set_id(overlay, "gbVoiceSettings");
        doc.set_hidden(overlay, true);
        doc.set_attr(overlay, "role", "dialog");
        doc.set_attr(overlay, "aria-modal", "true");
        doc.set_attr(overlay, "aria-labelledby", "gbVoiceSettingsTitle");
        doc.set_attr(overlay, "aria-describedby", "gbVoicePrivacy");

        let backdrop = doc.create_element("div");
        doc.set_class_name(backdrop, "gb-voice-settings-backdrop");
        doc.set_attr(backdrop, "data-gb-voice-close", "");
        doc.append_child(overlay, backdrop);

        let panel = doc.create_element("div");
        doc.set_class_name(panel, "gb-voice-settings-panel");
        let grab = doc.create_element("div");
        doc.set_class_name(grab, "gb-voice-settings-grab");
        doc.set_attr(grab, "aria-hidden", "true");
        doc.append_child(panel, grab);
        let title = doc.create_element("div");
        doc.set_class_name(title, "gb-voice-settings-title");
        doc.set_text(title, "Voice");
        doc.set_id(title, "gbVoiceSettingsTitle");
        doc.append_child(panel, title);

        let consent = doc.create_element("div");
        doc.set_class_name(consent, "gb-voice-settings-consent");
        doc.set_id(consent, "gbVoiceConsent");
        doc.set_hidden(consent, true);
        let consent_title = doc.create_element("div");
        doc.set_class_name(consent_title, "gb-voice-settings-consent-title");
        doc.set_id(consent_title, "gbVoiceConsentTitle");
        doc.append_child(consent, consent_title);
        let consent_detail = doc.create_element("div");
        doc.set_class_name(consent_detail, "gb-voice-settings-consent-detail");
        doc.set_id(consent_detail, "gbVoiceConsentDetail");
        doc.append_child(consent, consent_detail);
        let consent_actions = doc.create_element("div");
        doc.set_class_name(consent_actions, "gb-voice-settings-consent-actions");
        let allow = doc.create_element("button");
        doc.set_class_name(allow, "gb-voice-settings-allow");
        doc.set_text(allow, "Allow");
        doc.set_attr(allow, "type", "button");
        doc.set_attr(allow, "data-gb-voice-allow", "");
        let deny = doc.create_element("button");
        doc.set_text(deny, "Deny");
        doc.set_attr(deny, "type", "button");
        doc.set_attr(deny, "data-gb-voice-deny", "");
        doc.append_child(consent_actions, allow);
        doc.append_child(consent_actions, deny);
        doc.append_child(consent, consent_actions);
        doc.append_child(panel, consent);

        let list = doc.create_element("div");
        doc.set_class_name(list, "gb-voice-settings-list");
        doc.set_id(list, "gbVoiceSettingsList");
        doc.append_child(panel, list);

        let recording = doc.create_element("div");
        doc.set_class_name(recording, "gb-voice-settings-recording");
        doc.set_id(recording, "gbVoiceSettingsRecording");
        doc.append_child(panel, recording);

        let status = doc.create_element("div");
        doc.set_class_name(status, "gb-voice-settings-status");
        doc.set_id(status, "gbVoiceSettingsStatus");
        doc.set_attr(status, "role", "status");
        doc.set_attr(status, "aria-live", "polite");
        doc.set_attr(status, "aria-atomic", "true");
        doc.append_child(panel, status);

        let privacy = doc.create_element("div");
        doc.set_class_name(privacy, "gb-voice-settings-privacy");
        doc.set_text(
            privacy,
            "Microphone access starts only after you choose. A recording is attached to your draft; nothing is sent until you press Send.",
        );
        doc.append_child(panel, privacy);

        let done = doc.create_element("button");
        doc.set_class_name(done, "gb-intake-cancel");
        doc.set_text(done, "Cancel");
        doc.set_attr(done, "type", "button");
        doc.set_attr(done, "data-gb-voice-close", "");
        doc.append_child(panel, done);

        doc.append_child(overlay, panel);
        let body = doc.body;
        doc.append_child(body, overlay);
        self.doc = doc;
    }

    fn move_tools(&mut self) {
        let list = self.doc.one_id("gbVoiceSettingsList");
        for id in ["ttsToggle", "voiceDuplexBtn"] {
            if let Some(button) = self.doc.by_id(id) {
                self.doc.add_class(button, "gb-voice-settings-row");
                if self.doc.parent(button) != Some(list) {
                    self.doc.append_child(list, button);
                }
            }
        }
    }

    fn bind_voice(&mut self) {
        self.move_tools();
        self.voice_sync();
    }

    fn mic_allowed(&self) -> bool {
        self.get_storage("gb-intake-consent-mic") == Some("allowed")
    }

    fn remember_mic(&mut self) {
        self.set_storage("gb-intake-consent-mic", "allowed");
    }

    fn hide_voice_consent(&mut self) {
        if let Some(consent) = self.doc.by_id("gbVoiceConsent") {
            self.doc.set_hidden(consent, true);
        }
        self.pending = None;
    }

    fn show_voice_consent(&mut self, action: Pending) {
        self.pending = Some(action);
        if let Some(consent) = self.doc.by_id("gbVoiceConsent") {
            if let Some(title) = self.doc.by_id("gbVoiceConsentTitle") {
                self.doc.set_text(title, "Allow microphone access?");
            }
            if let Some(detail) = self.doc.by_id("gbVoiceConsentDetail") {
                self.doc.set_text(detail, "Chat needs your microphone to record a voice message.");
            }
            self.doc.set_hidden(consent, false);
            if let Some(allow) = self.doc.query(consent, "[data-gb-voice-allow]") {
                self.doc.focus(allow);
            }
        }
        if let Some(status) = self.doc.by_id("gbVoiceSettingsStatus") {
            self.doc.set_text(status, "");
        }
    }

    fn voice_open(&mut self) {
        let Some(voice) = self.doc.by_id("gbVoiceSettings") else {
            return;
        };
        if self.doc.nodes[voice].hidden {
            self.voice_opener = self.doc.active_element;
        }
        self.doc.set_hidden(voice, false);
        if self.recording_home.is_none() {
            if let Some(recording) = self.doc.by_id("gbVoiceRecording") {
                self.recording_home = self.doc.parent(recording);
                self.recording_anchor = self.doc.next_element_sibling(recording);
            }
        }
        if let Some(slot) = self.doc.by_id("gbVoiceSettingsRecording") {
            if let Some(recording) = self.doc.by_id("gbVoiceRecording") {
                if self.doc.parent(recording) != Some(slot) {
                    self.doc.append_child(slot, recording);
                }
            }
        }
        self.move_tools();
        if let Some(list) = self.doc.by_id("gbVoiceSettingsList") {
            if let Some(first) = self.doc.query(list, ".gb-voice-settings-row") {
                self.doc.focus(first);
            }
        }
    }

    fn voice_close(&mut self) {
        let Some(voice) = self.doc.by_id("gbVoiceSettings") else {
            return;
        };
        self.doc.set_hidden(voice, true);
        if let Some(home) = self.recording_home {
            if let Some(recording) = self.doc.by_id("gbVoiceRecording") {
                if self.doc.parent(recording) != Some(home) {
                    self.doc.insert_before(home, recording, self.recording_anchor);
                }
            }
        }
        self.hide_voice_consent();
        if let Some(status) = self.doc.by_id("gbVoiceSettingsStatus") {
            self.doc.set_text(status, "");
        }
        if let Some(opener) = self.voice_opener {
            self.doc.focus(opener);
        }
        self.voice_opener = None;
    }

    fn voice_sync(&mut self) {
        let mode = if self.duplex {
            "duplex"
        } else if self.recording {
            "one-shot"
        } else {
            ""
        };
        let active = !mode.is_empty();
        if let Some(recording) = self.doc.by_id("gbVoiceRecording") {
            self.doc.set_hidden(recording, !active);
        }
        if active {
            if let Some(label) = self.doc.by_id("gbVoiceRecordingLabel") {
                let text = if mode == "duplex" { "Live voice" } else { "Recording" };
                self.doc.set_text(label, text);
            }
            if !self.was_active {
                if let Some(live) = self.doc.by_id("gbVoiceRecordingLive") {
                    self.doc.set_text(live, "Recording started. Use Stop to finish.");
                }
            }
        } else if self.was_active {
            if let Some(live) = self.doc.by_id("gbVoiceRecordingLive") {
                self.doc.set_text(live, "Recording stopped.");
            }
            if let Some(timer) = self.doc.by_id("gbVoiceRecordingTimer") {
                self.doc.set_text(timer, "0:00");
            }
        }
        self.was_active = active;
    }

    fn voice_btn_click(&mut self) {
        let btn = self.doc.one_id("voiceBtn");
        self.doc.focus(btn);
        self.doc.click_node(btn);
        self.voice_open();
        if !self.mic_allowed() {
            self.show_voice_consent(Pending::Dictation);
        }
    }

    fn duplex_btn_click(&mut self) {
        let btn = self.doc.one_id("voiceDuplexBtn");
        self.doc.focus(btn);
        self.doc.click_node(btn);
        self.voice_open();
        if !self.mic_allowed() {
            self.show_voice_consent(Pending::Duplex);
        }
    }

    fn voice_allow_click(&mut self) {
        self.remember_mic();
        let action = self.pending;
        self.hide_voice_consent();
        match action {
            Some(Pending::Dictation) => {
                self.recording = true;
                self.voice_started += 1;
                self.voice_sync();
            }
            Some(Pending::Duplex) => {
                self.duplex = true;
                self.voice_sync();
            }
            None => {}
        }
    }

    fn stop_click(&mut self) {
        if self.duplex {
            self.duplex = false;
        } else {
            self.recording = false;
        }
        self.voice_sync();
    }

    fn dispatch_escape(&mut self) {
        if let Some(sheet) = self.doc.by_id("gbIntakeSheet") {
            if !self.doc.nodes[sheet].hidden {
                self.intake_close();
            }
        }
        if let Some(voice) = self.doc.by_id("gbVoiceSettings") {
            if !self.doc.nodes[voice].hidden {
                self.voice_close();
            }
        }
    }
}

#[test]
fn chat_media_inputs_offline_contract() {
    let mut f = Fixture::new();

    // 1. six adapters still exist once with original names and ids.
    let expected = [
        ("messageFile", None),
        ("cameraFileInput", None),
        ("driveAttachBtn", Some("Attach from Drive")),
        ("ttsToggle", Some("Auto-read replies: off")),
        ("voiceBtn", Some("Voice input — click to speak")),
        ("voiceDuplexBtn", Some("Continuous voice — speak and listen hands-free")),
    ];
    for (id, label) in expected {
        let node = f.doc.one_id(id);
        if let Some(label) = label {
            assert_eq!(f.doc.attr(node, "aria-label"), Some(label), "{id} keeps its name");
        }
    }
    assert_eq!(f.doc.attr(f.doc.one_id("fileBtn"), "for"), Some("messageFile"));
    assert!(f.doc.attr(f.doc.one_id("messageFile"), "multiple").is_some());
    assert_eq!(f.doc.attr(f.doc.one_id("cameraFileInput"), "capture"), Some("environment"));

    // 2. Add opens one chooser with files, photos, camera and Drive.
    let sheet = f.doc.one_id("gbIntakeSheet");
    assert_eq!(
        f.doc.query_all(sheet, ".gb-intake-row[data-gb-intake]").len(),
        4,
        "four Add sources"
    );
    for source in ["file", "photos", "camera", "drive"] {
        assert_eq!(
            f.doc
                .query_all(sheet, &format!("[data-gb-intake=\"{source}\"]"))
                .len(),
            1,
            "{source} row"
        );
    }
    assert_eq!(f.doc.query_all(sheet, "[data-gb-intake=\"voice\"]").len(), 0);
    assert_eq!(f.doc.query_all(sheet, ".gb-intake-privacy").len(), 1);
    f.file_btn_click();
    assert!(!f.doc.nodes[sheet].hidden, "desktop Add opens the chooser");
    f.dispatch_escape();
    assert!(f.doc.nodes[sheet].hidden, "Escape closes the chooser");
    assert_eq!(f.doc.active_element, Some(f.doc.one_id("fileBtn")), "focus returns to Add");
    f.intake_ready();
    assert_eq!(
        f.doc.doc_query_all("#gbIntakePhotosInput").len(),
        1,
        "re-ready keeps one photos picker"
    );

    // 3. Drive and camera reuse adapters; unavailable states explain.
    let drive = f.doc.one_id("driveAttachBtn");
    let drive_before = f.doc.nodes[drive].clicks;
    f.file_btn_click();
    f.intake_row_click("drive");
    assert_eq!(f.doc.nodes[drive].clicks, drive_before + 1, "Drive row clicks shipped button");
    assert!(f.doc.nodes[sheet].hidden, "chooser yields to Drive picker");

    let camera = f.doc.one_id("cameraBtn");
    let camera_before = f.doc.nodes[camera].clicks;
    f.file_btn_click();
    f.intake_row_click("camera");
    let consent = f.doc.one_id("gbIntakeConsent");
    assert!(!f.doc.nodes[consent].hidden, "camera disclosure appears before device access");
    assert_eq!(f.doc.nodes[camera].clicks, camera_before, "camera device does not start before consent");
    f.intake_allow_click();
    assert_eq!(f.doc.nodes[camera].clicks, camera_before + 1, "Allow starts shipped camera adapter");
    assert_eq!(f.get_storage("gb-intake-consent-camera"), Some("allowed"));

    f.doc.detach(drive);
    f.file_btn_click();
    f.intake_row_click("drive");
    assert!(!f.doc.nodes[sheet].hidden, "chooser stays open when Drive unavailable");
    let status = f.doc.one_id("gbIntakeStatus");
    assert!(
        f.doc.text_content(status).contains("Drive is not available"),
        "unavailable Drive is explained"
    );
    f.dispatch_escape();

    // 4. Voice asks for one consent, then keeps recording visible.
    f.remove_storage("gb-intake-consent-mic");
    f.voice_btn_click();
    assert_eq!(f.voice_started, 0, "dictation does not start before consent");
    let voice = f.doc.one_id("gbVoiceSettings");
    let voice_consent = f.doc.one_id("gbVoiceConsent");
    assert!(!f.doc.nodes[voice].hidden, "Voice opens its labeled settings sheet");
    assert!(!f.doc.nodes[voice_consent].hidden, "microphone disclosure is visible");
    assert!(
        f.doc.text_content(f.doc.one_id("gbVoiceConsentDetail")).to_ascii_lowercase().contains("microphone"),
        "disclosure explains microphone use"
    );
    let allow = f
        .doc
        .query(voice, "[data-gb-voice-allow]")
        .expect("voice allow");
    f.doc.click_node(allow);
    f.voice_allow_click();
    assert_eq!(f.voice_started, 1, "Allow starts dictation adapter");
    assert_eq!(f.get_storage("gb-intake-consent-mic"), Some("allowed"));
    let recording = f.doc.one_id("gbVoiceRecording");
    assert!(!f.doc.nodes[recording].hidden, "recording strip stays visible");
    assert_eq!(
        f.doc.parent(recording),
        Some(f.doc.one_id("gbVoiceSettingsRecording")),
        "same recording strip moves into voice sheet"
    );
    assert_eq!(f.doc.text_content(f.doc.one_id("gbVoiceRecordingLabel")), "Recording");
    assert_eq!(f.doc.attr(f.doc.one_id("gbVoiceRecordingTimer"), "aria-hidden"), Some("true"));
    assert_eq!(f.doc.attr(f.doc.one_id("gbVoiceRecordingLive"), "aria-live"), Some("polite"));
    assert!(
        f.doc.text_content(f.doc.one_id("gbVoiceRecordingLive")).to_ascii_lowercase().contains("started"),
        "start is announced once"
    );
    let stop = f.doc.one_id("gbVoiceRecordingStop");
    assert_eq!(f.doc.text_content(stop).trim(), "Stop", "visible Stop control");
    f.stop_click();
    assert!(!f.recording, "Stop ends one-shot recording");
    assert!(f.doc.nodes[recording].hidden, "strip hides after stop");
    assert!(
        f.doc.text_content(f.doc.one_id("gbVoiceRecordingLive")).to_ascii_lowercase().contains("stopped"),
        "stop is announced once"
    );

    // 5. continuous voice and read-aloud live in the labeled voice settings.
    let list = f.doc.one_id("gbVoiceSettingsList");
    assert_eq!(f.doc.parent(f.doc.one_id("ttsToggle")), Some(list));
    assert_eq!(f.doc.parent(f.doc.one_id("voiceDuplexBtn")), Some(list));
    assert_eq!(f.doc.attr(f.doc.one_id("ttsToggle"), "aria-label"), Some("Auto-read replies: off"));
    assert_eq!(
        f.doc.attr(f.doc.one_id("voiceDuplexBtn"), "aria-label"),
        Some("Continuous voice — speak and listen hands-free")
    );
    let privacy = f
        .doc
        .query(voice, ".gb-voice-settings-privacy")
        .expect("voice privacy");
    assert!(f.doc.text_content(privacy).to_ascii_lowercase().contains("nothing is sent"));
    f.remove_storage("gb-intake-consent-mic");
    f.duplex_btn_click();
    assert!(!f.duplex, "continuous voice does not start before consent");
    f.voice_allow_click();
    assert!(f.duplex, "Allow starts continuous voice");
    assert_eq!(f.doc.text_content(f.doc.one_id("gbVoiceRecordingLabel")), "Live voice");
    f.stop_click();
    assert!(!f.duplex, "Stop ends live voice");
    f.voice_btn_click();
    f.dispatch_escape();
    assert!(f.doc.nodes[voice].hidden, "Escape closes voice settings");
    assert_eq!(
        f.doc.parent(f.doc.one_id("gbVoiceRecording")),
        Some(f.doc.one_id("chatForm")),
        "recording strip returns to composer"
    );
    assert_eq!(f.doc.active_element, Some(f.doc.one_id("voiceBtn")), "focus returns to Voice");
}

#[test]
fn dictation_and_camera_stage_attachments_and_release_devices() {
    let voice = suite("chat/modules/76_voice.js");
    require_absent(&voice, r#"window\.sendMessage\s*\(\s*""\s*\)"#, "voice no longer sends on completion");
    require_match(&voice, r#"dispatchEvent\(new Event\("change""#, "voice announces staged attachment");
    require_match(&voice, r"chat-voice-attached", "voice tells person to review and Send");
    require_match(&voice, r"getElapsedMs", "voice exposes elapsed recording time");
    require_match(&voice, r#"addEventListener\("visibilitychange""#, "voice watches visibility");
    require_match(&voice, r#"addEventListener\("pagehide""#, "voice releases on page hide");
    assert!(
        super::support::matches(&voice, r"stopForPrivacy")
            && super::support::matches(&voice, r"stop\(true\)"),
        "privacy stop discards unfinished take"
    );
    require_match(&voice, r"setDuplex\(false\)", "privacy stop ends live voice");
    assert!(
        super::support::matches(&voice, r"getTracks\(\)\.forEach")
            && super::support::matches(&voice, r"track\.stop\(\)"),
        "microphone tracks are stopped"
    );
    let camera = suite("chat/modules/77_camera.js");
    require_absent(&camera, r#"window\.sendMessage\s*\(\s*""\s*\)"#, "camera no longer sends on capture");
    require_match(&camera, r#"dispatchEvent\(new Event\("change""#, "camera stages the photo");
    require_match(&camera, r"chat-camera-attached", "camera tells person to review and Send");
    require_match(&camera, r#"addEventListener\("visibilitychange""#, "camera watches visibility");
    assert!(
        super::support::matches(&camera, r"getTracks\(\)\.forEach")
            && super::support::matches(&camera, r"track\.stop\(\)"),
        "camera tracks are stopped"
    );
}

#[test]
fn touch_targets_stay_44px_and_sheets_use_identity_tokens() {
    let css = suite("chat/chat-media-inputs.css");
    for name in [
        "gb-voice-recording",
        "gb-voice-recording-stop",
        "gb-voice-settings-row",
        "gb-voice-settings-consent-actions button",
    ] {
        assert!(css.contains(name), "{name} is styled");
    }
    require_match(&css, r"min-height:\s*44px", "44px floor is declared");
    require_match(&css, r"min-width:\s*44px", "44px Stop width is declared");
    require_match(&css, r"var\(--id-", "identity tokens are used");
    require_match(&css, r"\.gb-voice-settings\[hidden\]\s*\{\s*display:\s*none", "hidden sheet removed from layout");
    let base = suite("chat/chat-composer.css");
    require_match(&base, r"\.gb-intake-row[\s\S]*?min-height:\s*52px", "Add rows keep 52px target");
    require_match(
        &base,
        r"\.gb-intake-consent-actions button,[\s\S]*?\.gb-intake-cancel[\s\S]*?min-height:\s*44px",
        "consent and cancel stay at 44px",
    );
}
