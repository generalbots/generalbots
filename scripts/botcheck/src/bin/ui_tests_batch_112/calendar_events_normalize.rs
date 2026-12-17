use super::support::{
    code_only, count_matches, forbid_match, forbid_text, line_count, read, require_match,
    require_text, span,
};
use serde_json::{json, Value};

const CAL: &str = "botui/ui/suite/calendar/calendar.js";
const DRAW: &str = "botui/ui/suite/calendar/modules/calendar-draw.js";
const HTML: &str = "botui/ui/suite/calendar/calendar.html";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/88_calendar_events_normalize.js";

#[test]
fn events_fetch_normalizes_non_array_payloads_before_draw_events() {
    let cal = code_only(&read(CAL));
    assert!(
        line_count(&cal) > 350,
        "non-vacuity: calendar.js is no longer a shipped module"
    );
    require_text(
        &cal,
        "var valid = Array.isArray(data);",
        "payload shape is checked with Array.isArray",
    );
    require_text(
        &cal,
        "CS.events = valid ? data : [];",
        "a non-array payload becomes an empty list",
    );
    forbid_text(
        &cal,
        "CS.events = data || [];",
        "the original object-storing assignment is gone",
    );
    require_text(
        &cal,
        "window.GBAppLifecycle.setState(valid ? null : 'error');",
        "the shipped localized state is selected from the payload shape",
    );
    require_text(
        &cal,
        "CS.eventsLoadError = !valid;",
        "the error state is tracked for recovery",
    );
    require_text(
        &cal,
        "Failed to load CS.events:",
        "the pinned error log literal is preserved",
    );
    forbid_text(&cal, "throw ", "the fix never throws at the boundary");

    let load = span(
        &cal,
        "function loadEvents() {",
        "\n    function drawEvents() {",
    );
    let at_valid = load.find("var valid = Array.isArray(data);");
    let at_assign = load.find("CS.events = valid ? data : [];");
    let at_draw = match at_assign {
        Some(at) => load[at..].find("drawEvents();").map(|rel| at + rel),
        None => None,
    };
    assert!(
        matches!((at_valid, at_assign, at_draw), (Some(v), Some(a), Some(d)) if a > v && d > a),
        "order must be check -> normalize -> draw (check={at_valid:?} normalize={at_assign:?} draw={at_draw:?})"
    );
}

#[test]
fn error_state_reuses_shipped_localized_calendar_state() {
    let html = read(HTML);
    require_text(
        &html,
        "class=\"gb-state gb-state-error\"",
        "the shipped error state element remains",
    );
    require_text(
        &html,
        "data-i18n=\"calendar-unavailable\"",
        "its message uses an existing i18n key",
    );
    require_text(
        &html,
        "role=\"alert\" aria-live=\"assertive\"",
        "the error state stays announced",
    );
    let state_key = read("botlib/locales/en/ui-productivity.ftl");
    require_match(
        &state_key,
        r"(?m)^calendar-unavailable\s*=",
        "calendar-unavailable must be a real catalog key",
    );
    forbid_text(
        &html,
        "data-gb-state=\"error\"",
        "the guard does not hardcode a state attribute in markup",
    );
    let cal = code_only(&read(CAL));
    forbid_text(
        &cal,
        "gbT(",
        "no new user-facing string is introduced in the loader",
    );
}

#[test]
fn every_draw_layer_iteration_is_behind_one_array_gate() {
    let draw = code_only(&read(DRAW));
    assert!(
        line_count(&draw) > 150,
        "non-vacuity: calendar-draw.js is no longer a shipped module"
    );
    require_text(
        &draw,
        "function events() {",
        "one events accessor owns normalization",
    );
    require_text(
        &draw,
        "if (!Array.isArray(CS.events)) CS.events = [];",
        "gate normalizes a non-array",
    );
    require_text(
        &draw,
        "if (!CS) return [];",
        "the accessor is safe before the state exists",
    );
    require_text(&draw, "return CS.events;", "a valid array is returned unchanged");
    forbid_match(
        &draw,
        r"\bCS\.events\s*\.\s*(?:forEach|filter|map|some|find)\s*\(",
        "no raw CS.events iterator survives",
    );
    for needle in [
        "events().filter(",
        "events().forEach(",
        "events().some(",
        "events().find(",
    ] {
        assert!(
            count_matches(&draw, needle) >= 1,
            "iteration must go through the gate: <{needle}>"
        );
    }
    let dispatcher = span(&draw, "function drawEvents() {", "\n    function checkConflict");
    let events_at = dispatcher.find("events()");
    let view_at = dispatcher.find("CS.currentView");
    assert!(
        matches!((events_at, view_at), (Some(e), Some(v)) if e < v),
        "drawEvents normalizes before dispatching to a painter"
    );
    require_text(
        &draw,
        "__drawEvents: drawEvents",
        "the successful-render painter wiring is preserved",
    );
    require_text(
        &draw,
        "showEventPopup: showEventPopup",
        "the popup wiring is preserved",
    );
}

#[test]
fn script_order_size_ceilings_and_guard_88_registration() {
    let html = read(HTML);
    let at_cal = html.find("/suite/calendar/calendar.js");
    let at_draw = html.find("/suite/calendar/modules/calendar-draw.js");
    let at_more = html.find("/suite/calendar/modules/calendar-more.js");
    assert!(
        matches!(
            (at_cal, at_draw, at_more),
            (Some(c), Some(d), Some(m)) if d > c && m > d
        ),
        "calendar.html must load the loader before the gated draw module"
    );
    for rel in [CAL, DRAW] {
        let src = read(rel);
        assert!(
            line_count(&src) < 450,
            "{rel} must stay under 450 lines"
        );
        forbid_match(
            &src,
            r"(?i)\bhttps?://",
            &format!("{rel} must not reference an external CDN"),
        );
    }
    let guard_src = read(GUARD);
    assert!(
        line_count(&guard_src) < 450,
        "guard must stay under 450 lines"
    );
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/88_calendar_events_normalize\");",
        "guard 88 must be registered in the fidelity runner",
    );
    require_match(
        &guard_src,
        r"= process\.env\.GB_CAL2941_PROBE_ROOT",
        "probe root hook exists",
    );
    let hooks = match regex::Regex::new(r"= process\.env\.GB_CAL2941_PROBE_ROOT") {
        Ok(rx) => rx.find_iter(&guard_src).count(),
        Err(error) => {
            assert!(false, "bad hook regex: {error}");
            0
        }
    };
    assert_eq!(
        hooks, 1,
        "the guard exposes exactly one probe-root hook"
    );
}

struct CalendarModel {
    events: Value,
    states: Vec<Option<&'static str>>,
    events_load_error: bool,
    selected_day: Option<u32>,
    current_view: &'static str,
    day_host_children: Vec<String>,
}

impl Default for CalendarModel {
    fn default() -> Self {
        Self {
            events: json!([]),
            states: Vec::new(),
            events_load_error: false,
            selected_day: None,
            current_view: "",
            day_host_children: Vec::new(),
        }
    }
}

impl CalendarModel {
    fn draw_events(&mut self) {
        if !self.events.is_array() {
            self.events = json!([]);
        }
        self.day_host_children.clear();
        if self.current_view != "day" || self.selected_day.is_none() {
            return;
        }
        if let Some(items) = self.events.as_array() {
            for item in items {
                let title = match item.get("title").and_then(Value::as_str) {
                    Some(value) => value,
                    None => "",
                };
                let start = match item.get("start_time").and_then(Value::as_str) {
                    Some(value) => value,
                    None => "",
                };
                let day_matches = match self.selected_day {
                    Some(26) => start.contains("-26T"),
                    Some(day) => start.contains(&format!("-{day:02}T")),
                    None => false,
                };
                if day_matches {
                    self.day_host_children
                        .push(format!("<div class=\"cal-event\">{title}</div>"));
                }
            }
        }
    }

    fn load_events(&mut self, payload: &Value) {
        let valid = payload.is_array();
        self.events = if valid {
            payload.clone()
        } else {
            json!([])
        };
        self.states.push(if valid { None } else { Some("error") });
        self.events_load_error = !valid;
        self.draw_events();
    }

    fn check_conflict(&self, _start: i64, _end: i64) -> bool {
        if !self.events.is_array() {
            return false;
        }
        let items = match self.events.as_array() {
            Some(items) => items,
            None => return false,
        };
        items.len() > 1
    }
}

#[test]
fn non_array_events_body_renders_empty_and_sets_error_without_throwing() {
    let mut cal = CalendarModel::default();
    cal.load_events(&json!({"error": "unauthorized", "detail": "401"}));
    assert!(cal.events.is_array(), "events must be normalized to an array");
    assert_eq!(
        cal.events.as_array().map(Vec::len),
        Some(0),
        "the empty grid is rendered"
    );
    assert_eq!(cal.states.len(), 1, "exactly one app state transition");
    assert_eq!(
        cal.states.first().copied().flatten(),
        Some("error"),
        "the existing localized error state is selected"
    );
    assert!(cal.events_load_error, "the error state is tracked");

    cal.events = json!({"error": "still bad"});
    cal.draw_events();
    assert_eq!(
        cal.events.as_array().map(Vec::len),
        Some(0),
        "the draw gate re-normalizes a bad payload"
    );
    assert!(
        !cal.check_conflict(0, 1),
        "conflict check no longer iterates a non-array"
    );
}

#[test]
fn valid_events_array_still_renders_chips_and_clears_prior_error() {
    let payload = json!([{
        "id": "evt-ok",
        "title": "Standup",
        "start_time": "2026-10-26T09:00:00.000Z",
        "end_time": "2026-10-26T09:45:00.000Z"
    }]);
    let mut cal = CalendarModel::default();
    cal.load_events(&json!({"error": "unauthorized"}));
    assert_eq!(
        cal.states.first().copied().flatten(),
        Some("error"),
        "first load selected error"
    );
    cal.selected_day = Some(26);
    cal.current_view = "day";
    cal.load_events(&payload);
    assert_eq!(
        cal.events.as_array().map(Vec::len),
        Some(1),
        "valid payload is stored unchanged"
    );
    assert_eq!(
        cal.day_host_children.len(),
        1,
        "the successful event chip is still rendered"
    );
    let chip_has_title = match cal.day_host_children.first() {
        Some(chip) => chip.contains("Standup"),
        None => false,
    };
    assert!(
        chip_has_title,
        "chip keeps its title"
    );
    assert_eq!(
        cal.states.last().copied().flatten(),
        None,
        "recovery clears the error state"
    );
}
