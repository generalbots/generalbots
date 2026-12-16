//! Typed commercial context shared by cloud, products, billing and XRM (#4225).

pub use crate::commercial_policy::authorize_operation;
pub use crate::commercial_resolver::{
    has_multiple_active_sellers, resolve_commercial_context, CommercialRequest,
};
pub use crate::commercial_types::*;

#[cfg(test)]
#[path = "commercial_tests.rs"]
mod commercial_tests;
