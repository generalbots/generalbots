//! Resumable signup attempt model, storage and stage execution (#4230).

pub mod model;
mod rules;
mod hardening;
mod allocation;
mod cleanup;
mod cleanup_sql;
mod directory;
mod provision;
mod response;
mod store;
mod store_address;
mod store_create;

pub use model::*;
pub use rules::*;
pub use hardening::*;
pub use cleanup::{
    sweep_provisional_cleanup, sweep_unverified_signup_cleanup, SweepSummary,
};
pub(crate) use allocation::*;
pub(crate) use cleanup::{
    cleanup_directory_identity_for_attempt, cleanup_provisional_resources_in_tx,
    cleanup_provisional_resources_standalone, expire_attempt_cleanup_aware,
    spawn_directory_cleanup_if_due,
};
pub(crate) use directory::*;
pub(crate) use provision::*;
pub(crate) use response::*;
pub(crate) use store::*;
pub(crate) use store_create::*;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod capacity_tests;

#[cfg(test)]
mod owner_membership_tests;
