//! Converted feature test module (was `ui-tests-batch-80` / `src/bin/ui_tests_batch_80/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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

#[path = "common.rs"]
pub mod common;
#[path = "dialog_theme.rs"]
pub mod dialog_theme;
#[path = "login_mobile.rs"]
pub mod login_mobile;
#[path = "mail_chips.rs"]
pub mod mail_chips;
#[path = "mobile_chrome.rs"]
pub mod mobile_chrome;
#[path = "office_outcome.rs"]
pub mod office_outcome;
#[path = "office_receipt.rs"]
pub mod office_receipt;
#[path = "people_address.rs"]
pub mod people_address;
#[path = "player_text.rs"]
pub mod player_text;
#[path = "sheet_formula.rs"]
pub mod sheet_formula;
#[path = "slides_close.rs"]
pub mod slides_close;
#[path = "slides_save.rs"]
pub mod slides_save;

use common::Checks;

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
