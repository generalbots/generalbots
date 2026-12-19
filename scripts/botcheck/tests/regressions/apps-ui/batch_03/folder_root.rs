//! Converted feature test module (was `ui-tests-batch-03` / `src/bin/ui_tests_batch_03/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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

#[path = "util.rs"]
pub mod util;
#[path = "util_url.rs"]
pub mod util_url;
#[path = "isolation.rs"]
pub mod isolation;
#[path = "clock_stopwatch_engine.rs"]
pub mod clock_stopwatch_engine;
#[path = "clock_stopwatch.rs"]
pub mod clock_stopwatch;
#[path = "clock_timezone.rs"]
pub mod clock_timezone;
#[path = "sso_core.rs"]
pub mod sso_core;
#[path = "sso_handoff.rs"]
pub mod sso_handoff;
#[path = "cloud_auth_core.rs"]
pub mod cloud_auth_core;
#[path = "cloud_auth.rs"]
pub mod cloud_auth;
#[path = "collab_undo.rs"]
pub mod collab_undo;
#[path = "integrations.rs"]
pub mod integrations;
#[path = "connector_grant.rs"]
pub mod connector_grant;
#[path = "data_export.rs"]
pub mod data_export;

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
                let root = crate::apps_ui::batch_03::folder_root::util::find_root();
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

