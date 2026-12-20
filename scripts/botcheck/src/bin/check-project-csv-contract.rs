//! #3735: Check that project CSV imports and exports share quoted fields and progress.

use std::fs;
use std::process::ExitCode;

const IMPORTER: &str = "botserver/crates/botproject/src/import/import_csv.rs";
const IMPORT_MOD: &str = "botserver/crates/botproject/src/import/mod.rs";
const EXPORTER: &str = "botserver/crates/botproject/src/export.rs";
const MANIFEST: &str = "botserver/crates/botproject/Cargo.toml";
const TESTS: &str = "botserver/crates/botproject/src/import/import_csv_tests.rs";

fn require_all(problems: &mut Vec<String>, file: &str, text: &str, needles: &[&str]) {
    for &needle in needles {
        if !text.contains(needle) {
            problems.push(format!("{file}: expected to find {needle:?}"));
        }
    }
}

fn check_contract(mut read: impl FnMut(&str) -> Option<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut read_source = |file: &str, problems: &mut Vec<String>| {
        read(file).unwrap_or_else(|| {
            problems.push(format!("{file}: file is missing or unreadable"));
            String::new()
        })
    };

    let import_source = read_source(IMPORTER, &mut problems);
    let import_mod_source = read_source(IMPORT_MOD, &mut problems);
    let export_source = read_source(EXPORTER, &mut problems);
    let manifest_source = read_source(MANIFEST, &mut problems);

    require_all(
        &mut problems,
        IMPORTER,
        &import_source,
        &["csv::ReaderBuilder", "\"progress\"", "\"percent_complete\""],
    );
    if import_source.contains("split(',')") || import_source.contains(".lines()") {
        problems.push(format!(
            "{IMPORTER}: must not split rows on commas or line endings by hand"
        ));
    }

    require_all(
        &mut problems,
        IMPORT_MOD,
        &import_mod_source,
        &["mod import_csv;"],
    );
    if !manifest_source.contains("csv = { workspace = true }") {
        problems.push(format!(
            "{MANIFEST}: the botproject crate must depend on the workspace csv crate"
        ));
    }

    require_all(
        &mut problems,
        EXPORTER,
        &export_source,
        &["name,start,end,duration,progress", "task.percent_complete"],
    );
    if !export_source.contains("fn export_csv") {
        problems.push(format!("{EXPORTER}: export_csv is missing"));
    }

    let test_source = read_source(TESTS, &mut problems);
    require_all(
        &mut problems,
        TESTS,
        &test_source,
        &["quoted_newline", "percent_values", "escaped_quotes"],
    );
    problems
}

// #4278 / #4279 / #4281 — static contract for approved baselines, status-date
// actuals, earned value, handover report and the keyboard-editable task sheet.
fn check_engineering_contract(mut read: impl FnMut(&str) -> Option<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut require = |file: &str, needles: &[&str]| {
        let text = read(file).unwrap_or_default();
        if text.is_empty() {
            problems.push(format!("{file}: file is missing or unreadable"));
            return;
        }
        for needle in needles {
            if !text.contains(needle) {
                problems.push(format!("{file}: expected to find {needle:?}"));
            }
        }
    };
    require(
        "botserver/crates/botproject/src/tracking.rs",
        &[
            "capture_baseline_revision",
            "BaselineCapture",
            "apply_task_tracking",
            "reschedule_remaining_work",
            "calculate_variance",
            "calculate_earned_value",
            "constant_cpi",
            "overdue_milestone",
            "original_task_count",
            "baseline_slot_name",
            "signed_working_delta",
            "task_forecast_work_hours",
            "remaining_work_hours",
            "An actual finish requires an actual start date.",
            "A 100% complete task cannot carry remaining duration",
            "calculate indices from",
        ],
    );
    require(
        "botserver/crates/botproject/src/handlers/export_project.rs",
        &[
            "acknowledge_loss",
            "affected_rows",
            "remaining_work_hours",
            "physical_percent_complete",
            "required_decision",
        ],
    );
    require(
        "botserver/crates/botproject/src/types.rs",
        &[
            "ProjectBaselineSlot",
            "BaselineRevision",
            "BaselineApproval",
            "status_date",
            "actual_start",
            "actual_finish",
            "remaining_work_hours",
            "physical_percent_complete",
            "percent_work_complete",
            "DailyActualWork",
            "TimePhasedValue",
        ],
    );
    require(
        "botserver/crates/botproject/src/export.rs",
        &[
            "export_handover_report",
            "BaselineSlots",
            "<ActualStart>",
            "<ActualFinish>",
            "<Actuals>",
            "<Baseline>",
            "original task count",
        ],
    );
    require(
        "botserver/crates/botproject/src/import/import_ms_project_xml.rs",
        &[
            "baseline_slots",
            "status_date",
            "actual_start",
            "actual_work",
            "BaselineRevision",
        ],
    );
    require(
        "botserver/crates/botproject/src/import/import_xml_fidelity.rs",
        &["UNSUPPORTED_ELEMENTS"],
    );
    require(
        "botui/ui/suite/project/project-task-sheet.js",
        &[
            "project-sheet-cell",
            "data-sheet-toggle",
            "selectedTask",
            "visibleTasks",
        ],
    );
    require(
        "botui/ui/suite/project/project-task-sheet-edit.js",
        &[
            "parsePredecessorExpression",
            "lag_working_ticks",
            "handlePaste",
            "nudgeTask",
            "undo",
            "redo",
            "linkTasks",
            "indentTask",
            "project-predecessor-cycle",
        ],
    );
    require(
        "botui/ui/suite/project/project-tracking-ui.js",
        &[
            "renderVariance",
            "renderEarnedValue",
            "openBaselineDialog",
            "openRescheduleDialog",
            "exportHandover",
            "applyPreset",
            "resetToDefault",
            "/status-date",
            "/baselines",
            "/reschedule-remaining",
            "/earned-value",
        ],
    );
    require(
        "botui/ui/suite/project/project.html",
        &[
            "project-preset-select",
            "project-cmd-insert",
            "project-cmd-indent",
            "project-cmd-outdent",
            "project-cmd-link",
            "project-cmd-unlink",
            "project-cmd-undo",
            "project-cmd-redo",
            "project-col-wbs",
            "project-col-predecessors",
            "project-col-resources",
            "project-col-mode",
            "project-tracking-toolbar",
            "variance-view",
            "earned-value-view",
            "project-record-actuals-btn",
            "project-task-sheet.js",
            "project-tracking-ui.js",
            "project-tracking-actuals.js",
            "project-engineering.css",
        ],
    );
    require(
        "botui/ui/suite/project/project-tracking-actuals.js",
        &[
            "open",
            "revisionComparison",
            "/tracking",
            "remaining_duration_days",
            "remaining_work_hours",
            "physical_percent_complete",
            "percent_work_complete",
            "actual_work",
            "actual_start",
            "actual_finish",
            "status_date",
        ],
    );
    require(
        "botui/ui/suite/project/project-import.js",
        &[
            "acknowledge_loss=true",
            "project-export-csv-loss",
            "project-export-csv-ack",
        ],
    );
    require(
        "botui/ui/suite/project/project-gantt.js",
        &[
            "ganttBaselineMap",
            "gantt-baseline-bar",
            "gantt-progress-line",
            "tabindex=\"0\"",
            "data-gantt-sync",
        ],
    );
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        require(
            &format!("botlib/locales/{locale}/ui-apps-runtime.ftl"),
            &[
                "project-preset-tracking =",
                "project-save-baseline =",
                "project-evc-spi =",
                "project-cmd-indent =",
                "project-baseline-slot =",
                "project-record-actuals =",
                "project-baseline-compare-title =",
                "project-export-csv-loss =",
                "project-total-forecast-work =",
            ],
        );
    }
    problems
}

fn main() -> ExitCode {
    let problems = check_contract(|file| {
        fs::read(file)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    });
    let mut engineering = check_engineering_contract(|file| {
        fs::read(file)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    });
    let mut all = problems;
    all.append(&mut engineering);
    if all.is_empty() {
        println!("Project contract: ok (CSV quoted fields + baselines/actuals/earned value/task sheet)");
        ExitCode::SUCCESS
    } else {
        eprintln!("Project contract: FAIL");
        for problem in all {
            eprintln!("  - {problem}");
        }
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(file: &str) -> Option<String> {
        let text = match file {
            IMPORTER => r#"csv::ReaderBuilder "progress" "percent_complete""#,
            IMPORT_MOD => "mod import_csv;",
            EXPORTER => "fn export_csv name,start,end,duration,progress task.percent_complete",
            MANIFEST => "csv = { workspace = true }",
            TESTS => "quoted_newline percent_values escaped_quotes",
            _ => return None,
        };
        Some(text.to_owned())
    }

    #[test]
    fn test_contract_accepts_csv_reader_and_progress_round_trip() {
        assert!(check_contract(source).is_empty());
    }

    #[test]
    fn test_contract_rejects_manual_splitting_and_dropped_progress() {
        let problems = check_contract(|file| match file {
            IMPORTER => Some(format!("{} .lines()", source(file)?)),
            EXPORTER => Some("fn export_csv name,start,end,duration".to_owned()),
            _ => source(file),
        });
        assert_eq!(
            problems,
            [
                format!("{IMPORTER}: must not split rows on commas or line endings by hand"),
                format!("{EXPORTER}: expected to find \"name,start,end,duration,progress\""),
                format!("{EXPORTER}: expected to find \"task.percent_complete\""),
            ]
        );
    }
}
