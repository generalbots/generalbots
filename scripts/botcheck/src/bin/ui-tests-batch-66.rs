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
#[path = "ui_tests_batch_66/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3933.rs"]
mod issue_3933;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3938.rs"]
mod issue_3938;

#[cfg(test)]
#[path = "ui_tests_batch_66/improve_article.rs"]
mod improve_article;

#[cfg(test)]
#[path = "ui_tests_batch_66/improve_model.rs"]
mod improve_model;

#[cfg(test)]
#[path = "ui_tests_batch_66/improve_actions.rs"]
mod improve_actions;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3941.rs"]
mod issue_3941;

#[cfg(test)]
#[path = "ui_tests_batch_66/inline_completion_model.rs"]
mod inline_completion_model;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3942.rs"]
mod issue_3942;

#[cfg(test)]
#[path = "ui_tests_batch_66/suggestions_api.rs"]
mod suggestions_api;

#[cfg(test)]
#[path = "ui_tests_batch_66/suggestions_model.rs"]
mod suggestions_model;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3943.rs"]
mod issue_3943;

#[cfg(test)]
#[path = "ui_tests_batch_66/css_model.rs"]
mod css_model;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3952.rs"]
mod issue_3952;

#[cfg(test)]
#[path = "ui_tests_batch_66/product_helpers.rs"]
mod product_helpers;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3953.rs"]
mod issue_3953;

#[cfg(test)]
#[path = "ui_tests_batch_66/recycle_model.rs"]
mod recycle_model;

#[cfg(test)]
#[path = "ui_tests_batch_66/issue_3956.rs"]
mod issue_3956;

fn main() {
    println!(
        "ui-tests-batch-66 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-66"
    );
}
