//! Converted feature test module (was `ui-tests-batch-01` / `src/bin/ui_tests_batch_01/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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


#[path = "app_frame.rs"]
pub mod app_frame;
#[path = "artifact_classification.rs"]
pub mod artifact_classification;
#[path = "common.rs"]
pub mod common;
#[path = "slides_close.rs"]
pub mod slides_close;
#[path = "text_helpers.rs"]
pub mod text_helpers;
#[path = "root_tests_lists_entities.rs"]
pub mod root_tests_lists_entities;
#[path = "root_tests_slides_about.rs"]
pub mod root_tests_slides_about;
#[path = "root_tests_app_frame.rs"]
pub mod root_tests_app_frame;
#[path = "artifact_classification_test.rs"]
pub mod artifact_classification_test;
#[path = "artifact_classification_cases.rs"]
pub mod artifact_classification_cases;
#[path = "root_tests_locale_owner.rs"]
pub mod root_tests_locale_owner;

use artifact_classification as ac;
use common::{read_text, Checks, LOCALES};
use regex::Regex;
use slides_close::{CloseStep, SlidesCloseModel};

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
