//! #3735 — CSV import regressions.
//!
//! Two defects share one fixture style: a quoted name used to be split on its
//! comma (or newline), and the `progress` column written by the exporter used
//! to be ignored and replaced with 0.
use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};
use crate::TaskStatus;

fn options() -> ImportOptions {
    ImportOptions {
        format: ImportFormat::Csv,
        ..ImportOptions::default()
    }
}

fn import(content: &str) -> ImportResult {
    ProjectImportService::new()
        .import(content.as_bytes(), options())
        .expect("the CSV importer must accept this fixture")
}

#[test]
fn a_quoted_name_keeps_its_comma_and_its_progress() {
    let result = import(
        "name,start,end,duration,progress\n\"Plan, phase 1\",2026-09-01,2026-09-03,2,40\n",
    );

    assert_eq!(result.tasks.len(), 1);
    assert_eq!(result.tasks[0].name, "Plan, phase 1");
    assert_eq!(result.tasks[0].start_date, chrono::NaiveDate::from_ymd_opt(2026, 9, 1).expect("date"));
    assert_eq!(result.tasks[0].duration_days, 2);
    assert_eq!(result.tasks[0].percent_complete, 40);
    assert_eq!(result.tasks[0].status, TaskStatus::InProgress);
}

#[test]
fn a_quoted_newline_stays_inside_one_task() {
    let result = import(
        "name,start,end,duration,progress\n\"Design\nreview\",2026-09-01,2026-09-02,2,50\nBuild,2026-09-03,2026-09-04,2,0\n",
    );

    assert_eq!(result.tasks.len(), 2);
    assert_eq!(result.tasks[0].name, "Design\nreview");
    assert_eq!(result.tasks[0].percent_complete, 50);
    assert_eq!(result.tasks[1].name, "Build");
    assert_eq!(result.tasks[1].status, TaskStatus::NotStarted);
}

#[test]
fn escaped_quotes_are_unescaped_in_the_task_name() {
    let result = import("name,progress\n\"Say \"\"hi\"\", now\",25\n");

    assert_eq!(result.tasks.len(), 1);
    assert_eq!(result.tasks[0].name, "Say \"hi\", now");
    assert_eq!(result.tasks[0].percent_complete, 25);
}

#[test]
fn percent_values_are_clamped_and_bad_values_fall_back_to_zero() {
    let result = import(
        "name,progress\nZero,0\nDone,100\nMost,75%\nOver,120\nUnder,-5\nUnknown,not-a-number\n",
    );

    let percent: Vec<u8> = result.tasks.iter().map(|task| task.percent_complete).collect();
    assert_eq!(percent, vec![0, 100, 75, 100, 0, 0]);
    assert_eq!(result.tasks[0].status, TaskStatus::NotStarted);
    assert_eq!(result.tasks[1].status, TaskStatus::Completed);
    assert_eq!(result.tasks[2].status, TaskStatus::InProgress);
}

#[test]
fn header_aliases_and_repeated_spaces_are_resolved() {
    let result = import(
        "Task,Start Date,Finish,Percent Complete\nBuild,2026-09-01,2026-09-02,55\n,2026-09-01,2026-09-02,10\n",
    );

    assert_eq!(result.tasks.len(), 1);
    assert_eq!(result.tasks[0].name, "Build");
    assert_eq!(result.tasks[0].percent_complete, 55);
    assert_eq!(result.stats.tasks_imported, 1);
    assert_eq!(result.stats.tasks_skipped, 1);
}

#[test]
fn a_row_without_a_name_column_gets_a_generated_name() {
    let result = import("start,end\n2026-09-01,2026-09-02\n");

    assert_eq!(result.tasks.len(), 1);
    assert_eq!(result.tasks[0].name, "Task 1");
}

#[test]
fn crlf_line_endings_do_not_leak_into_the_last_cell() {
    let result =
        import("name,start,end,duration,progress\r\n\"Planning, kickoff\",2026-09-01,2026-09-02,2,30\r\n");

    assert_eq!(result.tasks.len(), 1);
    assert_eq!(result.tasks[0].name, "Planning, kickoff");
    assert_eq!(result.tasks[0].percent_complete, 30);
}

#[test]
fn an_empty_document_reports_the_empty_csv_warning() {
    let result = import("   \n");

    assert!(result.tasks.is_empty());
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(result.warnings[0].code, "EMPTY_CSV");
}
