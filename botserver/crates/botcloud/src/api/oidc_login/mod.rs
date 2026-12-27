//! Cloud OIDC login start/callback endpoints (#4593).
//!
//! The signed state, browser-binding nonce, PKCE verifier and ID-token
//! validation primitives live in `botsecurity_auth::oidc_login`. This module
//! owns provider runtime configuration (metadata + Vault secret), strict code
//! exchange, verified account linking, audit records, and Cloud↔Suite session
//! hand-off using the same Cloud JWT/cookie contract as password login.

use super::*;

mod account;
mod audit;
mod callback;
mod config;
mod exchange;
mod flow;
mod session;
mod start;

pub(crate) use callback::handle_oidc_callback;
pub(crate) use start::handle_oidc_start;

#[cfg(test)]
mod tests;
