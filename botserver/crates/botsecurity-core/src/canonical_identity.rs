//! Canonical identity of a directory subject — the `users.id` derivation.
//!
//! A Zitadel subject is a decimal string (`380726576955786242`), not a UUID,
//! while the column that names a person everywhere else is one: `users.id`,
//! `canvas.created_by`, `sheet` ACL grants, `undo` history keys. Every transport
//! that receives a subject therefore has to fold it into the *same* UUID, or the
//! REST handler and the socket for one person address two different actors.
//!
//! The derivation used to be copied into each of those transports — the SaaS JWT
//! provider (`botsecurity-auth/src/saas_jwt_auth.rs`), the four office
//! collaboration sockets (`botsheet`, `botdocs`, `botslides`, `botcanvas`) and
//! the login role resolver (`botcoredirectory`). Five copies of a one-line rule
//! are five chances to drift, and they did: the sockets returned the raw claim
//! while REST returned the derived id (#3210). This module is the single home;
//! callers map [`canonical_user_id`] into their own refusal type.

use uuid::Uuid;

/// Seed prefix folded into the DNS namespace for subjects that are not UUIDs.
///
/// The exact string is part of the persisted identity: changing it would rename
/// every directory user in `users`. Tests pin the resulting UUID rather than the
/// prefix, so this constant documents the seed without being a second source.
pub const ZITADEL_SEED_PREFIX: &str = "zitadel:";

/// The canonical `users.id` for an identity subject.
///
/// * a trimmed subject that is already a UUID is that UUID — a directory that
///   issues UUID subjects must not acquire a second identity;
/// * any other non-empty subject becomes
///   `UUIDv5(NAMESPACE_DNS, "zitadel:{subject}")`, deterministic across
///   processes, restarts and transports;
/// * an empty or blank subject is `None` — it names no principal, and callers
///   must refuse rather than invent one (a canonical id is grantable).
///
/// Surrounding whitespace is ignored: a claim with a trailing newline must not
/// fork the identity from the same subject without it.
pub fn canonical_user_id(subject: &str) -> Option<Uuid> {
    let trimmed = subject.trim();
    if trimmed.is_empty() {
        return None;
    }
    match Uuid::parse_str(trimmed) {
        Ok(uuid) => Some(uuid),
        Err(_) => Some(Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("{ZITADEL_SEED_PREFIX}{trimmed}").as_bytes(),
        )),
    }
}

#[cfg(test)]
#[path = "canonical_identity_tests.rs"]
mod canonical_identity_tests;
