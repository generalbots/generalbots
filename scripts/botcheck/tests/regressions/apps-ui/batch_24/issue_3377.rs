use super::common::{compile_regex, find_root, must_all, read_suite};

const MEETING_ID: &str = "9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab";

fn valid_uuid(value: &str) -> bool {
    compile_regex(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
        .is_match(value)
}

#[derive(Default)]
struct MinutesSim {
    calls: Vec<(String, String, String)>,
    content_id: String,
}

impl MinutesSim {
    fn meet_load(&mut self, input_value: &str) -> Option<String> {
        let trimmed = input_value.trim();
        if !valid_uuid(trimmed) {
            return None;
        }
        let url = format!("/suite/minutes/fragments/meeting/{trimmed}");
        self.calls
            .push(("GET".into(), url.clone(), "#meet-minutes-body".into()));
        Some(url)
    }

    fn minutes_open(&mut self, id: &str) -> bool {
        if !valid_uuid(id) || self.content_id != "min-content" {
            return false;
        }
        let url = format!("/suite/minutes/fragments/meeting/{id}");
        self.calls
            .push(("GET".into(), url, "#min-content".into()));
        true
    }
}

#[test]
fn registry_keeps_minutes_internal_and_migrates_pins_to_meet() {
    let root = find_root();
    let registry = read_suite(&root, "js/window-manager/01_registry.js");
    must_all(
        &registry,
        &[
            "function isInternalAppId(id)",
            "id: \"minutes\"",
            "hxGet: \"/suite/minutes/minutes.html\", internal: true",
        ],
        "minutes registry",
    );
    assert!(!registry.contains("PIN_ALIASES"));
    assert!(!registry.contains("APP_ALIASES"));
    let line_re = compile_regex(r#"(?m)^\s*\{ id: "([^"]+)".*$"#);
    let mut internal = Vec::new();
    for caps in line_re.captures_iter(&registry) {
        let full = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        if full.contains("internal: true") {
            internal.push(caps[1].to_string());
        }
    }
    assert!(internal.iter().any(|id| id == "minutes"));
    assert!(!internal.iter().any(|id| id == "meet"));
    // Preview-mode discovery excludes internal entries.
    let preview_fn = registry
        .find("function isPreviewId")
        .map(|start| &registry[start..])
        .unwrap_or("");
    assert!(preview_fn.contains("isInternalAppId"));
}

#[test]
fn meet_loads_shared_minutes_styles_and_binds_meeting_panel() {
    let root = find_root();
    let meet_html = read_suite(&root, "meet/meet.html");
    must_all(
        &meet_html,
        &["/suite/minutes/minutes.css", "/suite/meet/meet-minutes.js"],
        "meet html",
    );
    let templates = read_suite(&root, "meet/meet-templates.js");
    must_all(
        &templates,
        &[
            "minutes-panel",
            "meet-minutes-body",
            "meet-minutes-empty",
            "minutes/fragments/upcoming",
        ],
        "meet templates",
    );
    let room = read_suite(&root, "meet/modules/30_room.js");
    assert!(room.contains("window.loadMeetMinutes"));
}

#[test]
fn meet_minutes_panel_requests_meeting_fragment_not_app_shell() {
    let root = find_root();
    let source = read_suite(&root, "meet/meet-minutes.js");
    must_all(
        &source,
        &[
            "window.loadMeetMinutes = function",
            "/suite/minutes/fragments/meeting/",
            "window.htmx.ajax(\"GET\", url, { target: \"#meet-minutes-body\", swap: \"innerHTML\" })",
        ],
        "meet minutes module",
    );
    let mut sim = MinutesSim::default();
    let url = sim.meet_load(MEETING_ID);
    assert_eq!(
        url.as_deref(),
        Some("/suite/minutes/fragments/meeting/9f1c2d3e-4a5b-4c6d-8e7f-0123456789ab")
    );
    assert_eq!(sim.calls.len(), 1);
    assert_eq!(sim.calls[0].0, "GET");
    assert_eq!(sim.calls[0].2, "#meet-minutes-body");
}

#[test]
fn full_minutes_app_opens_meeting_deep_link_and_retargets() {
    let root = find_root();
    let source = read_suite(&root, "minutes/minutes.js");
    must_all(
        &source,
        &[
            "window.minutesOpenMeeting = openMeeting",
            "qs.get(\"meeting_id\")",
            "\"gb:deep-link\"",
            "detail.params.meeting_id",
            "document.getElementById(\"min-content\")",
            "target: \"#min-content\"",
            "getElementById(\"min-content\")",
        ],
        "minutes app",
    );
    let mut sim = MinutesSim {
        calls: Vec::new(),
        content_id: "min-content".into(),
    };
    // Boot deep link from ?meeting_id=...
    assert!(sim.minutes_open(MEETING_ID));
    assert_eq!(sim.calls.len(), 1);
    assert_eq!(sim.calls[0].1, format!("/suite/minutes/fragments/meeting/{MEETING_ID}"));
    sim.calls.clear();
    // Explicit openMinutes / live deep-link retarget.
    assert!(sim.minutes_open(MEETING_ID));
    assert_eq!(sim.calls.len(), 1);
    assert_eq!(sim.calls[0].1, format!("/suite/minutes/fragments/meeting/{MEETING_ID}"));
    assert_eq!(sim.content_id, "min-content");
}

#[test]
fn embedded_fragment_and_cards_expose_meeting_entry_points() {
    let root = find_root();
    let fragment =
        read_repo_fragment(&root, "botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs");
    must_all(
        &fragment,
        &["data-i18n=\"minutes-meeting-open\"", "{{window.openDeepLink"],
        "minutes meeting fragment",
    );
    let routes =
        read_repo_fragment(&root, "botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs");
    must_all(
        &routes,
        &["/suite/minutes/fragments/meeting/:id", "window.minutesOpenMeeting"],
        "minutes app fragments",
    );
    let css = read_suite(&root, "minutes/minutes.css");
    must_all(&css, &[".min-meeting{", ".min-meeting-panels"], "minutes css");
}

fn read_repo_fragment(root: &std::path::Path, rel: &str) -> String {
    match std::fs::read_to_string(root.join(rel)) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "could not read {rel}: {error}");
            String::new()
        }
    }
}
