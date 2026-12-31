//! Central organization entitlement policy (#4651).
//!
//! Plan identity comes from the explicit `billing_recurring.plan_key` column;
//! free-text descriptions and amounts are only accepted as a tightly validated
//! legacy fallback and ambiguous/unknown contracts are rejected. Every
//! creation path can ask the same module for the organization plan, compare
//! the current count (plus in-flight reservations) against the catalog limits
//! and receive an actionable upgrade error.

mod policy;
mod reconcile;
mod store;

#[cfg(test)]
mod tests;

pub use policy::*;
pub use reconcile::*;
pub use store::*;

#[cfg(test)]
mod partner_reconcile_tests;
