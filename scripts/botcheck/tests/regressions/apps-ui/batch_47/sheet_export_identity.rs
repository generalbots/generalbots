//! Port of `botui/ui/suite/tests/issue_3780_sheet_export_identity_offline.js` (#3780).
//!
//! The original test drives `12_export.js` with deferred export responses and
//! the shipped `SheetDefaults.bindSheet` binding helpers. This port models the
//! same workbook binding generation, click-time filename capture, stale-reply
//! discard and save-notice rules, then pins the source contracts.

#[cfg(test)]
#[path = "sheet_export_identity/tests.rs"]
mod tests;
