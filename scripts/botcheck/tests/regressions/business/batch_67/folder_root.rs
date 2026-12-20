//! Converted feature test module (was `ui-tests-batch-67` / `src/bin/ui_tests_batch_67/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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

#[path = "approvals_edit.rs"]
pub mod approvals_edit;
#[path = "approvals_edit_model.rs"]
pub mod approvals_edit_model;
#[path = "common.rs"]
pub mod common;
#[path = "cron_preview.rs"]
pub mod cron_preview;
#[path = "cron_preview_model.rs"]
pub mod cron_preview_model;
#[path = "kyc_queue.rs"]
pub mod kyc_queue;
#[path = "kyc_queue_model.rs"]
pub mod kyc_queue_model;
#[path = "monitoring_compare.rs"]
pub mod monitoring_compare;
#[path = "monitoring_compare_model.rs"]
pub mod monitoring_compare_model;
#[path = "notes_literal_color.rs"]
pub mod notes_literal_color;
#[path = "session_find.rs"]
pub mod session_find;
#[path = "session_find_data.rs"]
pub mod session_find_data;
#[path = "session_find_html.rs"]
pub mod session_find_html;
#[path = "session_find_model.rs"]
pub mod session_find_model;
#[path = "video_job_status.rs"]
pub mod video_job_status;
#[path = "vision_run_mode.rs"]
pub mod vision_run_mode;

use common::{repo_root, Checks};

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
