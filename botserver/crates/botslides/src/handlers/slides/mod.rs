//! Slide, element, theme and transition handlers.
//!
//! `load_pres!`/`save_pres!` are declared before the child modules: `macro_rules!`
//! scoping is textual, so every submodule below can expand them. The macros use
//! fully qualified paths, so submodules do not need extra imports for them.

macro_rules! load_pres {
    ($state:expr, $user_id:expr, $pres_id:expr) => {{
        let requested_id = $pres_id.to_string();
        if requested_id.trim().is_empty() || requested_id == "current" || requested_id == "new" {
            return Err((
                axum::http::StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({ "error": "A unique deck id is required; the 'current' sentinel cannot be mutated" })),
            ));
        }
        match $state.drive.as_ref() {
            Some(drive) => match $crate::storage::load_presentation_by_id(drive, $user_id, &requested_id).await {
                Ok(p) => p,
                Err(e) => {
                    return Err((
                        axum::http::StatusCode::NOT_FOUND,
                        axum::Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                            &e,
                            "botslides::handlers::slides",
                            None,
                        )),
                    ))
                }
            },
            None => {
                return Err((
                    axum::http::StatusCode::SERVICE_UNAVAILABLE,
                    axum::Json(serde_json::json!({ "error": "Drive not configured" })),
                ))
            }
        }
    }};
}

/// Resolve the storage owner for a mutation and enforce the collaborator role
/// before the deck is loaded. A viewer/commenter never reaches the save path;
/// a caller with no grant keeps the old caller-namespace behaviour (#3059).
macro_rules! write_scope {
    ($state:expr, $deck_id:expr, $user:expr) => {{
        let scope = $crate::access::resolve_deck_scope_with_own($state, $deck_id, $user).await;
        if !scope.can_write() {
            return Err($crate::handlers::slides_acl_denied());
        }
        scope.storage_owner
    }};
}

macro_rules! save_pres {
    ($state:expr, $user_id:expr, $presentation:expr) => {
        if let Some(drive) = &$state.drive {
            if let Err(e) = $crate::storage::save_presentation_to_drive(drive, $user_id, $presentation).await {
                return Err((
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    axum::Json(serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::slides", None)})),
                ));
            }
        }
    };
}

mod element_ops;
mod slide_ops;
mod source_guard;
mod theme_ops;
mod wire;

pub(crate) use source_guard::guard_source_version;

pub use element_ops::{handle_add_element, handle_delete_element, handle_update_element};
pub use element_ops::preview_drive_png;
pub use slide_ops::{
    handle_add_slide, handle_delete_slide, handle_duplicate_slide, handle_reorder_slides,
    handle_update_slide_notes,
};
pub use theme_ops::{
    handle_apply_theme, handle_apply_transition_to_all, handle_remove_transition,
    handle_set_transition,
};
