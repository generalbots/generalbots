//! Offline Rust ports of eight botui UI regression tests (batch 70).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_4003_vision_drive_save_offline.js
//!   - botui/ui/suite/tests/issue_4007_notes_find_offline.js
//!   - botui/ui/suite/tests/issue_4010_photos_album_offline.js
//!   - botui/ui/suite/tests/issue_4015_preview_save_target_offline.js
//!   - botui/ui/suite/tests/issue_4016_preview_recents_offline.js
//!   - botui/ui/suite/tests/issue_4020_products_price_save_offline.js
//!   - botui/ui/suite/tests/issue_4021_social_publish_race_offline.js
//!   - botui/ui/suite/tests/issue_4022_pos_sample_isolation_offline.js
//!
//! The static guards read the shipped repository files with std::fs + regex.
//! The VM/DOM-driven fixtures are reproduced with Rust state machines in the
//! per-issue modules instead of spawning Node, Python or a browser.

#[cfg(test)]
#[path = "ui_tests_batch_70/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_70/vision_drive_bytes.rs"]
mod vision_drive_bytes;

#[cfg(test)]
#[path = "ui_tests_batch_70/vision_drive_format.rs"]
mod vision_drive_format;

#[cfg(test)]
#[path = "ui_tests_batch_70/vision_drive_core.rs"]
mod vision_drive_core;

#[cfg(test)]
#[path = "ui_tests_batch_70/vision_drive_model.rs"]
mod vision_drive_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4003.rs"]
mod issue_4003;

#[cfg(test)]
#[path = "ui_tests_batch_70/notes_find_model.rs"]
mod notes_find_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4007.rs"]
mod issue_4007;

#[cfg(test)]
#[path = "ui_tests_batch_70/photos_model.rs"]
mod photos_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4010.rs"]
mod issue_4010;

#[cfg(test)]
#[path = "ui_tests_batch_70/preview_recents_model.rs"]
mod preview_recents_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4015.rs"]
mod issue_4015;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4016.rs"]
mod issue_4016;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4020.rs"]
mod issue_4020;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4447.rs"]
mod issue_4447;

#[cfg(test)]
#[path = "ui_tests_batch_70/social_model.rs"]
mod social_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4021.rs"]
mod issue_4021;

#[cfg(test)]
#[path = "ui_tests_batch_70/products_compare_model.rs"]
mod products_compare_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4022.rs"]
mod issue_4022;

#[cfg(test)]
#[path = "ui_tests_batch_70/pos_model.rs"]
mod pos_model;

#[cfg(test)]
#[path = "ui_tests_batch_70/issue_4022.rs"]
mod issue_4022;

fn main() {
    println!(
        "ui-tests-batch-70 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-70"
    );
}
