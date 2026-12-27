//! Partner-plan quota policy resolution (#4655).
//!
//! Defines one structured quota schema for platform plans and partner offer
//! revisions, validates partner limits against finite platform safety
//! ceilings, pins immutable offer-revision snapshots to customer contracts and
//! resolves runtime limits with fail-closed precedence.

pub mod ceilings;
pub mod fixture;
pub mod registry;
pub mod resolver;
pub mod snapshot;
pub mod store;
mod types;

#[cfg(test)]
mod tests;

pub use ceilings::*;
pub use fixture::*;
pub use registry::*;
pub use resolver::*;
pub use snapshot::*;
pub use store::*;
pub use types::*;
