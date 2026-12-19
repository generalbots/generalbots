//! Rust port of botcheck pending lines 633-640 (8 JS tests).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4137_office_save_receipt_scope_offline.js
//!   - botui/ui/suite/tests/issue_4139_sheet_formula_persistence_offline.js
//!   - botui/ui/suite/tests/issue_4140_slides_save_identity_offline.js
//!   - botui/ui/suite/tests/issue_4144_mobile_window_chrome_offline.js
//!   - botui/ui/suite/tests/issue_4145_login_mobile_offline.js
//!   - botui/ui/suite/tests/issue_4146_people_address_offline.js
//!   - botui/ui/suite/tests/issue_4147_dialog_theme_offline.js
//!   - botui/ui/suite/tests/issue_4149_player_text_offline.js
//!
//! Static contracts read the real repository files with std::fs + regex.
//! Browser/VM behaviour is reproduced with Rust state machines instead of
//! spawning Node, Python or a browser.

#[path = "ui_tests_batch_80/common.rs"]
mod common;
#[path = "ui_tests_batch_80/dialog_theme.rs"]
mod dialog_theme;
#[path = "ui_tests_batch_80/login_mobile.rs"]
mod login_mobile;
#[path = "ui_tests_batch_80/mail_chips.rs"]
mod mail_chips;
#[path = "ui_tests_batch_80/mobile_chrome.rs"]
mod mobile_chrome;
#[path = "ui_tests_batch_80/office_outcome.rs"]
mod office_outcome;
#[path = "ui_tests_batch_80/office_receipt.rs"]
mod office_receipt;
#[path = "ui_tests_batch_80/people_address.rs"]
mod people_address;
#[path = "ui_tests_batch_80/player_text.rs"]
mod player_text;
#[path = "ui_tests_batch_80/sheet_formula.rs"]
mod sheet_formula;
#[path = "ui_tests_batch_80/slides_close.rs"]
mod slides_close;
#[path = "ui_tests_batch_80/slides_save.rs"]
mod slides_save;

use common::Checks;

fn main() {
    println!("ui-tests-batch-80: run with `cargo test --bin ui-tests-batch-80`");
}

#[test]
fn office_save_receipt_scope_4137() {
    let mut checks = Checks::new();
    office_receipt::run(&mut checks);
    checks.finish("4137_office_save_receipt_scope");
}

#[test]
fn sheet_formula_persistence_4139() {
    let mut checks = Checks::new();
    sheet_formula::run(&mut checks);
    checks.finish("4139_sheet_formula_persistence");
}

#[test]
fn slides_save_identity_4140() {
    let mut checks = Checks::new();
    slides_save::run(&mut checks);
    checks.finish("4140_slides_save_identity");
}

#[test]
fn mobile_window_chrome_4144() {
    let mut checks = Checks::new();
    mobile_chrome::run(&mut checks);
    checks.finish("4144_mobile_window_chrome");
}

#[test]
fn login_mobile_4145() {
    let mut checks = Checks::new();
    login_mobile::run(&mut checks);
    checks.finish("4145_login_mobile");
}

#[test]
fn people_address_4146() {
    let mut checks = Checks::new();
    people_address::run(&mut checks);
    mail_chips::run(&mut checks);
    checks.finish("4146_people_address");
}

#[test]
fn dialog_theme_4147() {
    let mut checks = Checks::new();
    dialog_theme::run(&mut checks);
    checks.finish("4147_dialog_theme");
}

#[test]
fn player_text_4149() {
    let mut checks = Checks::new();
    player_text::run(&mut checks);
    checks.finish("4149_player_text");
}
