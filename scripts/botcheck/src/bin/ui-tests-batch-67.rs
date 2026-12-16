//! Rust port of pending botui offline tests 529-536.
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_3957_vision_run_mode_offline.js
//!   - botui/ui/suite/tests/issue_3961_video_check_job_status_offline.js
//!   - botui/ui/suite/tests/issue_3964_notes_literal_color_words_offline.js
//!   - botui/ui/suite/tests/issue_3967_automations_cron_preview_offline.js
//!   - botui/ui/suite/tests/issue_3971_session_find_offline.js
//!   - botui/ui/suite/tests/issue_3972_monitoring_paused_compare_offline.js
//!   - botui/ui/suite/tests/issue_3974_kyc_queue_navigation_offline.js
//!   - botui/ui/suite/tests/issue_3975_edit_content_offline.js
//!
//! The static guards read the real repository files with std::fs + regex. The
//! VM-based fixtures are reproduced with Rust state machines in helper modules
//! instead of spawning Node or a browser.

#[path = "ui_tests_batch_67/approvals_edit.rs"]
mod approvals_edit;
#[path = "ui_tests_batch_67/approvals_edit_model.rs"]
mod approvals_edit_model;
#[path = "ui_tests_batch_67/common.rs"]
mod common;
#[path = "ui_tests_batch_67/cron_preview.rs"]
mod cron_preview;
#[path = "ui_tests_batch_67/cron_preview_model.rs"]
mod cron_preview_model;
#[path = "ui_tests_batch_67/kyc_queue.rs"]
mod kyc_queue;
#[path = "ui_tests_batch_67/kyc_queue_model.rs"]
mod kyc_queue_model;
#[path = "ui_tests_batch_67/monitoring_compare.rs"]
mod monitoring_compare;
#[path = "ui_tests_batch_67/monitoring_compare_model.rs"]
mod monitoring_compare_model;
#[path = "ui_tests_batch_67/notes_literal_color.rs"]
mod notes_literal_color;
#[path = "ui_tests_batch_67/session_find.rs"]
mod session_find;
#[path = "ui_tests_batch_67/session_find_data.rs"]
mod session_find_data;
#[path = "ui_tests_batch_67/session_find_html.rs"]
mod session_find_html;
#[path = "ui_tests_batch_67/session_find_model.rs"]
mod session_find_model;
#[path = "ui_tests_batch_67/video_job_status.rs"]
mod video_job_status;
#[path = "ui_tests_batch_67/vision_run_mode.rs"]
mod vision_run_mode;

use common::{repo_root, Checks};

fn main() {
    println!("ui-tests-batch-67: run with `cargo test --bin ui-tests-batch-67`");
}

#[test]
fn vision_run_mode_3957() {
    let root = repo_root();
    let mut checks = Checks::new();
    vision_run_mode::run(&root, &mut checks);
    checks.finish("issue_3957_vision_run_mode");
}

#[test]
fn video_check_job_status_3961() {
    let root = repo_root();
    let mut checks = Checks::new();
    video_job_status::run(&root, &mut checks);
    checks.finish("issue_3961_video_check_job_status");
}

#[test]
fn notes_literal_color_words_3964() {
    let root = repo_root();
    let mut checks = Checks::new();
    notes_literal_color::run(&root, &mut checks);
    checks.finish("issue_3964_notes_literal_color_words");
}

#[test]
fn automations_cron_preview_3967() {
    let root = repo_root();
    let mut checks = Checks::new();
    cron_preview::run(&root, &mut checks);
    checks.finish("issue_3967_automations_cron_preview");
}

#[test]
fn session_find_3971() {
    let root = repo_root();
    let mut checks = Checks::new();
    session_find::run(&root, &mut checks);
    checks.finish("issue_3971_session_find");
}

#[test]
fn monitoring_paused_compare_3972() {
    let root = repo_root();
    let mut checks = Checks::new();
    monitoring_compare::run(&root, &mut checks);
    checks.finish("issue_3972_monitoring_paused_compare");
}

#[test]
fn kyc_queue_navigation_3974() {
    let root = repo_root();
    let mut checks = Checks::new();
    kyc_queue::run(&root, &mut checks);
    checks.finish("issue_3974_kyc_queue_navigation");
}

#[test]
fn edit_content_3975() {
    let root = repo_root();
    let mut checks = Checks::new();
    approvals_edit::run(&root, &mut checks);
    checks.finish("issue_3975_edit_content");
}
