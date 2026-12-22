use super::*;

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
    let Some(allow) = f.doc.query(voice, "[data-gb-voice-allow]") else {
        assert!(false, "voice allow");
        return;
    };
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
    let Some(privacy) = f.doc.query(voice, ".gb-voice-settings-privacy") else {
        assert!(false, "voice privacy");
        return;
    };
    let note = f.doc.text_content(privacy);
    assert!(note.contains("until you press Send") && note.contains("automatically"));
    assert_eq!(f.get_storage("gb-intake-consent-mic"), Some("allowed"));
    f.duplex_btn_click();
    assert!(!f.doc.nodes[voice_consent].hidden, "dictation approval never starts streaming");
    assert!(f.doc.text_content(f.doc.one_id("gbVoiceConsentDetail")).contains("stream to the server"));
    let shipped = suite("chat/modules/79b_voice_settings.js");
    assert!(shipped.contains("gb-intake-live-detail") && shipped.contains("if (action === startDictation) rememberMic()"));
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
        crate::batch_38::support::matches(&voice, r"stopForPrivacy")
            && crate::batch_38::support::matches(&voice, r"stop\(true\)"),
        "privacy stop discards unfinished take"
    );
    require_match(&voice, r"setDuplex\(false\)", "privacy stop ends live voice");
    assert!(
        crate::batch_38::support::matches(&voice, r"getTracks\(\)\.forEach")
            && crate::batch_38::support::matches(&voice, r"track\.stop\(\)"),
        "microphone tracks are stopped"
    );
    let camera = suite("chat/modules/77_camera.js");
    require_absent(&camera, r#"window\.sendMessage\s*\(\s*""\s*\)"#, "camera no longer sends on capture");
    require_match(&camera, r#"dispatchEvent\(new Event\("change""#, "camera stages the photo");
    require_match(&camera, r"chat-camera-attached", "camera tells person to review and Send");
    for event in ["gb:auth:logout", "gb:session:cleared", "gb-chat-session-changed",
                  "gb-tab-focused", "gb-window-close", "gb-bot-changed"] {
        assert!(voice.contains(event) && camera.contains(event), "release devices on {event}");
    }
    require_match(&voice, r"request !== requestSeq", "reject late microphone permission");
    require_match(&camera, r"captureSeq !== requestSeq", "reject stale JPEG encoding");
    require_match(&camera, r"pickerSeq === requestSeq", "bind system picker to current chat");
    require_match(&camera, r#"addEventListener\("visibilitychange""#, "camera watches visibility");
    assert!(
        crate::batch_38::support::matches(&camera, r"getTracks\(\)\.forEach")
            && crate::batch_38::support::matches(&camera, r"track\.stop\(\)"),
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
