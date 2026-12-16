use super::baseline_core::*;
use super::baseline_report::*;
use super::support::{unique_temp_dir, Checker};
use serde_json::{json, Value};
use std::fs;

pub fn run() -> Checker {
    let mut c = Checker::default();
    let tests_dir = unique_temp_dir("gb-suite-baseline-report");
    fs::write(tests_dir.join("office_save_close.cjs"), "").ok();
    let parsed = Options {
        only: Some(vec!["node".to_string(), "browser".to_string()]),
        label: "x".to_string(),
        json: "/tmp/r.json".to_string(),
        timeout: 42,
        with_app_contract: true,
        require_all: true,
        keep: true,
        help: false,
    };

    // classify() separates timeouts, skips and browser launch failures.
    let node_record = Record {
        category: "node".to_string(),
        file: "a.test.js".to_string(),
        abs: tests_dir.join("a.test.js"),
        cwd: tests_dir.clone(),
        missing: false,
    };
    let browser_record = Record {
        category: "browser".to_string(),
        file: "office_save_close.cjs".to_string(),
        abs: tests_dir.join("office_save_close.cjs"),
        cwd: tests_dir.clone(),
        missing: false,
    };
    c.check(
        classify(&node_record, &StubResult { status: Some(0), ..Default::default() }) == "passed",
        "zero status is passed",
    );
    c.check(
        classify(&node_record, &StubResult { status: Some(1), ..Default::default() }) == "failed",
        "nonzero node status is failed",
    );
    c.check(
        classify(&node_record, &StubResult { status: Some(4), ..Default::default() }) == "skipped",
        "skipped exit code is classified as skipped",
    );
    c.check(
        classify(
            &node_record,
            &StubResult {
                status: Some(0),
                error_code: Some("ETIMEDOUT".to_string()),
                ..Default::default()
            },
        ) == "timeout",
        "ETIMEDOUT is a timeout even with zero status",
    );
    c.check(
        classify(
            &node_record,
            &StubResult {
                status: Some(0),
                signal: Some("SIGTERM".to_string()),
                ..Default::default()
            },
        ) == "timeout",
        "SIGTERM is a timeout",
    );
    c.check(
        classify(
            &browser_record,
            &StubResult { status: Some(EXIT_LAUNCH), ..Default::default() },
        ) == "launch-failure",
        "browser exit 2 is a launch failure",
    );
    for marker in ["LAUNCH-FAIL", "CDP_ENDPOINT_UNREACHABLE", "CDP_NOT_BROWSER"] {
        c.check(
            classify(
                &browser_record,
                &StubResult {
                    status: Some(1),
                    stderr: format!("{marker} detail"),
                    ..Default::default()
                },
            ) == "launch-failure",
            &format!("browser output containing {marker} is a launch failure"),
        );
    }
    c.check(
        classify(
            &browser_record,
            &StubResult { status: Some(1), stdout: "assertion".to_string(), ..Default::default() },
        ) == "failed",
        "browser assertion failure stays failed",
    );
    c.check(
        classify(
            &browser_record,
            &StubResult { status: Some(4), ..Default::default() },
        ) == "skipped",
        "browser skip exit code is skipped",
    );

    c.check(
        browser_no_browser("CDP_ENDPOINT_UNREACHABLE") && browser_no_browser("CDP_NOT_BROWSER"),
        "no-browser codes are recognized",
    );
    c.check(
        !browser_no_browser("CDP_ERROR"),
        "other launch codes are not no-browser codes",
    );
    let skipped = browser_blocked_entry("x.cjs", &(false, "CDP_NOT_BROWSER".to_string(), "none".to_string()));
    c.check(
        skipped == Some((
            "skipped",
            "SKIP x.cjs: no Chrome/Firefox DevTools browser (CDP_NOT_BROWSER)".to_string()
        )),
        "no-browser skip message is formatted",
    );
    let launch = browser_blocked_entry("x.cjs", &(false, "CDP_OPEN_FAILED".to_string(), "boom".to_string()));
    c.check(
        launch == Some((
            "launch-failure",
            "LAUNCH-FAIL CDP_OPEN_FAILED: boom".to_string()
        )),
        "launch failure message is formatted",
    );
    c.check(
        browser_blocked_entry("x.cjs", &(true, String::new(), String::new())).is_none(),
        "available browser produces no blocked entry",
    );

    let summary = totals(&[
        "passed",
        "passed",
        "failed",
        "launch-failure",
        "timeout",
        "skipped",
        "missing",
        "static-failure",
    ]);
    c.check(summary.passed == 2, "totals counts passed");
    c.check(summary.failed == 1, "totals counts failed");
    c.check(summary.launch_failure == 1, "totals counts launch failures");
    c.check(summary.timeout == 1, "totals counts timeouts");
    c.check(summary.missing == 1, "totals counts missing");
    c.check(summary.static_failure == 1, "totals counts static failures");
    c.check(summary.skipped == 1, "totals counts skipped");

    let text_40: String = (1..=40)
        .map(|i| format!("line-{i}"))
        .collect::<Vec<String>>()
        .join("\n");
    let tail = tail_lines(&text_40, 30);
    c.check(
        tail == (11..=40)
            .map(|i| format!("line-{i}"))
            .collect::<Vec<String>>()
            .join("\n"),
        "tailLines keeps the last 30 lines by default",
    );
    c.check(
        tail_lines("a\nb\nc", 2) == "b\nc",
        "tailLines honors the limit",
    );
    c.check(tail_lines("", 30).is_empty(), "empty output has an empty tail");

    c.check(
        exit_code(&totals(&["passed"]), false, false) == 0,
        "passing suite exits 0",
    );
    c.check(
        exit_code(&totals(&["failed"]), false, false) == 1,
        "failed suite exits 1",
    );
    c.check(
        exit_code(&totals(&["timeout"]), false, false) == 1,
        "timeout exits 1",
    );
    c.check(
        exit_code(&totals(&["static-failure"]), false, false) == 1,
        "static failure exits 1",
    );
    c.check(
        exit_code(&totals(&["launch-failure"]), false, false) == 2,
        "launch failure only exits 2",
    );
    c.check(
        exit_code(&totals(&["missing"]), false, false) == 0,
        "missing shared harness is not fatal by default",
    );
    c.check(
        exit_code(&totals(&["missing"]), true, true) == 1,
        "missing is fatal with --require-all",
    );
    c.check(
        exit_code(&totals(&["passed"]), true, false) == 1,
        "--require-all requires --with-app-contract",
    );
    c.check(
        exit_code(&totals(&["passed"]), true, true) == 0,
        "--require-all passes with app-contract",
    );

    c.check(
        classify_app_contract(false, None, false) == "missing",
        "missing app smoke script is missing",
    );
    c.check(
        classify_app_contract(true, Some(0), false) == "passed",
        "app-contract exit 0 passes",
    );
    c.check(
        classify_app_contract(true, Some(1), false) == "static-failure",
        "app-contract nonzero exit is a static failure",
    );
    c.check(
        classify_app_contract(true, None, true) == "timeout",
        "app-contract error is a timeout",
    );
    let notes_off = notices(&tests_dir, false);
    c.check(
        notes_off.iter().any(|n| n.contains("app-contract not requested")),
        "notice explains app-contract was not requested",
    );
    c.check(
        notes_off.iter().any(|n| n.contains("meet_invites.cjs")),
        "notice names missing browser contract",
    );
    c.check(
        !notes_off.iter().any(|n| n.contains("office_save_close.cjs")),
        "present browser contract has no notice",
    );
    let notes_on = notices(&tests_dir, true);
    c.check(
        !notes_on.iter().any(|n| n.contains("app-contract not requested")),
        "app-contract request suppresses the notice",
    );

    let report = build_report(
        "dev2",
        &parsed,
        &summary,
        &[
            ("ok.test.js".to_string(), "node".to_string(), "passed".to_string(), "noise".to_string()),
            (
                "bad.test.js".to_string(),
                "node".to_string(),
                "failed".to_string(),
                "line-1\nline-2".to_string(),
            ),
            (
                "office_save_close.cjs".to_string(),
                "browser".to_string(),
                "launch-failure".to_string(),
                "LAUNCH-FAIL CDP_OPEN_FAILED: boom".to_string(),
            ),
        ],
    );
    c.check(report.get("issue") == Some(&json!(3556)), "report names issue 3556");
    c.check(report.get("label") == Some(&json!("dev2")), "report records label");
    c.check(
        report.get("options").and_then(|o| o.get("require_all")) == Some(&json!(true)),
        "report records options",
    );
    c.check(
        report.get("categories").and_then(Value::as_array).map(|a| a.len()) == Some(2),
        "report includes only non-empty categories",
    );
    let tests = report.get("tests").and_then(Value::as_array).cloned().unwrap_or_default();
    c.check(tests.len() == 3, "report lists every test");
    c.check(
        tests[0].get("output_tail").and_then(Value::as_str) == Some(""),
        "passed test omits output tail",
    );
    c.check(
        tests[1].get("output_tail").and_then(Value::as_str) == Some("line-1\nline-2"),
        "failed test keeps output tail",
    );

    fs::remove_dir_all(&tests_dir).ok();
    c
}
