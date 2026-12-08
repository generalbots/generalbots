//! Container-faithful zip rewrite for the xlsx passthrough (#3266).
//!
//! The rewriter itself lives in `botcore::office_zip`, so Sheets, Docs and
//! Slides share one implementation of the contract #3266 asks for: an entry
//! whose bytes did not change is copied as **raw compressed data** — payload,
//! compression method, modification time, unix mode, name encoding and position
//! in the container all survive exactly — and only an entry the model actually
//! changed is re-emitted, keeping the source entry's compression method,
//! timestamp and mode. The archive comment is carried over.
//!
//! Re-packing every part — the old `write_zip` — reset every timestamp to the
//! save moment and re-deflated stored entries, which breaks DLP/AV heuristics
//! and any tooling that diffs containers.
//!
//! This module keeps the sheet-side names [`read_entries`] and [`write_package`]
//! that [`super::xlsx_passthrough`] and its tests call.

pub use botcore::office_zip::{read_entries, write_package};
