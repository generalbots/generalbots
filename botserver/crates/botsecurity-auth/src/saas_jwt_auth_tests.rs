//! Tests for the SaaS JWT provider's identity derivation (#3210 follow-up).
//!
//! The provider decides which `users.id` a cloud-login token names, so it has to
//! derive the same id every other transport derives. These tests pin it against
//! `botsecurity_core::canonical_identity` rather than against a private copy of
//! the rule — a copy is exactly what let the sockets and REST drift apart.
//!
//! `verify_hs256_jwt` already trims the `sub` claim, so the padded/unpadded case
//! below also pins that the two layers agree instead of each normalising its own
//! way.

use super::SaasJwtAuthProvider;
use crate::auth_provider::AuthProvider;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use botsecurity_core::canonical_identity::canonical_user_id;
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;

/// Secret shared by these tests and the provider instance they build.
const SECRET: &str = "saas-jwt-auth-test-only-secret";

/// `uuid.uuid5(NAMESPACE_DNS, "zitadel:380726576955786242")`, computed with
/// Python — the same `users.id` `botsecurity-core` and `botsheet` pin.
const ZITADEL_USER_ID: &str = "7abd9115-8b4c-5fda-a77c-249563796719";

/// `uuid.uuid5(NAMESPACE_DNS, "zitadel:123")`, computed with Python.
const NUMERIC_USER_ID: &str = "c40ef278-b009-5431-8179-8622d5de257a";

fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Mints an HS256 token the way `botcloud::api::handle_login` does.
fn token(sub: &str) -> String {
    token_with_bot(sub, None)
}

fn token_with_bot(sub: &str, bot_id: Option<uuid::Uuid>) -> String {
    let header = b64url(br#"{"alg":"HS256","typ":"JWT"}"#);
    let mut claims = json!({
        "sub": sub,
        "email": "ana@example.com",
        "exp": chrono::Utc::now().timestamp() + 3600,
    });
    if let Some(bot_id) = bot_id {
        claims["bot_id"] = json!(bot_id);
    }
    let payload = b64url(claims.to_string().as_bytes());
    let signing_input = format!("{header}.{payload}");
    let mut mac = match Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()) {
        Ok(mac) => mac,
        Err(_) => return String::new(),
    };
    mac.update(signing_input.as_bytes());
    format!("{signing_input}.{}", b64url(&mac.finalize().into_bytes()))
}

#[tokio::test]
async fn a_directory_subject_resolves_to_the_canonical_users_id() {
    let provider = SaasJwtAuthProvider::new(SECRET);
    let authenticated = provider.authenticate(&token("380726576955786242")).await;

    // The provider must name the id the whole server stores for this subject.
    assert_eq!(
        authenticated
            .as_ref()
            .ok()
            .map(|user| user.user_id.to_string()),
        Some(ZITADEL_USER_ID.to_string()),
        "a valid, signed token must authenticate"
    );
    assert_eq!(
        authenticated
            .as_ref()
            .ok()
            .and_then(|user| user.email.as_deref()),
        Some("ana@example.com")
    );
}

#[tokio::test]
async fn a_whitespace_padded_subject_names_the_same_user() {
    let provider = SaasJwtAuthProvider::new(SECRET);
    let padded = provider
        .authenticate(&token(" 123 "))
        .await
        .ok()
        .map(|user| user.user_id);
    let plain = provider
        .authenticate(&token("123"))
        .await
        .ok()
        .map(|user| user.user_id);

    // One person, one id — whichever spelling the claim arrived in.
    assert_eq!(padded, plain);
    // …and it is the shared derivation's id, not this provider's own variant.
    assert_eq!(plain, canonical_user_id("123"));
    assert_eq!(
        plain.map(|id| id.to_string()),
        Some(NUMERIC_USER_ID.to_string())
    );
}

/// #3642 — only a signed `bot_id` claim selects the current bot. A caller
/// cannot get that scope by setting the `X-Bot-ID` header.
#[tokio::test]
async fn a_signed_bot_claim_sets_the_current_bot_scope() {
    let provider = SaasJwtAuthProvider::new(SECRET);
    let bot_id = uuid::Uuid::new_v4();

    let scoped = provider
        .authenticate(&token_with_bot("123", Some(bot_id)))
        .await
        .expect("valid signed token");
    assert_eq!(scoped.current_bot_id, Some(bot_id));

    let unscoped = provider
        .authenticate(&token("123"))
        .await
        .expect("valid signed token");
    assert_eq!(
        unscoped.current_bot_id, None,
        "a token without a bot claim must not carry a bot scope"
    );
}
