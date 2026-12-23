//! Offline regression for issue #4494: Timer custom durations must be parsed as
//! whole values, rejected with localized feedback without mutating the session,
//! and separated from the active-session switch confirmation.

use std::fs;
use std::path::{Path, PathBuf};

const TIMER_JS: &str = include_str!("../../../../../botui/ui/suite/timer/timer.js");
const TIMER_HTML: &str = include_str!("../../../../../botui/ui/suite/timer/timer.html");
const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let start_index = source.find(start).expect("start marker");
    let rest = &source[start_index..];
    let end_index = rest.find(end).expect("end marker");
    &rest[..end_index]
}

#[test]
fn timer_duration_parser_accepts_only_whole_values() {
    let parser = between(TIMER_JS, "function parseWholeNumber(value)", "function log(");
    assert!(parser.contains("Number.isSafeInteger"), "numeric values must be safe integers");
    assert!(parser.contains("/^[0-9]+$/"), "strings must be decimal digits only");
    assert!(parser.contains("value.trim()"), "outer whitespace is ignored before strict parsing");

    let apply = between(TIMER_JS, "function applyDuration(seconds", "function hasActiveSession()");
    assert!(apply.contains("var value = parseWholeNumber(seconds);"), "applyDuration must use the strict parser");
    assert!(!apply.contains("parseInt(seconds"), "applyDuration must not partially parse input");

    let custom = between(TIMER_JS, "function readCustomDurationInput()", "function findRoutine(id)");
    assert!(custom.contains("parseWholeNumber(minutesEl.value)"), "minutes must use the strict parser");
    assert!(custom.contains("parseWholeNumber(secondsEl.value)"), "seconds must use the strict parser");
    assert!(custom.contains("seconds > 59"), "seconds must be bounded");
    assert!(custom.contains("value > MAX_CUSTOM_SECONDS"), "total duration cap must be preserved");
    assert!(!custom.contains("parseInt"), "custom input must not silently read an integer prefix");

    let api = between(TIMER_JS, "setCustomDuration: function (minutes, seconds, label)", "saveRoutine: saveRoutine");
    assert!(api.contains("parseWholeNumber(minutes)"), "handler minutes must use the strict parser");
    assert!(api.contains("parseWholeNumber(seconds)"), "handler seconds must use the strict parser");
    assert!(!api.contains("parseInt"), "handler must not silently read an integer prefix");

    let routines = between(TIMER_JS, "function loadRoutines()", "function saveRoutines(next)");
    assert!(routines.contains("parseWholeNumber(item.totalSeconds)"), "saved routines must use the strict parser");
}

#[test]
fn timer_custom_form_supports_keyboard_submission_and_accessible_errors() {
    assert!(TIMER_HTML.contains("id=\"timerCustomForm\""));
    assert!(TIMER_HTML.contains("id=\"timerCustomForm\" novalidate"));
    assert!(TIMER_HTML.contains("id=\"timerCustomError\" role=\"alert\" aria-live=\"assertive\""));
    assert!(TIMER_HTML.contains("aria-describedby=\"timerCustomError\""));
    assert!(TIMER_HTML.contains("id=\"timerCustomApply\""));
    assert!(TIMER_HTML.contains("id=\"timerRoutineSave\""));

    assert!(TIMER_JS.contains("customForm.addEventListener(\"submit\""), "form submission must be handled");
    assert!(TIMER_JS.contains("event.key !== \"Enter\""), "Enter must submit the custom duration");
    assert!(TIMER_JS.contains("field.setAttribute(\"aria-invalid\", \"true\")"), "invalid fields must be marked");
    assert!(TIMER_JS.contains("customErrorStatus(durationErrorText(state), state.invalid)"), "errors must be shown");
}

#[test]
fn timer_separates_invalid_input_from_active_session_confirmation() {
    let apply_custom = between(TIMER_JS, "function applyCustomFromInputs()", "function findRoutine(id)");
    let invalid_index = apply_custom.find("if (!state.ok)").expect("validation branch");
    let confirm_index = apply_custom.find("requestCustomDuration(").expect("confirmation boundary");
    assert!(invalid_index < confirm_index, "invalid input must fail before requesting a session switch");
    assert!(apply_custom.contains("customErrorStatus(durationErrorText(state), state.invalid)"));

    let request = between(TIMER_JS, "function requestCustomDuration(seconds", "function updateDisplay()");
    assert!(request.contains("parseWholeNumber(seconds)"), "confirmation path must validate first");
    assert!(request.contains("requestAlternative("), "custom durations share the active-session gate");
    assert!(request.contains("kind: \"duration\""), "custom duration request carries its kind");
    let set_mode = between(TIMER_JS, "function setMode(min)", "function requestCustomDuration(");
    assert!(set_mode.contains("requestAlternative("), "fixed modes share the active-session gate");

    let alternative = between(TIMER_JS, "function requestAlternative(request)", "function keepSession()");
    assert!(alternative.contains("if (!hasActiveSession()) return applyRequest(request);"), "inactive sessions apply directly");
    assert!(alternative.contains("pendingRequest = request"), "pending request must be remembered");
    assert!(alternative.contains("updateModePrompt();"), "confirmation prompt must be shown");

    let apply_request = between(TIMER_JS, "function applyRequest(request)", "function requestAlternative(request)");
    assert!(apply_request.contains("clearModePrompt();"));
    assert!(apply_request.contains("applyDuration(request.seconds, request.label, request.routineId, request.type)"));

    let switch_handler = between(TIMER_JS, "var switchBtn = document.getElementById(\"timerModeSwitch\")", "document.addEventListener(\"keydown\"");
    assert!(switch_handler.contains("if (!pendingRequest) return;"));
    assert!(switch_handler.contains("applyRequest(pendingRequest);"));

    let keep_handler = between(TIMER_JS, "var keepBtn = document.getElementById(\"timerModeKeep\")", "var switchBtn =");
    assert!(keep_handler.contains("keepSession"));

    assert!(TIMER_JS.contains("timer-custom-invalid-duration"), "localized whole-number explanation is used");
    assert!(TIMER_JS.contains("timer-routine-invalid-duration"), "existing range explanation is preserved");

    let save_routine = between(TIMER_JS, "function saveRoutine()", "function deleteRoutine(id)");
    assert!(save_routine.contains("readCustomDurationInput()"), "routine save must validate whole values");
    assert!(save_routine.contains("var seconds = duration.seconds;"));
    assert!(save_routine.contains("totalSeconds: seconds") && save_routine.contains("next[index].id"));
    assert!(save_routine.contains("if (!saveRoutines(next)) return false;") && !save_routine.contains("requestCustomDuration("),
        "saving persists the validated duration without switching the active timer (#4493)");
    let use_routine = between(TIMER_JS, "function useRoutine(id)", "function saveRoutine()");
    assert!(use_routine.contains("requestCustomDuration(routine.totalSeconds, routine.name, routine.id, \"routine\")"), "loaded routine reuses the validated duration");
}

#[test]
fn timer_duration_error_is_localized_in_every_catalog() {
    let base = root().join("botlib/locales");
    for locale in LOCALES {
        let path = base.join(locale).join("apps.ftl");
        let catalog = fs::read_to_string(&path).expect("locale catalog");
        let key_line = catalog
            .lines()
            .find(|line| line.starts_with("timer-custom-invalid-duration ="))
            .unwrap_or_else(|| panic!("{locale} missing timer-custom-invalid-duration"));
        let value = key_line
            .split_once('=')
            .map(|(_, value)| value.trim())
            .unwrap_or("");
        assert!(!value.is_empty(), "{locale} has an empty duration error");
        assert!(
            catalog.lines().any(|line| line.starts_with("timer-routine-invalid-duration =")),
            "{locale} missing existing routine duration error"
        );
    }
}
