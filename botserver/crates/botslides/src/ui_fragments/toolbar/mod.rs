//! Toolbar forms for the Slides shell (#2031, UAT SLIDE-02).
//!
//! The toolbar and the insert dialog post to the same handlers, so its forms
//! are kept apart from the modals they mirror: `slide_forms` owns the
//! deck-level actions (share, AI prompt, new slide, notes, background,
//! transition, animation, export, master) and `element_forms` owns the insert
//! actions that also carry a slide index.
//!
//! Both files stay under the repository's 450-line limit; this module
//! re-exports every handler, so `toolbar::<name>` is unchanged for callers.

mod element_forms;
mod slide_forms;

pub use element_forms::{
    handle_add_chart_form, handle_add_image_form, handle_add_shape_form, handle_add_table_form,
    handle_add_text_form, handle_insert_element_form,
};
pub use slide_forms::{
    handle_ai_form, handle_animation_form, handle_background_form, handle_export_form,
    handle_master_form, handle_new_slide_form, handle_notes_form, handle_share_form,
    handle_transition_form,
};
