use super::support::{read, require_text, suite};
use serde_json::{json, Value};

const FIDELITY_ORDER: &[&str] = &[
    "SUBDAY_LAG",
    "SUBDAY_DURATION",
    "DURATION_UNIT",
    "TIME_OF_DAY",
    "PROJECT_START_TIME",
    "CALENDAR",
    "RESOURCE_CALENDAR",
    "UNSUPPORTED_XML",
];

fn warning_rank(code: &str) -> usize {
    for (index, prefix) in FIDELITY_ORDER.iter().enumerate() {
        if code.starts_with(prefix) {
            return index;
        }
    }
    FIDELITY_ORDER.len()
}

fn project_import_warnings(result: &Value) -> Vec<Value> {
    let mut warnings: Vec<Value> = result
        .get("warnings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    warnings.sort_by_key(|warning| {
        let code = warning
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("");
        warning_rank(code)
    });
    warnings
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|v| v != 0.0).unwrap_or(false),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Object(_) => "[object Object]".to_string(),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                if matches!(item, Value::Null) {
                    String::new()
                } else {
                    js_string(item)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
    }
}

fn warning_line(warning: &Value) -> String {
    if let Some(object) = warning.as_object() {
        if let Some(message) = object.get("message") {
            if js_truthy(message) {
                return js_string(message);
            }
        }
        return "[object Object]".to_string();
    }
    if warning.is_null() {
        String::new()
    } else {
        js_string(warning)
    }
}

fn project_import_warning_text(result: &Value) -> String {
    project_import_warnings(result)
        .iter()
        .map(warning_line)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn fixtures() -> (Value, Value, Value) {
    let sub_day = json!({
        "code": "SUBDAY_LAG_KEPT",
        "message": "1 dependency lag(s) are fractional working days (for example 0.5 day). The exact lag is kept and exported; day-based lag fields show the whole-day value."
    });
    let calendar = json!({
        "code": "CALENDAR_OTHER_IGNORED",
        "message": "1 additional calendar(s) are not stored (Six hour). Only the project calendar's working week and hours per day are kept."
    });
    let unsupported = json!({
        "code": "UNSUPPORTED_XML_IGNORED",
        "message": "These XML constructs are not represented and were ignored: Baseline. Everything else in the file was imported; review the plan before relying on it."
    });
    (sub_day, calendar, unsupported)
}

#[test]
fn warning_presentation_discloses_fidelity_warnings_in_order() {
    let (sub_day, calendar, unsupported) = fixtures();
    let text = project_import_warning_text(&json!({
        "warnings": [unsupported, calendar, sub_day]
    }));
    assert!(text.contains("0.5 day"), "exact fractional lag shown");
    assert!(text.contains("Six hour"), "ignored calendar named");
    assert!(text.contains("Baseline"), "unsupported XML named");

    let ordered = project_import_warnings(&json!({
        "warnings": [unsupported, calendar, sub_day]
    }));
    let codes: Vec<String> = ordered
        .iter()
        .map(|warning| warning["code"].as_str().unwrap_or("").to_string())
        .collect();
    assert_eq!(
        codes,
        vec![
            "SUBDAY_LAG_KEPT",
            "CALENDAR_OTHER_IGNORED",
            "UNSUPPORTED_XML_IGNORED"
        ],
        "schedule fidelity warnings come before generic ones"
    );
}

#[test]
fn unknown_and_messageless_warnings_are_never_dropped() {
    let (sub_day, _calendar, _unsupported) = fixtures();
    let unknown = json!({"code": "SOMETHING_NEW", "message": "A new conversion happened."});
    let text = project_import_warning_text(&json!({
        "warnings": [unknown, sub_day]
    }));
    assert!(text.contains("A new conversion happened."));
    let ordered = project_import_warnings(&json!({
        "warnings": [unknown, sub_day]
    }));
    assert_eq!(ordered[0]["code"], json!("SUBDAY_LAG_KEPT"));
    assert_eq!(ordered[1]["code"], json!("SOMETHING_NEW"));

    let messageless = project_import_warning_text(&json!({
        "warnings": ["calendar conversion", {"code": "SUBDAY_LAG_KEPT"}]
    }));
    assert!(messageless.contains("calendar conversion"));
    assert!(messageless.contains("[object Object]"));

    assert_eq!(
        project_import_warning_text(&json!({"warnings": []})),
        "",
        "no warnings produces empty disclosure"
    );
    assert_eq!(project_import_warning_text(&Value::Null), "");
    assert_eq!(project_import_warning_text(&json!({"warnings": [null, ""]})), "");
}

#[test]
fn project_import_presentation_source_exposes_warning_helpers() {
    let source = suite("project/project-import.js");
    require_text(&source, "var projectImportFidelityOrder = [", "fidelity order table");
    require_text(&source, "function projectImportWarningRank(code) {", "warning rank helper");
    require_text(&source, "function projectImportWarnings(result) {", "warning sort helper");
    require_text(&source, "function projectImportWarningText(result) {", "warning text helper");
    require_text(&source, "warning && warning.message", "warning message fallback");
}

#[test]
fn importer_exporter_and_fixture_pin_xml_fidelity_contract() {
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_xml.rs");
    let import_types = read("botserver/crates/botproject/src/import/mod.rs");
    let fidelity = read("botserver/crates/botproject/src/import/import_xml_fidelity.rs");
    let calendar = read("botserver/crates/botproject/src/import/ms_project_calendar.rs");
    let exporter = read("botserver/crates/botproject/src/export.rs");
    let types = read("botserver/crates/botproject/src/types.rs");
    let parser = read("botserver/crates/botproject/src/import/parse_ms_date.rs");
    let fixture = read("botserver/crates/botproject/src/import/import_xml_fidelity_tests.rs");

    assert!(import_types.contains("HoursPerDay"));
    assert!(import_types.contains("CalendarUID"));
    assert!(import_types.contains("calendars"));
    assert!(calendar.contains("DayType"));
    assert!(calendar.contains("DayWorking"));
    assert!(calendar.contains("Exceptions"));

    assert!(importer.contains("hours_per_day"));
    assert!(!importer.contains("/ 4800"));
    assert!(!exporter.contains("saturating_mul(4800)"));
    assert!(exporter.contains("lag_working_ticks"));

    assert!(importer.contains("duration_working_minutes"));
    assert!(types.contains("duration_working_minutes"));
    assert!(parser.contains("parse_ms_duration_minutes"));
    assert!(exporter.contains("ms_duration_minutes"));

    assert!(exporter.contains("<MinutesPerDay>"));
    assert!(exporter.contains("<CalendarUID>"));
    assert!(exporter.contains("<WeekDays>"));
    assert!(exporter.contains("source_calendar_name"));

    for code in [
        "SUBDAY_LAG_KEPT",
        "SUBDAY_DURATION_KEPT",
        "DURATION_UNIT_NOT_PARSED",
        "TIMEZONE_OFFSET_DROPPED",
        "CALENDAR_EXCEPTIONS_IGNORED",
        "CALENDAR_PARTIAL_WEEK",
        "CALENDAR_HOURS_MISMATCH",
        "UNSUPPORTED_XML_IGNORED",
    ] {
        assert!(fidelity.contains(code), "missing warning code {code}");
    }
    for removed in [
        "TASK_TIME_OF_DAY_DROPPED",
        "PROJECT_START_TIME_DROPPED",
        "CALENDAR_OTHER_IGNORED",
        "RESOURCE_CALENDAR_IGNORED",
    ] {
        assert!(
            !fidelity.contains(removed),
            "obsolete warning code {removed} must not return after calendar/time preservation"
        );
    }
    assert!(importer.contains("project_start_datetime"), "project start time is preserved");
    assert!(importer.contains("start_datetime"), "task start time is preserved");
    assert!(importer.contains("working_windows"), "calendar working windows are preserved");

    assert!(fixture.contains("<MinutesPerDay>360</MinutesPerDay>"));
    assert!(fixture.contains("<LinkLag>1800</LinkLag>"));
    assert!(fixture.contains("<Duration>PT4H</Duration>"));
    assert!(fixture.contains("<Duration>PT0H0M0S</Duration>"));
    assert!(fixture.contains("2026-09-01T09:30:00"));
    assert!(fixture.contains("<Name>Half-day holiday</Name>"));
}
