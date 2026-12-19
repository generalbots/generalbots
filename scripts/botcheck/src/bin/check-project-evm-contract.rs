//! #4279 — static regression contract for earned value, time-phased cost
//! reporting, reproducible snapshots and permission-checked measure
//! publication to Goals.

use std::fs;
use std::process::ExitCode;

const TRACKING: &str = "botserver/crates/botproject/src/tracking.rs";
const REPORTING: &str = "botserver/crates/botproject/src/reporting.rs";
const HANDLERS: &str = "botserver/crates/botproject/src/handlers/tracking.rs";
const ROUTES: &str = "botserver/crates/botproject/src/lib.rs";
const TYPES: &str = "botserver/crates/botproject/src/types.rs";
const TESTS: &str = "botserver/crates/botproject/src/tracking_tests.rs";
const EXPORT: &str = "botserver/crates/botproject/src/handlers/export_project.rs";
const UI: &str = "botui/ui/suite/project/project-tracking-ui.js";
const CSS: &str = "botui/ui/suite/project/project-engineering.css";

fn require_all(problems: &mut Vec<String>, file: &str, text: &str, needles: &[&str]) {
    for &needle in needles {
        if !text.contains(needle) {
            problems.push(format!("{file}: expected to find {needle:?}"));
        }
    }
}

fn check(mut read: impl FnMut(&str) -> Option<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut require_file = |file: &str, needles: &[&str], problems: &mut Vec<String>| {
        let text = read(file).unwrap_or_default();
        if text.is_empty() {
            problems.push(format!("{file}: file is missing or unreadable"));
            return;
        }
        require_all(problems, file, &text, needles);
    };

    require_file(
        TRACKING,
        &[
            "calculate_earned_value",
            "constant_cpi",
            "currency_compatible",
            "missing_inputs",
            "overtime_hours",
            "project_revision",
            "reporting_date",
            "compute_task_actuals",
            "merge_work_intervals",
            "calculate indices from",
        ],
        &mut problems,
    );
    require_file(
        REPORTING,
        &[
            "ReportingSnapshot",
            "PublishedPerformanceMeasure",
            "build_reporting_snapshot",
            "export_reporting_snapshot_json",
            "publish_performance_measures",
            "PERFORMANCE_MEASURES",
            "reporting_publications",
            "goal_key_result_id",
            "project_revision",
            "reporting_date",
        ],
        &mut problems,
    );
    require_file(
        HANDLERS,
        &[
            "can_view_cost",
            "get_earned_value_snapshot",
            "publish_earned_value_measures",
            "list_reporting_publications",
            "can_write_project",
            "publish_performance_measures",
            "goal_key_result_id",
        ],
        &mut problems,
    );
    require_file(
        ROUTES,
        &[
            "/projects/:project_id/earned-value/snapshot",
            "/api/projects/:project_id/earned-value/snapshot",
            "/projects/:project_id/earned-value/publish",
            "/api/projects/:project_id/earned-value/publish",
            "/projects/:project_id/earned-value/publications",
            "/api/projects/:project_id/earned-value/publications",
        ],
        &mut problems,
    );
    require_file(
        TYPES,
        &["reporting_publications", "PublishedPerformanceMeasure"],
        &mut problems,
    );
    require_file(
        EXPORT,
        &[
            "earned-value-snapshot",
            "build_reporting_snapshot",
            "export_reporting_snapshot_json",
            "may_view_cost",
        ],
        &mut problems,
    );
    require_file(
        UI,
        &[
            "exportEarnedValueSnapshot",
            "publishSelectedMeasures",
            "loadReportingPublications",
            "/earned-value/snapshot",
            "/earned-value/publish",
            "/earned-value/publications",
            "project-evc-missing-inputs",
            "project-evc-export-snapshot",
            "project-evc-publish-goals",
        ],
        &mut problems,
    );
    require_file(
        CSS,
        &[".project-evc-actions", ".project-evc-measures", ".project-evc-measure"],
        &mut problems,
    );
    require_file(
        TESTS,
        &[
            "reference_earned_value_case_matches_the_review_numbers",
            "missing_baseline_and_zero_denominators_explain_themselves",
            "missing_rates_are_distinct_from_a_valid_zero_rate",
            "overtime_splits_standard_and_overtime_hours_and_accrues_fixed_cost_once",
            "uneven_shift_actuals_are_kept_by_date_and_cumulative_actual_matches_total",
            "differing_currency_flags_missing_inputs_instead_of_mixing_amounts",
            "snapshots_are_reproducible_and_published_measures_survive_baseline_changes",
            "120_000.0",
            "72_000.0",
            "-20_000.0",
            "0.8333",
        ],
        &mut problems,
    );
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        require_file(
            &format!("botlib/locales/{locale}/ui-apps-runtime.ftl"),
            &[
                "project-evc-legend = Planned value / earned value / actual cost",
                "project-evc-revision =",
                "project-evc-export-snapshot =",
                "project-evc-publish-goals =",
                "project-evc-published-title =",
                "project-evc-missing-inputs =",
                "project-evc-work-intervals =",
                "project-evc-published-baseline =",
            ],
            &mut problems,
        );
    }
    problems
}

fn main() -> ExitCode {
    let problems = check(|file| {
        fs::read(file)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    });
    if problems.is_empty() {
        println!("Project earned-value contract: ok (#4279 report, snapshot, Goals publication)");
        ExitCode::SUCCESS
    } else {
        eprintln!("Project earned-value contract: FAIL");
        for problem in problems {
            eprintln!("  - {problem}");
        }
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_reports_missing_files_and_needles() {
        let problems = check(|file| match file {
            TRACKING => Some("calculate_earned_value constant_cpi currency_compatible".to_string()),
            _ => None,
        });
        assert!(problems.len() > 1);
        assert!(problems
            .iter()
            .any(|problem| problem.contains("reporting.rs")));
    }
}
