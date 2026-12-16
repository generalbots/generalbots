//! Rust ports of the batch-03 UI tests from `scripts/botcheck/pending.txt`
//! lines 17-24:
//!
//!   botui/tests/clock_stopwatch_persist.test.js
//!   botui/tests/clock_timezone_diff.test.js
//!   botui/tests/cloud_auth_handoff.test.js
//!   botui/tests/cloud_auth_redirect.test.js
//!   botui/tests/collab_undo_replay.test.js
//!   botui/tests/connector_consent.test.js
//!   botui/tests/connector_grant_workspace.test.js
//!   botui/tests/data_export_import.test.js
//!
//! CLI: `ui-tests-batch-03 [--list | LABEL_SUBSTRING ...]`

#[path = "ui_tests_batch_03/util.rs"]
mod util;
#[path = "ui_tests_batch_03/util_url.rs"]
mod util_url;
#[path = "ui_tests_batch_03/isolation.rs"]
mod isolation;
#[path = "ui_tests_batch_03/clock_stopwatch_engine.rs"]
mod clock_stopwatch_engine;
#[path = "ui_tests_batch_03/clock_stopwatch.rs"]
mod clock_stopwatch;
#[path = "ui_tests_batch_03/clock_timezone.rs"]
mod clock_timezone;
#[path = "ui_tests_batch_03/sso_core.rs"]
mod sso_core;
#[path = "ui_tests_batch_03/sso_handoff.rs"]
mod sso_handoff;
#[path = "ui_tests_batch_03/cloud_auth_core.rs"]
mod cloud_auth_core;
#[path = "ui_tests_batch_03/cloud_auth.rs"]
mod cloud_auth;
#[path = "ui_tests_batch_03/collab_undo.rs"]
mod collab_undo;
#[path = "ui_tests_batch_03/integrations.rs"]
mod integrations;
#[path = "ui_tests_batch_03/connector_grant.rs"]
mod connector_grant;
#[path = "ui_tests_batch_03/data_export.rs"]
mod data_export;

use std::path::Path;
use std::process::ExitCode;

fn check_clock_stopwatch(root: &Path) -> Result<(), String> {
    clock_stopwatch::run(root)
}

fn check_clock_timezone(root: &Path) -> Result<(), String> {
    clock_timezone::run(root)
}

fn check_cloud_auth_handoff(root: &Path) -> Result<(), String> {
    sso_handoff::run(root)
}

fn check_cloud_auth_redirect(root: &Path) -> Result<(), String> {
    cloud_auth::run(root)
}

fn check_collab_undo_replay(root: &Path) -> Result<(), String> {
    collab_undo::run(root)
}

fn check_connector_consent(root: &Path) -> Result<(), String> {
    integrations::run(root)
}

fn check_connector_grant_workspace(root: &Path) -> Result<(), String> {
    connector_grant::run(root)
}

fn check_data_export_import(root: &Path) -> Result<(), String> {
    data_export::run(root)
}

macro_rules! ported_checks {
    ($(($test_name:ident, $check:ident, $label:expr)),* $(,)?) => {
        fn all_checks() -> Vec<(&'static str, fn(&Path) -> Result<(), String>)> {
            vec![$(( $label, $check as fn(&Path) -> Result<(), String> )),*]
        }
        #[cfg(test)]
        mod tests {
            $(#[test]
            fn $test_name() -> Result<(), String> {
                let root = crate::util::find_root();
                super::$check(&root)
            })*
        }
    };
}

ported_checks![
    (
        clock_stopwatch_persist_file,
        check_clock_stopwatch,
        "clock_stopwatch_persist"
    ),
    (
        clock_timezone_diff_file,
        check_clock_timezone,
        "clock_timezone_diff"
    ),
    (
        cloud_auth_handoff_file,
        check_cloud_auth_handoff,
        "cloud_auth_handoff"
    ),
    (
        cloud_auth_redirect_file,
        check_cloud_auth_redirect,
        "cloud_auth_redirect"
    ),
    (
        collab_undo_replay_file,
        check_collab_undo_replay,
        "collab_undo_replay"
    ),
    (
        connector_consent_file,
        check_connector_consent,
        "connector_consent"
    ),
    (
        connector_grant_workspace_file,
        check_connector_grant_workspace,
        "connector_grant_workspace"
    ),
    (
        data_export_import_file,
        check_data_export_import,
        "data_export_import"
    ),
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let checks = all_checks();
    if args.iter().any(|arg| arg == "--list") {
        for (label, _) in &checks {
            println!("{label}");
        }
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("usage: ui-tests-batch-03 [--list | LABEL_SUBSTRING ...]");
        return ExitCode::SUCCESS;
    }
    let filters: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| !arg.starts_with('-'))
        .collect();
    let root = util::find_root();
    let mut passed = 0usize;
    let mut failed = 0usize;
    for (label, check) in checks {
        if !filters.is_empty() && !filters.iter().any(|filter| label.contains(filter)) {
            continue;
        }
        match check(&root) {
            Ok(()) => {
                println!("PASS {label}");
                passed += 1;
            }
            Err(error) => {
                println!("FAIL {label}\n{error}");
                failed += 1;
            }
        }
    }
    println!("ui-tests-batch-03: {passed} passed, {failed} failed");
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
