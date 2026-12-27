//! Provider/partner plan quota integration (#4655).
//!
//! Bridges `botbilling::partner_quota` into the delegated provider workspace:
//! offer publication validation, immutable revision snapshots, contract
//! activation pinning, operator audit visibility and deterministic fixtures.

pub mod activation;
pub mod fixture;
pub mod publish;

#[cfg(test)]
mod tests;

pub use activation::*;
pub use fixture::*;
pub use publish::*;
