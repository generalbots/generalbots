//! SaaS cloud-JWT authentication provider.
//!
//! The cloud login flow (`botcloud::api::handle_login`) mints HS256 JWTs
//! signed with the persisted `saas_jwt_secret` carrying `sub`/`email`/
//! `org_id`/`branch_id` claims (issue #736). These tokens have no
//! `iss`/`aud`/`token_type` claims, so the generic `LocalJwtAuthProvider`
//! (which enforces them) rejects them — the suite middleware then degraded
//! every cloud-authenticated request to an anonymous "session-user",
//! leaving XRM/Drive apps scoped to a random default branch. This provider
//! validates the SaaS JWT signature + expiry, then consults the shared
//! revocation blacklist by `jti` so a logged-out token is rejected on the
//! very next request (issue #2631).
//!
//! #2112 — the verification itself lives in
//! [`botsecurity_core::verified_jwt`], the same function the tenant resolver
//! uses, so the login path and every `*_from_claims` helper agree on the
//! secret, algorithm and expiry rules.

use crate::auth::{AuthError, AuthenticatedUser, Role};
use crate::auth_provider::AuthProvider;
use crate::jwt::revocation::{blacklist_verdict, global_blacklist, BlacklistVerdict};
use async_trait::async_trait;
use botsecurity_core::canonical_identity;
use botsecurity_core::verified_jwt::verify_hs256_jwt;

pub struct SaasJwtAuthProvider {
    secret: String,
}

impl SaasJwtAuthProvider {
    pub fn new(secret: impl Into<String>) -> Self {
        Self {
            secret: secret.into(),
        }
    }
}

#[async_trait]
impl AuthProvider for SaasJwtAuthProvider {
    fn name(&self) -> &str {
        "saas-jwt"
    }

    fn priority(&self) -> i32 {
        50
    }

    fn is_enabled(&self) -> bool {
        !self.secret.is_empty()
    }

    fn supports_token_type(&self, token: &str) -> bool {
        token.split('.').count() == 3
    }

    async fn authenticate(&self, token: &str) -> Result<AuthenticatedUser, AuthError> {
        log::debug!("saas-jwt provider validating token");
        let claims = verify_hs256_jwt(token, &self.secret).map_err(|reason| {
            log::warn!("saas-jwt token rejected: {reason}");
            AuthError::InvalidToken
        })?;

        // #2631 — signature + exp alone let a stolen, logged-out token live
        // for seven days. The shared store is the same one logout writes to.
        let verdict = match claims.jti.as_deref() {
            Some(jti) => blacklist_verdict(Some(jti), global_blacklist().contains(jti).await),
            None => blacklist_verdict(None, false),
        };
        if verdict.is_rejected() {
            log::warn!("saas-jwt token rejected: jti is on the revocation blacklist");
            return Err(AuthError::InvalidToken);
        }
        if verdict == BlacklistVerdict::MissingJti {
            log::warn!("saas-jwt token carries no jti (pre-#2631); it cannot be revoked until exp");
        }

        // The `users.id` of the subject — the one derivation every transport
        // uses (`botsecurity_core::canonical_identity`), so this provider, the
        // session cache and the office sockets name the same person. A local copy
        // here is what let them drift (#3210). The verifier already trimmed the
        // claim and refused an empty one, so `None` is unreachable; it still fails
        // closed instead of inventing an id.
        let user_id =
            canonical_identity::canonical_user_id(&claims.sub).ok_or(AuthError::InvalidToken)?;
        let email = claims.email.unwrap_or_else(String::new);
        let username = email.split('@').next().unwrap_or("user").to_string();

        let mut user = AuthenticatedUser::new(user_id, username)
            .with_email(email)
            .with_role(Role::User);

        if let Some(org) = claims.org_id {
            user = user.with_organization(org);
        }

        // #3642 — a bot id is a scope, not a credential. Only the signed
        // `bot_id` claim of the short-lived `api.exec` assertion may select the
        // current bot; the caller-supplied `X-Bot-ID` header is not trusted.
        if let Some(bot_id) = claims.bot_id {
            user = user.with_current_bot(bot_id);
        }

        Ok(user)
    }

    async fn authenticate_api_key(&self, _api_key: &str) -> Result<AuthenticatedUser, AuthError> {
        Err(AuthError::InvalidApiKey)
    }
}

#[cfg(test)]
#[path = "saas_jwt_auth_tests.rs"]
mod saas_jwt_auth_tests;
