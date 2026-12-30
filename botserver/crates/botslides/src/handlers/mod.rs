pub mod admission;
pub mod ai;
pub mod analytics;
pub mod collab;
pub mod deckgen;
pub mod export;
pub mod fixture;
pub mod import;
pub mod media;
pub mod presentations;
pub mod shared_events;
pub mod shared_link;
pub mod presenter;
pub mod presenter_summary;
pub mod slides;

use axum::http::StatusCode;
use axum::Json;

/// Typed refusal for a caller whose grant does not allow the operation.
///
/// Shared by the deck, slide and generation handlers so every insufficient-role
/// answer carries the same machine-readable code (#3059).
pub(crate) fn slides_acl_denied() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "This share does not allow this action",
            "code": "slides_acl_denied",
            "reason": "insufficient-role",
        })),
    )
}

pub use ai::handle_slides_ai;
pub use collab::{
    handle_list_cursors, handle_list_selections, handle_update_cursor, handle_update_selection,
};
pub use deckgen::{handle_deck_history, handle_generate_deck, handle_refine_deck};
pub use export::handle_export_presentation;
pub use fixture::handle_slides_fixture;
pub use analytics::{
    handle_delete_analytics, handle_get_analytics, handle_get_measurement,
    handle_set_measurement,
};
pub use shared_events::{handle_shared_event, handle_shared_slide_enter};
pub use shared_link::handle_shared_presentation;
pub use import::handle_import_presentation;
pub use media::{handle_add_media, handle_delete_media, handle_list_media, handle_update_media};
pub use presentations::{
    handle_create_presentation, handle_delete_presentation, handle_get_presentation_by_id,
    handle_list_presentations, handle_load_presentation, handle_new_presentation,
    handle_rename_presentation, handle_save_presentation, handle_search_presentations,
};
pub use presenter::{
    handle_end_presenter, handle_get_presenter_notes, handle_start_presenter,
    handle_update_presenter,
};
pub use presenter_summary::handle_get_presenter_summary;
pub use slides::{
    handle_add_element, handle_add_slide, handle_apply_theme, handle_apply_transition_to_all,
    handle_delete_element, handle_delete_slide, handle_duplicate_slide, handle_remove_transition,
    handle_reorder_slides, handle_set_transition, handle_update_element, handle_update_slide_notes,
};
