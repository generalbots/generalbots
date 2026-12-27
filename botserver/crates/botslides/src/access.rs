//! Deck collaborator resolution (#3059).
//!
//! A shared deck lives in the storage prefix of the user who owns it, while
//! every write handler used to read and write only the caller's own prefix.
//! A collaborator therefore saw a blank deck (load created nothing) or saved a
//! private copy, and the chosen role was never consulted.
//!
//! [`resolve_deck_scope`] reads the collab grants for the deck and returns
//!   * the prefix the deck actually lives in, and
//!   * the caller's role (`owner`, `editor`, `commenter`, `viewer`, `none`).
//!
//! Grants are keyed by email (the collab layer stores `collab_user_id`), while
//! the Slides storage prefix is the user UUID, so the owner's grant is mapped
//! through both `users` and `user_email_accounts` and probed against the deck
//! path. Any failure resolves to the caller's own scope: a lookup error must
//! never widen access.

use crate::auth::SlidesUser;
use crate::storage::{load_presentation_by_id, DriveOps};
use crate::SlidesState;
use diesel::pg::PgConnection;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text as SqlText};

#[path = "access_namespace.rs"]
mod access_namespace;
use access_namespace::{caller_identities, CallerIdentities};
pub(crate) use access_namespace::{owner_namespace_candidates, resolve_owner_namespace};

#[derive(QueryableByName)]
struct GrantRow {
    #[diesel(sql_type = SqlText)]
    grantee_id: String,
    #[diesel(sql_type = SqlText)]
    role: String,
}

/// What the caller may do with a deck, and where it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckScope {
    pub storage_owner: String,
    pub role: String,
}

impl DeckScope {
    fn own(user: &SlidesUser) -> Self {
        Self {
            storage_owner: user.id.clone(),
            role: "owner".to_string(),
        }
    }

    pub fn can_read(&self) -> bool {
        matches!(
            self.role.as_str(),
            "owner" | "editor" | "commenter" | "viewer"
        )
    }

    pub fn can_write(&self) -> bool {
        matches!(self.role.as_str(), "owner" | "editor")
    }
}

/// Resolves the storage owner and the caller's role for `deck_id`.
pub async fn resolve_deck_scope<D: DriveOps>(
    state: &SlidesState<D>,
    deck_id: &str,
    user: &SlidesUser,
) -> DeckScope {
    let own = DeckScope::own(user);
    let (owner_grantee, candidates, role) = {
        let mut conn = match state.conn.get() {
            Ok(conn) => conn,
            Err(_) => return own,
        };
        let grants = diesel::sql_query(
            "SELECT grantee_id, role FROM resource_permissions \
             WHERE resource_type = 'slides' AND resource_id = $1",
        )
        .bind::<SqlText, _>(deck_id)
        .load::<GrantRow>(&mut conn);
        let grants = match grants {
            Ok(grants) => grants,
            Err(_) => return own,
        };
        let Some(owner_grant) = grants
            .iter()
            .find(|grant| grant.role.trim().eq_ignore_ascii_case("owner"))
        else {
            // Never shared: the deck belongs to the caller.
            return own;
        };
        let identities = caller_identities(&mut conn, user);
        if identities.matches(&owner_grant.grantee_id) {
            return own;
        }
        let candidates = owner_namespace_candidates(&mut conn, &owner_grant.grantee_id);
        let role = match grants.iter().find(|grant| {
            !grant.role.trim().eq_ignore_ascii_case("owner")
                && identities.matches(&grant.grantee_id)
        }) {
            Some(grant) => grant.role.trim().to_ascii_lowercase(),
            None => "none".to_string(),
        };
        (owner_grant.grantee_id.clone(), candidates, role)
    };
    let storage_owner = resolve_owner_namespace(state.drive.as_ref(), deck_id, &candidates)
        .await
        .unwrap_or_else(|| owner_grantee.trim().to_ascii_lowercase());
    DeckScope { storage_owner, role }
}

/// Resolves the deck scope, first honouring a deck that already lives under
/// the caller's own storage prefix.
///
/// Collaboration grants are keyed by the identity shape that created them
/// (email, UUID or a desktop-local id). A deck stored under the caller's own
/// prefix is theirs regardless of how the owner grant was recorded, so looking
/// there first avoids the false "Deck not found" (#3353).
pub async fn resolve_deck_scope_with_own<D: DriveOps>(
    state: &SlidesState<D>,
    deck_id: &str,
    user: &SlidesUser,
) -> DeckScope {
    if let Some(drive) = state.drive.as_ref() {
        if crate::storage::load_presentation_by_id(drive, user.owner_id(), deck_id)
            .await
            .is_ok()
        {
            return DeckScope::own(user);
        }
    }
    resolve_deck_scope(state, deck_id, user).await
}

/// Whether a caller may join the live collaboration room for `deck_id`.
///
/// The WebSocket and presence REST routes use the same grant resolution as
/// deck reads, and when storage is configured they still require the deck to
/// exist in the resolved owner's namespace. A drive-less test state keeps the
/// historical upgrade contract while production cannot join a guessed id.
pub async fn can_join_deck_collab<D: DriveOps>(
    state: &SlidesState<D>,
    deck_id: &str,
    user: &SlidesUser,
) -> bool {
    let id = deck_id.trim();
    if id.is_empty()
        || id != deck_id
        || id == "current"
        || id == "new"
        || id.contains('/')
        || id.contains('\\')
        || id.contains("..")
    {
        return false;
    }
    let Some(drive) = state.drive.as_ref() else {
        return true;
    };
    let scope = resolve_deck_scope_with_own(state, id, user).await;
    scope.can_read()
        && load_presentation_by_id(drive, &scope.storage_owner, id)
            .await
            .is_ok()
}

#[derive(QueryableByName)]
struct SharedGrantRow {
    #[diesel(sql_type = SqlText)]
    id: String,
    #[diesel(sql_type = SqlText)]
    grantee_id: String,
}

/// Decks explicitly shared with `user`, paired with the storage prefix that
/// holds them.
///
/// This is the list counterpart of [`resolve_deck_scope`]: it uses the same
/// `resource_permissions` rows and the same owner-id mapping, and only returns
/// read roles. A caller with no grant — or with an unknown role — sees none of
/// another user's decks, so a store/ACL failure cannot widen the library.
pub async fn shared_deck_namespaces<D: DriveOps>(
    state: &SlidesState<D>,
    user: &SlidesUser,
) -> Vec<(String, String)> {
    let plans = {
        let Ok(mut conn) = state.conn.get() else {
            return Vec::new();
        };
        let grants = diesel::sql_query(
            "SELECT m.resource_id AS id, o.grantee_id AS grantee_id \
             FROM resource_permissions m \
             JOIN resource_permissions o \
               ON o.resource_type = m.resource_type \
              AND o.resource_id = m.resource_id \
              AND lower(btrim(o.role)) = 'owner' \
             WHERE m.resource_type = 'slides' \
               AND lower(btrim(m.grantee_type)) = 'user' \
               AND lower(btrim(m.role)) IN ('editor', 'commenter', 'viewer') \
               AND (lower(btrim(m.grantee_id)) = lower(btrim($1)) \
                    OR lower(btrim(m.grantee_id)) = lower(btrim($2)) \
                    OR lower(btrim(m.grantee_id)) IN ( \
                        SELECT lower(btrim(u.email)) FROM users u \
                        WHERE u.id::text = $3 AND COALESCE(u.is_active, true) = true \
                        UNION \
                        SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                        WHERE uea.user_id::text = $3 AND COALESCE(uea.is_active, true) = true \
                    ))",
        )
        .bind::<SqlText, _>(&user.id)
        .bind::<SqlText, _>(&user.name)
        .bind::<SqlText, _>(&user.id)
        .load::<SharedGrantRow>(&mut conn);
        let Ok(grants) = grants else {
            return Vec::new();
        };
        grants
            .into_iter()
            .map(|grant| {
                let candidates = owner_namespace_candidates(&mut conn, &grant.grantee_id);
                (grant.id, grant.grantee_id, candidates)
            })
            .collect::<Vec<_>>()
    };
    let mut shared: Vec<(String, String)> = Vec::new();
    for (id, owner_grantee, candidates) in plans {
        if shared.iter().any(|(_, seen)| seen == &id) {
            continue;
        }
        let owner = resolve_owner_namespace(state.drive.as_ref(), &id, &candidates)
            .await
            .unwrap_or_else(|| owner_grantee.trim().to_ascii_lowercase());
        shared.push((owner, id));
    }
    shared
}

/// Records `user` as the deck owner if no owner grant exists yet.
///
/// The collab share dialog bootstraps ownership on first share, but only when
/// the deck already has a grant row; creating it at save time means a deck is
/// shareable straight from a fresh save.
pub fn ensure_deck_owner<D: DriveOps>(state: &SlidesState<D>, deck_id: &str, user: &SlidesUser) {
    let identity = if user.name.contains('@') {
        user.name.trim().to_ascii_lowercase()
    } else {
        user.id.trim().to_ascii_lowercase()
    };
    let Ok(mut conn) = state.conn.get() else {
        return;
    };
    if let Err(e) = diesel::sql_query(
        "INSERT INTO resource_permissions (resource_type, resource_id, grantee_type, grantee_id, role) \
         VALUES ('slides', $1, 'user', $2, 'owner') ON CONFLICT DO NOTHING",
    )
    .bind::<SqlText, _>(deck_id)
    .bind::<SqlText, _>(&identity)
    .execute(&mut conn)
    {
        log::debug!("slides owner bootstrap skipped for {deck_id}: {e}");
    }
}

/// Resource type recorded for Slides share-link views.
pub const SHARED_VIEW_RESOURCE: &str = "slides";
/// Action written only after a share link actually loaded a deck.
pub const SHARED_VIEW_ACTION: &str = "view";
/// A share link is redeemed without a session; the actor is an explicit guest.
pub const SHARED_VIEW_ACTOR_ID: &str = "anonymous-guest";
pub const SHARED_VIEW_ACTOR_NAME: &str = "Anonymous Guest";
/// Payload marker that separates verified server reads from demo analytics.
pub const SHARED_VIEW_VIA: &str = "shared-link";

/// A content-free verified view of a deck through a share link (#4853).
/// The token, deck body and personal data stay out of the payload; only a
/// successful shared-link load emits it, so browser demo events never count.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedLinkViewEvent {
    pub resource_type: &'static str,
    pub resource_id: String,
    pub actor_id: &'static str,
    pub actor_name: &'static str,
    pub action: &'static str,
    pub payload: serde_json::Value,
    pub ip: Option<String>,
}

impl SharedLinkViewEvent {
    pub fn for_deck(deck_id: &str) -> Self {
        Self {
            resource_type: SHARED_VIEW_RESOURCE,
            resource_id: deck_id.to_string(),
            actor_id: SHARED_VIEW_ACTOR_ID,
            actor_name: SHARED_VIEW_ACTOR_NAME,
            action: SHARED_VIEW_ACTION,
            payload: serde_json::json!({ "via": SHARED_VIEW_VIA }),
            ip: None,
        }
    }

    #[must_use]
    pub fn with_ip(mut self, ip: Option<&str>) -> Self {
        self.ip = ip.map(str::to_string);
        self
    }
}

const INSERT_VIEW_WITH_IP: &str = "INSERT INTO collab_activity \
     (resource_type, resource_id, actor_id, actor_name, action, payload, ip) \
     VALUES ($1, $2, $3, $4, $5, $6, $7)";
const INSERT_VIEW_WITHOUT_IP: &str = "INSERT INTO collab_activity \
     (resource_type, resource_id, actor_id, actor_name, action, payload) \
     VALUES ($1, $2, $3, $4, $5, $6)";

/// Append a verified view; a failed audit insert is logged, never fatal.
fn append_shared_view(conn: &mut PgConnection, event: &SharedLinkViewEvent) {
    let payload_json = serde_json::to_string(&event.payload).unwrap_or_else(|e| {
        log::warn!("slides shared view payload serialization failed: {e}");
        "{}".to_string()
    });
    let result = diesel::sql_query(INSERT_VIEW_WITH_IP)
        .bind::<SqlText, _>(event.resource_type)
        .bind::<SqlText, _>(&event.resource_id)
        .bind::<SqlText, _>(event.actor_id)
        .bind::<SqlText, _>(event.actor_name)
        .bind::<SqlText, _>(event.action)
        .bind::<SqlText, _>(&payload_json)
        .bind::<Nullable<SqlText>, _>(event.ip.as_deref())
        .execute(conn);
    if let Err(e) = result {
        log::warn!("slides shared view IP-aware insert failed: {e}");
        let fallback = diesel::sql_query(INSERT_VIEW_WITHOUT_IP)
            .bind::<SqlText, _>(event.resource_type)
            .bind::<SqlText, _>(&event.resource_id)
            .bind::<SqlText, _>(event.actor_id)
            .bind::<SqlText, _>(event.actor_name)
            .bind::<SqlText, _>(event.action)
            .bind::<SqlText, _>(&payload_json)
            .execute(conn);
        if let Err(e) = fallback {
            log::warn!("slides shared view insert failed: {e}");
        }
    }
}

/// Record a verified share-link view after the deck has loaded successfully.
pub fn record_shared_link_view<D: DriveOps>(
    state: &SlidesState<D>,
    deck_id: &str,
    ip: Option<&str>,
) {
    let deck_id = deck_id.trim();
    if deck_id.is_empty() {
        return;
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("slides shared view pool checkout failed: {e}");
            return;
        }
    };
    append_shared_view(
        &mut conn,
        &SharedLinkViewEvent::for_deck(deck_id).with_ip(ip),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> SlidesUser {
        SlidesUser::new("uuid-alice", "alice@example.com")
    }

    #[test]
    fn own_scope_reads_and_writes() {
        let scope = DeckScope::own(&user());
        assert!(scope.can_read());
        assert!(scope.can_write());
        assert_eq!(scope.storage_owner, "uuid-alice");
    }

    #[test]
    fn only_owner_and_editor_can_write() {
        for (role, expected) in [
            ("owner", true),
            ("editor", true),
            ("commenter", false),
            ("viewer", false),
            ("none", false),
        ] {
            let scope = DeckScope {
                storage_owner: "uuid-alice".to_string(),
                role: role.to_string(),
            };
            assert_eq!(scope.can_write(), expected, "role {role}");
        }
    }

    #[test]
    fn viewer_and_commenter_can_read_but_not_write() {
        for role in ["viewer", "commenter"] {
            let scope = DeckScope {
                storage_owner: "uuid-alice".to_string(),
                role: role.to_string(),
            };
            assert!(scope.can_read(), "role {role} must read");
            assert!(!scope.can_write(), "role {role} must not write");
        }
    }

    #[test]
    fn grants_match_both_id_and_email() {
        let identities = CallerIdentities::new(&user());
        assert!(identities.matches("uuid-alice"));
        assert!(identities.matches("ALICE@example.com"));
        assert!(!identities.matches(""));
        assert!(!identities.matches("mallory@example.com"));
    }

    #[test]
    fn shared_view_event_is_anonymous_content_free_and_keeps_ip() {
        let event = SharedLinkViewEvent::for_deck("deck-1");
        assert_eq!(event.resource_type, "slides");
        assert_eq!(event.resource_id, "deck-1");
        assert_eq!(event.actor_id, "anonymous-guest");
        assert_eq!(event.action, "view");
        assert_eq!(event.ip, None);
        assert!(event.payload.get("token").is_none());
        assert!(event.payload.get("content").is_none());
        assert_eq!(
            event.payload.get("via").and_then(|value| value.as_str()),
            Some("shared-link")
        );
        assert_eq!(event.payload.as_object().map(|map| map.len()), Some(1));
        let address = "203.0.113.7";
        let with_ip = SharedLinkViewEvent::for_deck("deck-1").with_ip(Some(address));
        assert_eq!(with_ip.ip.as_deref(), Some(address));
        assert_eq!(SharedLinkViewEvent::for_deck("deck-1").with_ip(None).ip, None);
    }
}
