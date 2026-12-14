//! #3589 — retention and disposal across primary records, copies and derived data.
//!
//! ISO/IEC 27001:2022 A.8.10 (information deletion) and A.5.33 (protection of
//! records) require more than a retention table. Each information class needs
//! an owning role, a processing purpose, the storage surfaces it may occupy, a
//! retention trigger, a deletion method, approved copy/derived rules and the
//! exceptions that suspend deletion.
//!
//! This module keeps that inventory in code and enforces the transitions that
//! must not be skipped:
//!
//! * a record inside its retention window is never disposed;
//! * an active legal hold blocks the primary record and every copy;
//! * releasing a hold re-queues the record for the next disposal run;
//! * one disposal plan reaches the primary store, exported copies, derived
//!   rows, search index, notification queue and retrieval index together;
//! * a failed surface raises a reviewed exception instead of a success claim;
//! * a tombstone survives backup restore, so a restored copy cannot reappear in
//!   search, notifications or retrieval.
//!
//! Backup copies are intentionally *not* purged by [`RetentionEnforcer::execute`].
//! Keeping an encrypted backup until its own expiry is permissible; what is not
//! permissible is restoring it as live data. [`RetentionEnforcer::filter_restored`]
//! filters those tombstones when a backup is restored.
//!
//! Disposal evidence stays minimal: class, surface count, timestamp and reason
//! code. The log never stores a record id, content, owner name or customer
//! identifier.

mod enforcer;
mod inventory;
mod types;

pub use enforcer::RetentionEnforcer;
pub(crate) use inventory::asset_for;
pub use inventory::{inventory, validate_inventory, InventoryDefect};
pub use types::*;

#[cfg(test)]
mod tests;
