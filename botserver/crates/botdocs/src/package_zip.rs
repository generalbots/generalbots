//! Container-faithful zip rewrite for the DOCX patchers (#3266).
//!
//! The rewriter itself lives in `botcore::office_zip`, so Sheets, Docs and
//! Slides share one implementation of the contract #3266 asks for: a part the
//! caller does not replace is copied as **raw compressed data** — payload,
//! compression method, modification time, unix mode, name encoding and position
//! in the container all survive exactly — and only a target part is
//! decompressed, edited and re-emitted, keeping the source entry's compression
//! method, timestamp and mode. The archive comment is carried over.
//!
//! The old DOCX writer re-packed every entry with
//! `SimpleFileOptions::default().compression_method(Deflated)`, which reset
//! every timestamp to the save moment, re-deflated stored parts and dropped the
//! unix modes and the archive comment.

pub(crate) use botcore::office_zip::rewrite_package;
