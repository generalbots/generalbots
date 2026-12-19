//! Rust port of the first eight pending botui source/VM tests.
//!
//! Mapped JavaScript tests:
//!   - botui/tests/3479_lists_membership.test.js
//!   - botui/tests/3515_3522_entity_surfaces.test.js
//!   - botui/tests/3672_slides_save_close.test.js
//!   - botui/tests/about_fluent_placeholders.test.js
//!   - botui/tests/app_frame_source.test.js
//!   - botui/tests/artifact_classification_3718.test.js
//!   - botui/tests/assistant_locale_parity.test.js
//!   - botui/tests/attachment_owner_unrecorded.test.js
//!
//! The static guards read the real repository files with std::fs + regex. The
//! VM-based fixtures are reproduced with Rust state machines in the helper
//! modules instead of spawning Node or a browser.


#[path = "ui_tests_batch_01/app_frame.rs"]
mod app_frame;
#[path = "ui_tests_batch_01/artifact_classification.rs"]
mod artifact_classification;
#[path = "ui_tests_batch_01/common.rs"]
mod common;
#[path = "ui_tests_batch_01/slides_close.rs"]
mod slides_close;
#[path = "ui_tests_batch_01/text_helpers.rs"]
mod text_helpers;
#[path = "ui_tests_batch_01/root_tests_lists_entities.rs"]
mod root_tests_lists_entities;
#[path = "ui_tests_batch_01/root_tests_slides_about.rs"]
mod root_tests_slides_about;
#[path = "ui_tests_batch_01/root_tests_app_frame.rs"]
mod root_tests_app_frame;
#[path = "ui_tests_batch_01/artifact_classification_test.rs"]
mod artifact_classification_test;
#[path = "ui_tests_batch_01/artifact_classification_cases.rs"]
mod artifact_classification_cases;
#[path = "ui_tests_batch_01/root_tests_locale_owner.rs"]
mod root_tests_locale_owner;

use artifact_classification as ac;
use common::{read_text, Checks, LOCALES};
use regex::Regex;
use slides_close::{CloseStep, SlidesCloseModel};

fn main() {
    println!("ui-tests-batch-01: run with `cargo test --bin ui-tests-batch-01`");
}

fn regex_matches(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(err) => {
            assert!(false, "invalid regex {pattern:?}: {err}");
            false
        }
    }
}

fn classification_input(level: &str) -> ac::Input {
    ac::Input {
        level: Some(level.to_string()),
        label: Some(if level == "public" {
            "Public".to_string()
        } else {
            format!("Fixture {level}")
        }),
        ..ac::Input::default()
    }
}
