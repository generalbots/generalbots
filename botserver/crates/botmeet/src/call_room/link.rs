//! Signed, expiring call links (#3151).
//!
//! A call link is the same HMAC construction as the meeting token
//! (`token::sign_json`), but signed with a **derived** secret so a meeting
//! token can never be replayed as a call link and vice versa. The claims name
//! the room, the call and the exact caller together with the role the link
//! grants; verifying binds all three, so a link issued for room A / user U
//! cannot open room B or answer for another person.
//!
//! Guests are people with a link who are **not** room members. The link proves
//! the host invited them; it never grants room history.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::sync::OnceLock;

use crate::conversation_errors::ConversationError;
use crate::token;

use super::types::{CallRole, CALL_LINK_TTL_SECS};

type HmacSha256 = Hmac<Sha256>;

const LINK_KIND: &str = "meet_call_link";
/// Domain separator: the call-link key is not the meeting-token key.
const LINK_KEY_DOMAIN: &[u8] = b"generalbots:botmeet:call-link:v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallLinkClaims {
    pub v: u8,
    /// `meet_call_link` — refuses a token minted for another purpose.
    pub kind: String,
    /// Conversation (room/channel) the call belongs to.
    pub room: String,
    pub call: String,
    /// The only user the link is valid for.
    pub user: String,
    pub role: String,
    pub exp: i64,
}

/// Signing key derived from the process meeting-token secret.
pub fn link_secret() -> &'static [u8] {
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    KEY.get_or_init(|| {
        let base = token::signing_secret();
        let mut mac = match HmacSha256::new_from_slice(base) {
            Ok(mac) => mac,
            Err(error) => {
                log::error!("meet calls: call-link key derivation failed: {error}");
                return base.to_vec();
            }
        };
        mac.update(LINK_KEY_DOMAIN);
        mac.finalize().into_bytes().to_vec()
    })
}

/// Issue a link with an explicit clock and secret (used by tests).
pub fn issue_at(
    room: &str,
    call: &str,
    user: &str,
    role: CallRole,
    ttl_secs: i64,
    now: i64,
    secret: &[u8],
) -> Result<String, ConversationError> {
    let claims = CallLinkClaims {
        v: 1,
        kind: LINK_KIND.to_string(),
        room: room.to_string(),
        call: call.to_string(),
        user: user.to_string(),
        role: role.as_str().to_string(),
        exp: now.saturating_add(ttl_secs),
    };
    let value = serde_json::to_value(&claims).map_err(|error| {
        log::error!("meet calls: call-link claim encode failed: {error}");
        ConversationError::Internal
    })?;
    token::sign_json(&value, secret).map_err(|error| {
        log::error!("meet calls: call-link signing failed: {error}");
        ConversationError::Internal
    })
}

/// Issue a link for a real call with the process key.
pub fn issue(
    room: uuid::Uuid,
    call: uuid::Uuid,
    user: uuid::Uuid,
    role: CallRole,
) -> Result<(String, chrono::DateTime<Utc>), ConversationError> {
    let now = Utc::now().timestamp();
    let token = issue_at(
        &room.to_string(),
        &call.to_string(),
        &user.to_string(),
        role,
        CALL_LINK_TTL_SECS,
        now,
        link_secret(),
    )?;
    let expires_at = chrono::DateTime::from_timestamp(now.saturating_add(CALL_LINK_TTL_SECS), 0)
        .unwrap_or_else(Utc::now);
    Ok((token, expires_at))
}

/// Verify a link against the room, call and caller presenting it.
pub fn verify_for(
    token_value: &str,
    room: &str,
    call: &str,
    user: &str,
    secret: &[u8],
    now: i64,
) -> Result<CallLinkClaims, ConversationError> {
    let value = token::verify_json(token_value, secret, now).map_err(|error| match error {
        token::TokenError::Expired => ConversationError::CallLinkExpired,
        other => {
            log::warn!("meet calls: call-link refused: {other}");
            ConversationError::InvalidCallLink
        }
    })?;
    let claims: CallLinkClaims =
        serde_json::from_value(value).map_err(|_| ConversationError::InvalidCallLink)?;
    if claims.kind != LINK_KIND || !is_known_role(&claims.role) {
        return Err(ConversationError::InvalidCallLink);
    }
    if claims.room != room || claims.call != call || claims.user != user {
        return Err(ConversationError::InvalidCallLink);
    }
    Ok(claims)
}

fn is_known_role(raw: &str) -> bool {
    matches!(raw, "host" | "member" | "guest")
}

/// Verify against the process key and the current clock.
pub fn verify(
    token_value: &str,
    room: uuid::Uuid,
    call: uuid::Uuid,
    user: uuid::Uuid,
) -> Result<CallLinkClaims, ConversationError> {
    verify_for(
        token_value,
        &room.to_string(),
        &call.to_string(),
        &user.to_string(),
        link_secret(),
        Utc::now().timestamp(),
    )
}

/// Stable debug fingerprint for logs: length + a non-reversible prefix hash.
/// A join link is a credential: the token itself never reaches a log line.
pub fn fingerprint(token_value: &str) -> String {
    let mut mac = match HmacSha256::new_from_slice(b"generalbots:call-link:fingerprint") {
        Ok(mac) => mac,
        Err(_) => return format!("len:{}", token_value.len()),
    };
    mac.update(token_value.as_bytes());
    let digest = mac.finalize().into_bytes();
    URL_SAFE_NO_PAD.encode(&digest[..6])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &[u8] = b"call-link-test-secret";
    const ROOM: &str = "11111111-1111-1111-1111-111111111111";
    const CALL: &str = "22222222-2222-2222-2222-222222222222";
    const USER: &str = "33333333-3333-3333-3333-333333333333";

    #[test]
    fn roundtrip_carries_room_call_caller_and_role() {
        let token = issue_at(ROOM, CALL, USER, CallRole::Guest, 900, 1000, SECRET)
            .expect("issue call link");
        let claims = verify_for(&token, ROOM, CALL, USER, SECRET, 1001).expect("verify");
        assert_eq!(claims.room, ROOM);
        assert_eq!(claims.call, CALL);
        assert_eq!(claims.user, USER);
        assert_eq!(claims.role, "guest");
        assert_eq!(claims.exp, 1900);
    }

    #[test]
    fn link_is_scoped_to_room_call_and_caller() {
        let token = issue_at(ROOM, CALL, USER, CallRole::Member, 900, 1000, SECRET)
            .expect("issue call link");
        let other_room = "44444444-4444-4444-4444-444444444444";
        let other_user = "55555555-5555-5555-5555-555555555555";
        assert_eq!(
            verify_for(&token, other_room, CALL, USER, SECRET, 1001),
            Err(ConversationError::InvalidCallLink)
        );
        assert_eq!(
            verify_for(&token, ROOM, other_room, USER, SECRET, 1001),
            Err(ConversationError::InvalidCallLink)
        );
        assert_eq!(
            verify_for(&token, ROOM, CALL, other_user, SECRET, 1001),
            Err(ConversationError::InvalidCallLink)
        );
    }

    #[test]
    fn expired_link_is_a_distinct_typed_error() {
        let token = issue_at(ROOM, CALL, USER, CallRole::Guest, 900, 1000, SECRET)
            .expect("issue call link");
        assert!(verify_for(&token, ROOM, CALL, USER, SECRET, 1899).is_ok());
        assert_eq!(
            verify_for(&token, ROOM, CALL, USER, SECRET, 1900),
            Err(ConversationError::CallLinkExpired)
        );
    }

    #[test]
    fn another_secret_or_a_meeting_token_never_verifies() {
        let token = issue_at(ROOM, CALL, USER, CallRole::Guest, 900, 1000, SECRET)
            .expect("issue call link");
        assert_eq!(
            verify_for(&token, ROOM, CALL, USER, b"other-secret", 1001),
            Err(ConversationError::InvalidCallLink)
        );
        // A meeting token is signed with the undivided process key.
        let meeting = crate::token::issue_at(ROOM, USER, 900, 1000, SECRET).expect("meeting");
        assert_eq!(
            verify_for(&meeting, ROOM, CALL, USER, SECRET, 1001),
            Err(ConversationError::InvalidCallLink)
        );
        assert_eq!(
            verify_for("not-a-token", ROOM, CALL, USER, SECRET, 1001),
            Err(ConversationError::InvalidCallLink)
        );
    }

    #[test]
    fn tampered_payload_is_refused() {
        let token = issue_at(ROOM, CALL, USER, CallRole::Guest, 900, 1000, SECRET)
            .expect("issue call link");
        let (payload, signature) = token.split_once('.').expect("split token");
        let decoded = URL_SAFE_NO_PAD.decode(payload).expect("decode payload");
        let source = String::from_utf8(decoded).expect("utf8 payload");
        let forged = source.replacen(ROOM, CALL, 1);
        let forged_token = format!("{}.{signature}", URL_SAFE_NO_PAD.encode(forged.as_bytes()));
        assert_eq!(
            verify_for(&forged_token, ROOM, CALL, USER, SECRET, 1001),
            Err(ConversationError::InvalidCallLink)
        );
    }

    #[test]
    fn fingerprint_never_contains_the_token() {
        let token = issue_at(ROOM, CALL, USER, CallRole::Guest, 900, 1000, SECRET)
            .expect("issue call link");
        let shown = fingerprint(&token);
        assert!(!shown.contains(&token));
        assert!(shown.len() <= 16);
    }
}
