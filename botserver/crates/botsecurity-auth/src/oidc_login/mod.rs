//! Cloud login OpenID Connect primitives (#4593).
//!
//! Provider endpoints, signed single-use flow state with browser binding and
//! PKCE, and strict ID-token validation against cached JWKS. The HTTP
//! handlers, Vault secret reads and database account linking live in
//! `botcloud`; keeping these security decisions here gives deterministic
//! offline tests without a server, browser or external provider.

mod id_token;
mod provider;
mod state;

pub use id_token::{
    jwks_uri, keys_from_jwks, verify_id_token, verify_id_token_with_key,
    IdTokenExpectations, OidcTokenError, VerifiedOidcIdentity,
};
pub use provider::{
    build_authorization_url, jwks_endpoint, normalize_tenant, token_endpoint, OidcProvider,
    OidcProviderError,
};
pub use state::{
    clear_nonce_cookie, consume_flow_nonce, cookie_value, derive_signing_key,
    is_nonce_pending, nonce_cookie, now_secs, pkce_s256_challenge, register_nonce,
    verify_browser_nonce, FlowBindingError, FlowSigner, FlowStateError, OidcFlowState,
    FLOW_COOKIE, FLOW_COOKIE_PATH, OIDC_FLOW_TTL_SECS,
};

#[cfg(test)]
mod tests;
