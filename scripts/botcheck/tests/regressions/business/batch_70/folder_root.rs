//! Converted feature test module (was `ui-tests-batch-70` / `src/bin/ui_tests_batch_70/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "vision_drive_bytes.rs"]
pub mod vision_drive_bytes;

#[cfg(test)]
#[path = "vision_drive_format.rs"]
pub mod vision_drive_format;

#[cfg(test)]
#[path = "vision_drive_core.rs"]
pub mod vision_drive_core;

#[cfg(test)]
#[path = "vision_drive_model.rs"]
pub mod vision_drive_model;

#[cfg(test)]
#[path = "issue_4003.rs"]
pub mod issue_4003;

#[cfg(test)]
#[path = "notes_find_model.rs"]
pub mod notes_find_model;

#[cfg(test)]
#[path = "issue_4007.rs"]
pub mod issue_4007;

#[cfg(test)]
#[path = "photos_model.rs"]
pub mod photos_model;

#[cfg(test)]
#[path = "issue_4010.rs"]
pub mod issue_4010;

#[cfg(test)]
#[path = "preview_recents_model.rs"]
pub mod preview_recents_model;

#[cfg(test)]
#[path = "issue_4015.rs"]
pub mod issue_4015;

#[cfg(test)]
#[path = "issue_4016.rs"]
pub mod issue_4016;

#[cfg(test)]
#[path = "issue_4020.rs"]
pub mod issue_4020;

#[cfg(test)]
#[path = "issue_4447.rs"]
pub mod issue_4447;

#[cfg(test)]
#[path = "social_model.rs"]
pub mod social_model;

#[cfg(test)]
#[path = "issue_4021.rs"]
pub mod issue_4021;

#[cfg(test)]
#[path = "products_compare_model.rs"]
pub mod products_compare_model;

#[cfg(test)]
#[path = "issue_4022.rs"]
pub mod issue_4022;

#[cfg(test)]
#[path = "pos_model.rs"]
pub mod pos_model;

