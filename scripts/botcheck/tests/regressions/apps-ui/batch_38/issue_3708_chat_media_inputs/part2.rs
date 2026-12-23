use super::*;

impl Fixture {
    pub(super) fn recording_hidden(&self) -> bool {
        self.doc
            .by_id("gbVoiceRecording")
            .map(|node| self.doc.nodes[node].hidden)
            .unwrap_or(true)
    }

    pub(super) fn build_voice(&mut self) {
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
        doc.set_id(privacy, "gbVoicePrivacy");
        doc.set_text(
            privacy,
            "Voice messages stay in your draft until you press Send. Live voice streams microphone audio and sends transcribed messages automatically.",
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

    pub(super) fn move_tools(&mut self) {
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

    pub(super) fn bind_voice(&mut self) {
        self.move_tools();
        self.voice_sync();
    }

    pub(super) fn mic_allowed(&self) -> bool {
        self.get_storage("gb-intake-consent-mic") == Some("allowed")
    }

    pub(super) fn remember_mic(&mut self) {
        self.set_storage("gb-intake-consent-mic", "allowed");
    }

    pub(super) fn hide_voice_consent(&mut self) {
        if let Some(consent) = self.doc.by_id("gbVoiceConsent") {
            self.doc.set_hidden(consent, true);
        }
        self.pending = None;
    }

    pub(super) fn show_voice_consent(&mut self, action: Pending) {
        self.pending = Some(action);
        if let Some(consent) = self.doc.by_id("gbVoiceConsent") {
            if let Some(title) = self.doc.by_id("gbVoiceConsentTitle") {
                self.doc.set_text(title, "Allow microphone access?");
            }
            if let Some(detail) = self.doc.by_id("gbVoiceConsentDetail") {
                let text = if matches!(self.pending, Some(Pending::Duplex)) {
                    "Start live voice? Microphone audio will stream to the server and transcribed messages will be sent automatically until you stop."
                } else {
                    "Chat needs your microphone to record a voice message."
                };
                self.doc.set_text(detail, text);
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

    pub(super) fn voice_open(&mut self) {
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

    pub(super) fn voice_close(&mut self) {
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

    pub(super) fn voice_sync(&mut self) {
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

    pub(super) fn voice_btn_click(&mut self) {
        let btn = self.doc.one_id("voiceBtn");
        self.doc.focus(btn);
        self.doc.click_node(btn);
        self.voice_open();
        if !self.mic_allowed() {
            self.show_voice_consent(Pending::Dictation);
        }
    }

    pub(super) fn duplex_btn_click(&mut self) {
        let btn = self.doc.one_id("voiceDuplexBtn");
        self.doc.focus(btn);
        self.doc.click_node(btn);
        self.voice_open();
        if !self.duplex {
            self.show_voice_consent(Pending::Duplex);
        }
    }

    pub(super) fn voice_allow_click(&mut self) {
        let action = self.pending;
        self.hide_voice_consent();
        match action {
            Some(Pending::Dictation) => {
                self.remember_mic();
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

    pub(super) fn stop_click(&mut self) {
        if self.duplex {
            self.duplex = false;
        } else {
            self.recording = false;
        }
        self.voice_sync();
    }

    pub(super) fn dispatch_escape(&mut self) {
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
