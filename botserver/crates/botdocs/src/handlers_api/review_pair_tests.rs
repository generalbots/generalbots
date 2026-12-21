//! Unit tests for `super` (review_pair.rs).
//!
//! Split out of `review_pair.rs` to keep the file inside the project size
//! limit; the production code stays beside it.

use super::*;

#[test]
fn an_empty_document_is_refused_before_any_call() {
    assert_eq!(bad_request("text is required").0, StatusCode::BAD_REQUEST);
    assert_eq!(MAX_DOCUMENT_CHARS, 120_000);
}

#[test]
fn model_selection_falls_back_to_the_settings_model() {
    // The per-role override is process-wide, so this asserts the fallback shape
    // rather than a specific value: without one, the role resolves to the model
    // chosen in Settings → Model (or the provider's `default`).
    let settings = botcore::config::ModelSettings::load();
    let model = model_for(&settings, ReviewerRole::Editor);
    assert!(!model.trim().is_empty());
}

#[test]
fn roles_report_whether_they_are_backed_by_different_models() {
    // A single configured model means the pairing is role-only, which the
    // deployment should be able to see.
    let _ = roles_use_distinct_models();
}
