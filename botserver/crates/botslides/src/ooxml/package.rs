//! Package-level ZIP surgery for `.pptx` (#2041, #3268, #3266).
//!
//! The rewriter itself lives in `botcore::office_zip`, so Sheets, Docs and
//! Slides share one implementation: every entry that is not edited is copied as
//! **raw compressed data**, so its bytes — compression method, timestamps and
//! permissions included — survive exactly. Only a targeted part is
//! decompressed, edited and re-deflated, and a slide add/delete is expressed by
//! adding/removing entries, never by rewriting the package from the model.
//!
//! This module keeps the slides-side names (`rewrite_package`,
//! `rewrite_package_editing`, `part_names`, `read_part_*`, `PackageEdits`) that
//! [`super::patch`], [`crate::pptx::surgery`] and the tests call.

pub use botcore::office_zip::{
    part_names, read_entries, read_part_bytes, read_part_text, rewrite_package,
    rewrite_package_editing, PackageEdits,
};
