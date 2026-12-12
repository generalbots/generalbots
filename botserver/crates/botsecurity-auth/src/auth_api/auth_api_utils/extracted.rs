//! Structured credential fields read from a request.
//!
//! The fields are the transport shape of one identity rule (see
//! `extraction.rs`): `Authorization: Bearer` is canonical, the cookie is the
//! documented fallback the browser cannot put in a header. `credentials_in_order`
//! is the single place that decides the precedence the middleware applies.

use crate::auth_api::config::AuthConfig;
use axum::body::Body;
use tracing::{debug, warn};
use uuid::Uuid;

use super::extraction::{
    authorization_scheme, extract_bot_id_from_request, extract_cookie_token, extract_query_token,
};
use super::tokens::basic_password_as_token;

pub struct ExtractedAuthData {
    pub api_key: Option<String>,
    pub bearer_token: Option<String>,
    pub query_token: Option<String>,
    /// `gb-access-token` (or the legacy `session_id`) cookie value.
    pub cookie_token: Option<String>,
    pub bot_id: Option<Uuid>,
}

impl ExtractedAuthData {
    pub fn from_request(request: &axum::http::Request<Body>, config: &AuthConfig) -> Self {
        let api_key = request
            .headers()
            .get(&config.api_key_header)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        let raw_auth = request
            .headers()
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());

        if let Some(auth) = raw_auth {
            // Only the scheme is logged: no part of the credential itself.
            debug!(
                "Authorization header present, scheme {}",
                authorization_scheme(auth)
            );
        } else {
            // An absent Authorization header is the normal case for anonymous
            // traffic on public endpoints (/health, /ws, /api/bot/public, the
            // pre-login desktop calls). The authorization decision is made
            // below, so this is diagnostic only and must not be a warning.
            debug!(
                "No Authorization header found in request to {}",
                request.uri().path()
            );
        }

        // Native clients (calendar, mail) authenticate with HTTP Basic, which
        // has no field for a bearer token. The password field carries the token
        // so those clients reach the same verified path as `Bearer`. The token
        // is still validated below; only the transport is widened.
        let basic_token: Option<String> = raw_auth.and_then(basic_password_as_token);

        let bearer_token: Option<String> = basic_token.or_else(|| raw_auth.and_then(|s| {
            // Try exact prefix first
            if let Some(token) = s.strip_prefix(&config.bearer_prefix) {
                return Some(token.to_string());
            }
            // Case-insensitive fallback for proxies that normalize header values.
            // `get` keeps the slice on a character boundary, so a header that is
            // not ASCII cannot panic the request path.
            let prefix_len = config.bearer_prefix.len();
            if let Some(head) = s.get(..prefix_len) {
                if head.eq_ignore_ascii_case(&config.bearer_prefix) {
                    return Some(s[prefix_len..].to_string());
                }
            }
            warn!(
                "Authorization header present but failed to extract bearer token. Prefix expected: '{}', scheme received: {}",
                config.bearer_prefix,
                authorization_scheme(s),
            );
            None
        }));

        let query_token = extract_query_token(request);
        let cookie_token = extract_cookie_token(request, config);

        // `X-User-ID` is caller-supplied and therefore NOT a credential
        // (#2122). It is only ever logged, for correlation with the internal
        // `api.exec` executor; identity comes exclusively from a verified
        // API key, bearer/JWT or session above.
        if let Some(correlation) = request
            .headers()
            .get("X-User-ID")
            .and_then(|v| v.to_str().ok())
        {
            debug!(
                "Ignoring X-User-ID correlation header '{}': not an authentication source",
                botlib::text::truncate_at_char_boundary(correlation, 36)
            );
        }

        let bot_id = extract_bot_id_from_request(request, config);

        Self {
            api_key,
            bearer_token,
            query_token,
            cookie_token,
            bot_id,
        }
    }

    /// The credentials to try, canonical first, as `(source, token)` pairs.
    ///
    /// The provider chain walks this list in order and stops at the first
    /// verified identity, so an explicit `Authorization` header wins over the
    /// cookie a page happens to carry, while a stale header cannot lock a
    /// cookie-authenticated browser out.
    /// True when the request carries at least one non-empty credential.
    ///
    /// A request with none cannot authenticate, so the middleware rejects it
    /// immediately instead of walking every provider and resolving a tenant
    /// scope for an anonymous caller (#3335).
    pub fn has_credential(&self) -> bool {
        let non_empty = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .is_some_and(|value| !value.is_empty())
        };
        non_empty(&self.api_key) || !self.credentials_in_order().is_empty()
    }

    pub fn credentials_in_order(&self) -> Vec<(&'static str, String)> {
        [
            ("Authorization header", self.bearer_token.as_ref()),
            ("token query parameter", self.query_token.as_ref()),
            ("gb-access-token cookie", self.cookie_token.as_ref()),
        ]
        .into_iter()
        .filter_map(|(source, token)| {
            token
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(|value| (source, value.to_string()))
        })
        .collect()
    }
}
