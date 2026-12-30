//! Port of `botui/ui/suite/tests/issue_3779_mail_restored_attachment_offline.js` (#3779).
//!
//! Runs the restored-attachment state machine (shared pending list, durable
//! draft snapshot, outgoing payload and unavailable-placeholder refusal) in a
//! pure Rust model. The shipped modules are pinned with source checks.

#[cfg(test)]
#[path = "issue_3779/tests.rs"]
mod tests;
