use axum::body::Body;
use tracing::{debug, warn};

use super::auth_api_utils::{is_jwt_format, validate_session_sync, ExtractedAuthData};
use super::config::AuthConfig;
use super::error::AuthError;
use super::types::AuthenticatedUser;
use crate::auth_provider::AuthProviderRegistry;

/// Resolves one bearer-equivalent credential to an identity.
///
/// JWT-shaped values go to the provider chain first (local JWT, SaaS/cloud JWT,
/// Zitadel); anything it rejects — and anything that is not a JWT, i.e. an
/// opaque suite session token — is then looked up in the session store. Every
/// transport (header, `?token=`, `gb-access-token` cookie) runs through this one
/// function, so the cookie fallback is exactly as strict as the header (#3313).
async fn identity_from_credential(
    token: &str,
    registry: &AuthProviderRegistry,
) -> Result<AuthenticatedUser, AuthError> {
    debug!("Authenticating bearer-equivalent token (length={})", token.len());

    if is_jwt_format(token) {
        match registry.authenticate_token(token).await {
            Ok(user) => return Ok(user),
            Err(error) => {
                debug!(
                    "JWT authentication failed: {error:?}, falling back to session validation"
                );
            }
        }
    } else {
        debug!("Token is not JWT format, treating as session ID");
    }

    validate_session_sync(token)
}

pub async fn authenticate_with_extracted_data(
    data: ExtractedAuthData,
    config: &AuthConfig,
    registry: &AuthProviderRegistry,
) -> Result<AuthenticatedUser, AuthError> {
    // A presented API key is a claim of identity in its own right: it is either
    // verified by a provider or the request is rejected. It is never silently
    // replaced by a weaker credential (GHSA-jvq2).
    if let Some(key) = data.api_key {
        let mut user = registry.authenticate_api_key(&key).await?;
        if let Some(bid) = data.bot_id {
            user = user.with_authorized_bot(bid);
        }
        return Ok(user);
    }

    let mut last_error = None;
    for (source, token) in data.credentials_in_order() {
        match identity_from_credential(&token, registry).await {
            Ok(mut user) => {
                debug!(
                    "Credential from the {source} identified user {}",
                    user.user_id
                );
                if let Some(bid) = data.bot_id {
                    user = user.with_authorized_bot(bid);
                }
                return Ok(user);
            }
            Err(error) => {
                warn!("Credential from the {source} rejected: {error:?}");
                last_error = Some(error);
            }
        }
    }

    if !config.require_auth {
        // Single-user desktop install (`no_security=true`): no directory
        // account exists, but the local OS user owns the instance. Handlers
        // get an explicit local principal instead of an anonymous visitor so
        // token-less writes (Drive uploads, #1840) have a real identity.
        return Ok(AuthenticatedUser::desktop_local());
    }

    Err(last_error.unwrap_or(AuthError::MissingToken))
}

pub async fn extract_user_with_providers(
    request: &axum::http::Request<Body>,
    config: &AuthConfig,
    registry: &AuthProviderRegistry,
) -> Result<AuthenticatedUser, AuthError> {
    let extracted = ExtractedAuthData::from_request(request, config);
    authenticate_with_extracted_data(extracted, config, registry).await
}
