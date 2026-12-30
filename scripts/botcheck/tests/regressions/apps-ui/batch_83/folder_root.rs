//! Converted feature test module (was `ui-tests-batch-83` / `src/bin/ui_tests_batch_83/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust ports for pending BotUI regressions (batch 83).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_3866_docs_startup_recovery_offline.js
//!   - botui/ui/suite/tests/issue_3867_docs_format_collab_offline.js
//!   - botui/ui/suite/tests/issue_3869_docs_insert_table_escape_offline.js
//!   - botui/ui/suite/tests/issue_3870_docs_insert_table_validation_offline.js
//!   - botui/ui/suite/tests/issue_3871_slides_masters_status_offline.js
//!   - botui/ui/suite/tests/issue_3872_slides_charts_grid_offline.js
//!   - botui/ui/suite/tests/issue_3873_slides_charts_focus_offline.js
//!   - botui/ui/suite/tests/issue_3874_slides_charts_columns_offline.js

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "docs_startup_recovery_keeps_article_and_guides_user.rs"]
pub mod docs_startup_recovery_keeps_article_and_guides_user;

#[cfg(test)]
#[path = "docs_inline_format_collab_is_idempotent.rs"]
pub mod docs_inline_format_collab_is_idempotent;

#[cfg(test)]
#[path = "docs_insert_table_escape_closes_only_dialog.rs"]
pub mod docs_insert_table_escape_closes_only_dialog;

#[cfg(test)]
#[path = "docs_insert_table_validates_dimensions.rs"]
pub mod docs_insert_table_validates_dimensions;

#[cfg(test)]
#[path = "slides_masters_status_requires_editable_fields.rs"]
pub mod slides_masters_status_requires_editable_fields;

#[cfg(test)]
#[path = "slides_charts_grid_renders_all_panels_and_closes.rs"]
pub mod slides_charts_grid_renders_all_panels_and_closes;

#[cfg(test)]
#[path = "slides_charts_input_keeps_focus_and_caret.rs"]
pub mod slides_charts_input_keeps_focus_and_caret;

#[cfg(test)]
#[path = "slides_charts_columns_share_tracks_and_labels.rs"]
pub mod slides_charts_columns_share_tracks_and_labels;

