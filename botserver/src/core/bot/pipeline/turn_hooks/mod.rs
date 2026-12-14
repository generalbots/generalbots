//! Chat turn preludes split out of `exec.rs` (#1641, #1644, #1645).
//!
//! Attachments become prompt content; explicit URL/command requests become
//! computer-use proposals. Keeping them here keeps the pipeline entry point
//! readable and every file under the repository limit.
//!
//! #1730 — the preludes outgrew the 450-line limit, so they are split by
//! responsibility into sibling modules; the `super::turn_hooks::*` paths used
//! by `exec.rs` stay on this module.

mod attachments;
mod canvas_flowchart;
mod computer_action;
mod doc_open;
mod informational;
mod media;
mod text_recognition;
pub(crate) mod vision_image;

pub(super) use attachments::ingest_attachment;
pub(crate) use attachments::{
    attachment_owner_matches, attachment_owner_path, attachment_owner_token,
};
pub(super) use canvas_flowchart::maybe_create_purchase_flowchart;
pub(super) use computer_action::propose_computer_action;
pub(super) use doc_open::maybe_open_document;
pub use informational::is_informational_request;
