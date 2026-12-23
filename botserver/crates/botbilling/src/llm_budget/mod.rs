//! LLM token/spend allowance, reservation and durable usage ledger (#4647).
//!
//! The catalog fields live on `PlanLimits`; the pure decision is in `policy`
//! and the atomic PostgreSQL ledger is in `store`. Every platform-funded turn
//! reserves before the provider call, settles real provider usage after it,
//! and releases the reservation on failure. BYOK and user-subscription calls
//! are recorded but never consume the platform allowance.

pub mod policy;
pub mod store;

pub use policy::*;
pub use store::*;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
