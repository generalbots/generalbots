//! Container-faithful ZIP surgery for the OOXML office crates (#3266, #2041).
//!
//! Sheets, Docs and Slides all save by rewriting the customer's package instead
//! of re-authoring it. Only the part the model actually edited is decompressed
//! and re-emitted; every other entry is copied as **raw compressed data**, so
//! its payload, compression method, modification time, unix mode, name encoding
//! and position in the container survive exactly. A rewritten entry keeps the
//! source entry's compression method, timestamp and mode, and the archive
//! comment is carried over.
//!
//! Re-packing every entry — the behaviour this replaced in Sheets and Docs —
//! reset every timestamp to the save moment and re-deflated stored entries,
//! which matters for DLP/AV heuristics and for any tooling that diffs
//! containers. The reference implementation is the Slides patcher (#2041).
//!
//! A save with no semantic change hands back the original bytes unchanged. A
//! modified package is never claimed to be byte-identical to the original as a
//! whole: the central directory and end records are re-emitted (using ZIP64
//! records when counts or offsets require them), while untouched member
//! payloads, their metadata and their order are preserved. Rewritten members
//! keep their source compression method, timestamp and unix mode.
//!
//! Two shapes of the same rewrite are exposed:
//!
//! - [`rewrite_package`] / [`rewrite_package_editing`]: the caller names the
//!   parts it may change and answers `None` for the ones it leaves alone
//!   (Docs, Slides).
//! - [`read_entries`] / [`write_package`]: the caller hands back the whole
//!   container as `(name, bytes)`. An entry whose bytes still match the source
//!   is copied raw, a name missing from the list is a deletion and a name the
//!   source did not have is an addition (Sheets passthrough).
//!
//! The read helpers ([`part_names`], [`read_part_bytes`], [`read_part_text`])
//! are the other half of the package-level save path.
//!
//! Container order is the writer's order: entries come back in the order the
//! source had them, and new entries are appended, never interleaved.

mod edits;
mod read;
mod write;

pub use edits::PackageEdits;
pub use read::{part_names, read_entries, read_part_bytes, read_part_text};
pub use write::{rewrite_package, rewrite_package_editing, write_package};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
