use super::support::{matches, read};
use serde_json::Value;

const TASK_A: &str = "37450000-0000-4000-8000-000000000001";
const TASK_B: &str = "37450000-0000-4000-8000-000000000002";
const FIXTURE_PATH: &str = "botui/ui/suite/tests/fixtures/project/analysis_3745.json";

fn fixture() -> Value {
    let text = read(FIXTURE_PATH);
    serde_json::from_str(&text).unwrap_or_else(|error| { assert!(false, "fixture JSON: {error}"); loop {} })
}

fn sorted_keys(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    keys
}

fn by_task<'a>(fixture: &'a Value, id: &str) -> &'a Value {
    fixture
        .get("float_analysis")
        .and_then(|value| value.as_array())
        .and_then(|rows| {
            rows.iter()
                .find(|row| row.get("task_id").and_then(|value| value.as_str()) == Some(id))
        })
        .unwrap_or_else(|| { assert!(false, "missing float entry {id}"); loop {} })
}

fn str_field<'a>(value: &'a Value, field: &str) -> &'a str {
    value
        .get(field)
        .and_then(|value| value.as_str())
        .unwrap_or_else(|| { assert!(false, "missing string field {field}"); loop {} })
}

fn int_field(value: &Value, field: &str) -> i64 {
    value
        .get(field)
        .and_then(|value| value.as_i64())
        .unwrap_or_else(|| { assert!(false, "missing integer field {field}"); loop {} })
}

fn day_number(date: &str) -> i64 {
    let mut parts = date.split('-');
    let year: i64 = parts
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| { assert!(false, "bad year in {date}"); loop {} });
    let month: i64 = parts
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| { assert!(false, "bad month in {date}"); loop {} });
    let day: i64 = parts
        .next()
        .and_then(|part| part.parse().ok())
        .unwrap_or_else(|| { assert!(false, "bad day in {date}"); loop {} });
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

#[test]
fn api_fixture_has_critical_path_analysis_shape() {
    let fixture = fixture();
    assert_eq!(
        sorted_keys(&fixture),
        vec![
            "calculated_at",
            "critical_path_tasks",
            "float_analysis",
            "project_id",
            "total_duration_days"
        ]
    );
    assert_eq!(str_field(&fixture, "project_id"), "37450000-0000-4000-8000-000000000000");
    assert_eq!(int_field(&fixture, "total_duration_days"), 7);
    let critical = fixture
        .get("critical_path_tasks")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    let ids: Vec<&str> = critical
        .iter()
        .filter_map(|value| value.as_str())
        .collect();
    assert_eq!(ids, vec![TASK_A, TASK_B]);
}

#[test]
fn every_task_float_row_carries_client_fields() {
    let fixture = fixture();
    let expected = vec![
        "early_finish",
        "early_start",
        "free_float_days",
        "is_critical",
        "late_finish",
        "late_start",
        "task_id",
        "task_name",
        "total_float_days",
    ];
    let rows = fixture
        .get("float_analysis")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(!rows.is_empty());
    for item in rows {
        assert_eq!(sorted_keys(&item), expected, "{}", str_field(&item, "task_id"));
    }
}

#[test]
fn typed_links_totals_late_dates_and_float_match_contract() {
    let fixture = fixture();
    let a = by_task(&fixture, TASK_A);
    let b = by_task(&fixture, TASK_B);
    assert_eq!(str_field(a, "early_start"), "2026-01-01");
    assert_eq!(str_field(a, "early_finish"), "2026-01-03");
    assert_eq!(str_field(b, "early_start"), "2026-01-06");
    assert_eq!(str_field(b, "early_finish"), "2026-01-07");

    let rows = fixture
        .get("float_analysis")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    let mut starts: Vec<String> = rows
        .iter()
        .map(|item| str_field(item, "early_start").to_string())
        .collect();
    let mut finishes: Vec<String> = rows
        .iter()
        .map(|item| str_field(item, "early_finish").to_string())
        .collect();
    starts.sort();
    finishes.sort();
    let elapsed = day_number(finishes.last().map(String::as_str).unwrap_or(""))
        - day_number(starts.first().map(String::as_str).unwrap_or(""))
        + 1;
    assert_eq!(int_field(&fixture, "total_duration_days"), elapsed);
    assert_ne!(int_field(&fixture, "total_duration_days"), 3 + 2);

    assert_eq!(str_field(a, "late_finish"), "2026-01-03");
    assert_ne!(str_field(a, "late_finish"), str_field(b, "late_finish"));
    assert_eq!(str_field(a, "late_start"), "2026-01-01");
    assert_eq!(str_field(b, "late_start"), "2026-01-06");
    assert_eq!(str_field(b, "late_finish"), "2026-01-07");

    for item in &rows {
        let task_id = str_field(item, "task_id");
        for field in ["total_float_days", "free_float_days"] {
            let raw = item
                .get(field)
                .unwrap_or_else(|| { assert!(false, "{task_id} missing {field}"); loop {} });
            assert!(raw.is_i64() || raw.is_u64(), "{task_id} {field} integer");
        }
        let total = int_field(item, "total_float_days");
        let free = int_field(item, "free_float_days");
        assert!(total >= 0, "{task_id} total float");
        assert!(free >= 0, "{task_id} free float");
        assert!(free <= total, "{task_id} free <= total");
    }
    assert_eq!(int_field(a, "total_float_days"), 0);
    assert_eq!(int_field(b, "total_float_days"), 0);

    let flagged: Vec<String> = rows
        .iter()
        .filter(|item| item.get("is_critical").and_then(|value| value.as_bool()) == Some(true))
        .map(|item| str_field(item, "task_id").to_string())
        .collect();
    let critical: Vec<String> = fixture
        .get("critical_path_tasks")
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(flagged, critical);
    for id in &flagged {
        assert_eq!(int_field(by_task(&fixture, id), "total_float_days"), 0, "{id}");
    }

    for item in &rows {
        for field in ["early_start", "early_finish", "late_start", "late_finish"] {
            let value = str_field(item, field);
            assert!(matches(value, r"^\d{4}-\d{2}-\d{2}$"), "{field} {value}");
        }
        let task_id = str_field(item, "task_id");
        assert!(str_field(item, "early_start") <= str_field(item, "early_finish"), "{task_id}");
        assert!(str_field(item, "late_start") <= str_field(item, "late_finish"), "{task_id}");
        assert!(str_field(item, "late_start") >= str_field(item, "early_start"), "{task_id}");
        assert!(str_field(item, "late_finish") >= str_field(item, "early_finish"), "{task_id}");
    }
}

#[test]
fn server_cpm_sources_cover_links_calendar_backward_pass_and_span() {
    let analysis = read("botserver/crates/botproject/src/analysis.rs");
    let schedule = read("botserver/crates/botproject/src/analysis/schedule.rs");
    let calendar = read("botserver/crates/botproject/src/analysis/schedule/calendar.rs");
    let schedule_tests = read("botserver/crates/botproject/src/analysis/schedule_tests.rs");
    let types = read("botserver/crates/botproject/src/types.rs");

    for kind in ["FinishToStart", "StartToStart", "FinishToFinish", "StartToFinish"] {
        assert!(
            schedule.contains(&format!("DependencyType::{kind}")),
            "{kind} missing from schedule.rs"
        );
    }
    assert!(schedule.contains("dependency_type"));
    assert!(schedule.contains("lag_days"));
    assert!(schedule.contains("fs_start_offset"));
    assert!(analysis.contains("build_schedule"));

    assert!(calendar.contains("struct WorkCalendar"));
    assert!(calendar.contains("working_days"));
    assert!(calendar.contains("holidays"));
    assert!(calendar.contains("is_working"));
    assert!(calendar.contains("count_working_days"));
    assert!(schedule.contains("calendar.shift"));
    assert!(types.contains("pub holidays: Vec<NaiveDate>"));

    assert!(schedule.contains("late_finish"));
    assert!(schedule.contains("late_start"));
    assert!(schedule.contains("LateDates"));
    assert!(schedule.contains("processed.iter().rev()"));
    assert!(schedule.contains("bound_finish"));

    assert!(schedule.contains("schedule.project_end - schedule.project_start"));
    assert!(schedule.contains("total_duration_days"));
    assert!(schedule.contains("saturating_add(1)"));
    assert!(analysis.contains("build_critical_path_analysis"));

    let cpm = format!("{schedule}{calendar}");
    assert!(!matches(
        &cpm,
        r"total_float_days:\s*if\s+is_critical\s*\{\s*0\s*\}\s*else\s*\{\s*5\s*\}"
    ));
    assert!(!matches(
        &cpm,
        r"free_float_days:\s*if\s+is_critical\s*\{\s*0\s*\}\s*else\s*\{\s*3\s*\}"
    ));
    assert!(!cpm.contains("project_duration"));

    let test_names = [
        "fs_chain_has_zero_float_and_elapsed_span",
        "positive_and_negative_lag_move_the_successor",
        "every_link_type_anchors_the_documented_endpoint",
        "working_calendar_skips_weekends",
        "declared_holiday_is_not_a_working_day",
        "parallel_critical_paths_both_have_zero_float",
        "side_task_reports_its_real_slack",
        "late_dates_come_from_the_backward_pass_not_project_end",
        "cycle_does_not_hang_and_is_not_critical",
        "milestone_follows_its_link_and_occupies_one_day",
        "api_fixture_matches_the_schedule_output",
    ];
    for name in test_names {
        assert!(
            schedule_tests.contains(&format!("fn {name}")),
            "{name} missing from schedule_tests.rs"
        );
    }
    assert!(schedule_tests.contains("analysis_3745.json"));
    assert!(schedule_tests.contains("build_critical_path_analysis"));
    assert_eq!(FIXTURE_PATH, "botui/ui/suite/tests/fixtures/project/analysis_3745.json");
}
