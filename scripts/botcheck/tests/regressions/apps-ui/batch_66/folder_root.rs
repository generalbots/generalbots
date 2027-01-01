//! Converted feature test module (was `ui-tests-batch-66` / `src/bin/ui_tests_batch_66/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Offline Rust ports of eight botui regression tests (batch 66).
//!
//! Mapped JavaScript tests:
//!   * botui/ui/suite/tests/issue_3933_vibe_single_editor_offline.js
//!   * botui/ui/suite/tests/issue_3938_docs_startup_geometry_offline.js
//!   * botui/ui/suite/tests/issue_3941_docs_improve_review_offline.js
//!   * botui/ui/suite/tests/issue_3942_mail_inline_completion_offline.js
//!   * botui/ui/suite/tests/issue_3943_inline_suggestions_offline.js
//!   * botui/ui/suite/tests/issue_3952_mail_compact_toolbar_offline.js
//!   * botui/ui/suite/tests/issue_3953_products_catalog_window_offline.js
//!   * botui/ui/suite/tests/issue_3956_recycle_refresh_failure_offline.js
//!
//! Each module ports the exercised source contracts, CSS/DOM fixtures and
//! behavioural state machines in Rust using std, regex and serde_json only.

#[cfg(test)]
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "vibe_single_editor_contract.rs"]
pub mod vibe_single_editor_contract;

#[cfg(test)]
#[path = "reserve_before_reveal.rs"]
pub mod reserve_before_reveal;

#[cfg(test)]
#[path = "improve_article.rs"]
pub mod improve_article;

#[cfg(test)]
#[path = "improve_model.rs"]
pub mod improve_model;

#[cfg(test)]
#[path = "improve_actions.rs"]
pub mod improve_actions;

#[cfg(test)]
#[path = "static_shell_locales_and_sheet_contract.rs"]
pub mod static_shell_locales_and_sheet_contract;

#[cfg(test)]
#[path = "inline_completion_model.rs"]
pub mod inline_completion_model;

#[cfg(test)]
#[path = "ghost_renders_in_modal_and_tab_accepts_once.rs"]
pub mod ghost_renders_in_modal_and_tab_accepts_once;

#[cfg(test)]
#[path = "suggestions_api.rs"]
pub mod suggestions_api;

#[cfg(test)]
#[path = "suggestions_model.rs"]
pub mod suggestions_model;

#[cfg(test)]
#[path = "static_shell_entity_css_and_locale_contract.rs"]
pub mod static_shell_entity_css_and_locale_contract;

#[cfg(test)]
#[path = "css_model.rs"]
pub mod css_model;

#[cfg(test)]
#[path = "compact_mail_toolbar_layout_contract.rs"]
pub mod compact_mail_toolbar_layout_contract;

#[cfg(test)]
#[path = "product_helpers.rs"]
pub mod product_helpers;

#[cfg(test)]
#[path = "products_catalog_css_contract.rs"]
pub mod products_catalog_css_contract;

#[cfg(test)]
#[path = "recycle_model.rs"]
pub mod recycle_model;

#[cfg(test)]
#[path = "recycle_refresh_failure.rs"]
pub mod recycle_refresh_failure;

