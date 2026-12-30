//! Port of `botui/ui/suite/tests/issue_3778_docs_mail_merge_offline.js` (#3778).
//!
//! The original test runs `webtest-docs-forms/12_merge_dialog.js`, which loads
//! the shipped `64_forms_dialog_merge.js` and `61_forms_merge.js` modules into
//! a tiny DOM. This port keeps the same CSV parser, mapping, preview, merge
//! and reopen contracts in a small Rust model plus static source checks.

#[cfg(test)]
#[path = "docs_mail_merge/tests.rs"]
mod tests;
