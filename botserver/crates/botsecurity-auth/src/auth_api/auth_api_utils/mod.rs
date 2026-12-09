//! Credential extraction and token validation helpers.
//!
//! The identity rule these helpers implement is documented at the top of
//! `extraction`: `Authorization: Bearer` is canonical, the `gb-access-token`
//! cookie is the documented fallback (#3313).
//!
//! Split by responsibility: `extraction` (request fields and cookies),
//! `tokens` (API keys, JWTs and sessions) and `extracted` (the structured
//! credential view used by the provider chain).

mod extracted;
mod extraction;
mod tokens;

pub use extracted::ExtractedAuthData;
pub use extraction::{
    authorization_scheme, extract_bot_id_from_request, extract_cookie_token,
    extract_query_token, extract_session_from_cookies, extract_user_from_request,
    ACCESS_TOKEN_COOKIE,
};
pub use tokens::{basic_password_as_token, is_jwt_format, validate_session_sync};

#[cfg(test)]
pub(crate) use tokens::validate_bearer_token_sync;
