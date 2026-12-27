//! Products-owned partner plan quota attachment (#4655).
//!
//! Commerce offers publish immutable `PublishedOfferRevision` rows. Partner
//! plans carry a structured quota policy snapshot alongside that revision so
//! checkout can pin the accepted revision's limits without rewriting the
//! commerce pricing model.

pub mod binding;
pub mod fixture;

#[cfg(test)]
mod tests;

pub use binding::*;
pub use fixture::*;
