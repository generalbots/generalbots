//! #2452 — real role gate for every Docs export format.
//!
//! The six export handlers must be authorized by the object ACL before any
//! document bytes are read, rendered or audited. This module mirrors the ACL
//! projection in `handlers_api/ast.rs` (private to that module) using the same
//! role source — the `resource_permissions` store shared with collab — and the
//! same pure [`decide`] policy. No new role source is introduced here.
//!
//! Fail-closed rules: an unavailable/erroring permission store, an unparseable
//! persisted role, or a caller with no sufficient grant all deny. A denial is
//! the typed `docs_acl_denied` 403 already used by the AST read, never a
//! generic 404 and never the object body.
//!
//! Owner resolution: an explicit `owner` grant names the real document owner.
//! When the document has *no* persisted grants at all, the caller owns the
//! namespace the loader reads (`users/{caller}/docs/{id}.html`), so the caller
//! stays the owner — this preserves the pre-#2452 export behaviour for normal
//! owner-only documents.

use crate::access_control::{Acl, Action, Decision, Principal, Reason, Role, decide};
use crate::auth::DocUser;
use crate::state::DocState;
use axum::{Json, http::StatusCode};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::Text;

/// Resource type of a Docs object in the shared permission store.
const DOCS_RESOURCE: &str = "docs";

// #4129 — owner/role labels for a shared Files row, split out so this module
// stays inside the file-size limit.
#[path = "export_acl_share.rs"]
mod export_acl_share;
pub(crate) use export_acl_share::{owner_display_name, role_token};

/// One persisted grant. `resource_permissions` is the ACL store shared by the
/// collab REST and WebSocket layers (#2452).
#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct PermissionRow {
    #[diesel(sql_type = Text)]
    grantee_type: String,
    #[diesel(sql_type = Text)]
    grantee_id: String,
    #[diesel(sql_type = Text)]
    role: String,
}

/// Persisted role spelling → policy role. Unknown/legacy values fail closed.
fn policy_role(role: &str) -> Option<Role> {
    match role.trim().to_ascii_lowercase().as_str() {
        "viewer" => Some(Role::Viewer),
        "commenter" => Some(Role::Commenter),
        "editor" => Some(Role::Editor),
        "owner" => Some(Role::Owner),
        _ => None,
    }
}

/// Pure, DB-free projection of the persisted grants. `None` means a role could
/// not be resolved, so the caller must be denied without reading any bytes.
fn project_acl(
    rows: &[PermissionRow],
    caller_id: &str,
    caller_name: &str,
    org: &str,
) -> Option<Acl> {
    let mut acl = Acl::new(org, "");
    for row in rows {
        let role = policy_role(&row.role)?;
        match row.grantee_type.trim().to_ascii_lowercase().as_str() {
            "user" => {
                if role == Role::Owner {
                    acl.owner = row.grantee_id.clone();
                }
                acl.grant_user(row.grantee_id.clone(), role);
            }
            "group" => acl.grant_group(row.grantee_id.clone(), role),
            // Domain and unknown grantee kinds are not part of the Docs ACL
            // projection used by the AST read; ignore them rather than guess.
            _ => {}
        }
    }
    if rows.is_empty() {
        acl.owner = caller_id.to_string();
    }
    // Collab stores grants under the verified email; Docs identifies the same
    // principal by id. Copy a matching grant under the id the policy sees.
    // #3371 — compare addresses case-insensitively: a grant written with any
    // historical capitalization still authorizes its real recipient.
    if let Some(role) = acl
        .user_grants
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(caller_name))
        .map(|(_, role)| *role)
    {
        acl.user_grants
            .entry(caller_id.to_string())
            .or_insert(role);
    }
    Some(acl)
}

/// The same `decide()` policy the AST read uses, with `Action::Export` instead
/// of `Action::View`. No I/O and no clock of its own: `now` comes from caller.
fn decide_export(acl: &Acl, caller_id: &str, org: &str, now: DateTime<Utc>) -> Decision {
    let principal = Principal::member(caller_id.to_string(), org.to_string(), Vec::new());
    decide(&principal, Action::Export, acl, now)
}

/// Read the object's grants from the shared store. Any failure is `None`, which
/// the caller maps to a fail-closed denial.
fn load_acl(state: &DocState, doc_id: &str, user: &DocUser) -> Option<Acl> {
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(_) => {
            log::warn!("docs export: permission store unavailable; denying");
            return None;
        }
    };
    let rows = diesel::sql_query(
        "SELECT grantee_type, grantee_id, role FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2",
    )
    .bind::<Text, _>(DOCS_RESOURCE)
    .bind::<Text, _>(doc_id)
    .load::<PermissionRow>(&mut conn);
    let rows = match rows {
        Ok(rows) => rows,
        Err(_) => {
            log::warn!("docs export: permission lookup failed; denying");
            return None;
        }
    };
    project_acl(&rows, user.id(), user.display_name(), &state.bucket_name)
}

/// Resolve the caller's effective role and decide `Action::Export` through the
/// existing ACL policy. Store/role resolution failures deny outright.
pub(super) fn export_decision(state: &DocState, user: &DocUser, doc_id: &str) -> Decision {
    let acl = match load_acl(state, doc_id, user) {
        Some(acl) => acl,
        None => return Decision::deny(Reason::NoGrant),
    };
    decide_export(&acl, user.id(), &state.bucket_name, Utc::now())
}

/// #3014 — the ids of the documents the caller holds an explicit grant on.
///
/// The grant store records the grantee under the verified email — the same
/// identity [`crate::auth::DocUser::display_name`] carries — so the sidebar
/// can list a collaborator's shared documents instead of showing only the
/// caller's own namespace (which left no UI path to open a shared document).
/// The id list alone grants nothing: every read still resolves through
/// [`shared_owner_namespace`], so a document the caller may not read never
/// reaches the list.
pub(crate) fn shared_document_ids(state: &DocState, caller_email: &str) -> Vec<String> {
    #[derive(QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = Text)]
        resource_id: String,
    }
    let Ok(mut conn) = state.pool.get() else {
        return Vec::new();
    };
    diesel::sql_query(
        "SELECT DISTINCT resource_id FROM resource_permissions \
         WHERE resource_type = $1 AND lower(btrim(grantee_type)) = 'user' \
           AND lower(btrim(grantee_id)) = lower(btrim($2)) \
         ORDER BY resource_id LIMIT 200",
    )
    .bind::<Text, _>(DOCS_RESOURCE)
    .bind::<Text, _>(caller_email)
    .load::<IdRow>(&mut conn)
    .unwrap_or_else(|_| Vec::new())
    .into_iter()
    .map(|row| row.resource_id)
    .collect()
}

/// #3010 — the caller's role on a shared document, for write decisions.
///
/// [`shared_owner_namespace`] answers where a shared document lives once the
/// caller may VIEW it; a mutation needs more. This resolves the same ACL and
/// reports the caller's role, so the save and delete handlers can refuse a
/// commenter or a viewer instead of rewriting the owner's body on their
/// behalf. `None` when the caller has no grant at all.
pub(crate) fn shared_write_role(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
) -> Option<Role> {
    let acl = load_acl(state, doc_id, user)?;
    let principal =
        Principal::member(user.id().to_string(), state.bucket_name.clone(), Vec::new());
    if principal.member_id() == Some(acl.owner.as_str()) {
        return Some(Role::Owner);
    }
    acl.user_grants.get(user.id()).copied()
}

/// #3010 — the typed refusal a write handler answers when the caller's role
/// does not carry the edit capability (a commenter or a viewer saving a
/// document that lives in somebody else's namespace).
pub(crate) fn write_denied(actual: Role) -> (StatusCode, Json<serde_json::Value>) {
    acl_denied(&Reason::InsufficientRole {
        required: Role::required_for(Action::Edit),
        actual,
    })
}

/// #3010 — the owner namespace a granted collaborator may read a shared
/// document from. Only answers for documents that live in somebody else's
/// folder: the load path tries the caller's own namespace first, so the
/// caller's own id would be meaningless here. Requires an explicit grant
/// (viewer or better) plus an explicit owner row to locate the folder; a
/// missing grant or an unreadable store is `None` and the load 404s, closed.
pub(crate) fn shared_owner_namespace(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
) -> Option<String> {
    shared_owner_and_role(state, user, doc_id).map(|(owner, _)| owner)
}

/// #4129 — the owner namespace plus the caller's effective role, resolved from
/// the same ACL read. The Files sidebar needs both to label an incoming share
/// without a second permission lookup per row. The role stays optional so a
/// link or group grant that authorizes the read is never rejected just because
/// it has no per-user role row.
pub(crate) fn shared_owner_and_role(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
) -> Option<(String, Option<Role>)> {
    let acl = load_acl(state, doc_id, user)?;
    let principal = Principal::member(user.id().to_string(), state.bucket_name.clone(), Vec::new());
    if !decide(&principal, Action::View, &acl, Utc::now()).is_allowed() {
        return None;
    }
    let owner = resolve_owner_namespace(state, &acl.owner)?;
    let role = if principal.member_id() == Some(owner.as_str()) {
        Some(Role::Owner)
    } else {
        acl.user_grants.get(user.id()).copied().or_else(|| {
            acl.user_grants
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(user.display_name()))
                .map(|(_, role)| *role)
        })
    };
    Some((owner, role))
}

/// Collab stores the owner under the verified email; the storage namespace is
/// the directory user id. A grantee id that is already a uuid is used as-is.
fn resolve_owner_namespace(state: &DocState, owner: &str) -> Option<String> {
    if uuid::Uuid::parse_str(owner).is_ok() {
        return Some(owner.to_string());
    }
    #[derive(QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = Text)]
        id: String,
    }
    let mut conn = state.pool.get().ok()?;
    diesel::sql_query(
        "SELECT id::text AS id FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<Text, _>(owner)
    .load::<IdRow>(&mut conn)
    .ok()?
    .pop()
    .map(|row| row.id)
}

/// Stable, non-sensitive code for a policy denial (mirrors `ast.rs`). The
/// document id, owner, tenant and raw error text are never in the response.
fn reason_code(reason: &Reason) -> &'static str {
    match reason {
        Reason::Owner | Reason::UserGrant(_) | Reason::GroupGrant(_, _) | Reason::LinkGrant(_) => {
            "allowed"
        }
        Reason::NoIdentity => "no-identity",
        Reason::CrossTenant => "cross-tenant",
        Reason::NoGrant => "no-grant",
        Reason::NoLink | Reason::LinkTokenMismatch | Reason::LinkExpired => "link-invalid",
        Reason::OrgOnly => "org-only",
        Reason::PasswordRequired => "password-required",
        Reason::GuestsDisabled
        | Reason::GuestOnlyLink
        | Reason::GuestEmailMismatch
        | Reason::DomainNotAllowed => "guest-restricted",
        Reason::GuestActionNotAllowed(_) | Reason::InsufficientRole { .. } => "insufficient-role",
        Reason::DownloadDisabled | Reason::PrintDisabled | Reason::CopyDisabled => {
            "capability-disabled"
        }
    }
}

/// Non-sensitive reason token for logging; never carries identity or payload.
pub(super) fn denial_code(reason: &Reason) -> &'static str {
    reason_code(reason)
}

/// Typed refusal carrying a machine-readable cause, never the object body.
pub(super) fn acl_denied(reason: &Reason) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "Document not found or access denied",
            "code": "docs_acl_denied",
            "reason": reason_code(reason),
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: DateTime<Utc> = DateTime::UNIX_EPOCH;
    const ORG: &str = "tenant-a";

    fn row(kind: &str, id: &str, role: &str) -> PermissionRow {
        PermissionRow {
            grantee_type: kind.to_string(),
            grantee_id: id.to_string(),
            role: role.to_string(),
        }
    }

    /// An unresolved projection becomes an ownerless ACL, which `decide()`
    /// denies — the same fail-closed path the live handler uses. Assertions
    /// below still detect a wrongly resolved role.
    fn acl_for(rows: &[PermissionRow], caller_id: &str, caller_name: &str) -> Acl {
        match project_acl(rows, caller_id, caller_name, ORG) {
            Some(acl) => acl,
            None => Acl::new(ORG, ""),
        }
    }

    #[test]
    fn editor_role_exports_and_no_grants_keeps_owner_export() {
        let rows = [
            row("user", "alice", "owner"),
            row("user", "bob@example.com", "editor"),
        ];
        let acl = acl_for(&rows, "bob", "bob@example.com");
        assert!(decide_export(&acl, "bob", ORG, NOW).is_allowed());

        // No persisted grants: the caller owns the namespace the loader reads.
        let acl = acl_for(&[], "alice", "Alice");
        assert!(decide_export(&acl, "alice", ORG, NOW).is_allowed());
    }

    #[test]
    fn a_legacy_mixed_case_grant_still_authorizes_its_recipient() {
        // #3371 — grants written before normalization stored any casing; the
        // projection must still match the verified email, not compare bytes.
        let rows = [
            row("user", "alice", "owner"),
            row("user", "User2@Example.com", "editor"),
        ];
        let acl = acl_for(&rows, "bob-id", "user2@example.com");
        assert!(decide_export(&acl, "bob-id", ORG, NOW).is_allowed());
    }

    #[test]
    fn viewer_role_gets_typed_denial_not_404() {
        let rows = [row("user", "alice", "owner"), row("user", "bob", "viewer")];
        let acl = acl_for(&rows, "bob", "bob");
        let decision = decide_export(&acl, "bob", ORG, NOW);
        assert!(!decision.is_allowed());
        assert_eq!(
            decision.reason(),
            &Reason::InsufficientRole {
                required: Role::Editor,
                actual: Role::Viewer,
            }
        );
        let (status, body) = acl_denied(decision.reason());
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body.0["code"], "docs_acl_denied");
        assert_eq!(body.0["reason"], "insufficient-role");
        assert!(body.0.get("content").is_none());
    }

    #[test]
    fn unresolved_role_fails_closed() {
        // A legacy/unknown role cannot be mapped, so no one may export.
        let rows = [row("user", "alice", "owner"), row("user", "bob", "reader")];
        assert!(project_acl(&rows, "bob", "bob", ORG).is_none());
        assert_eq!(
            decide_export(&Acl::new(ORG, ""), "bob", ORG, NOW),
            Decision::deny(Reason::NoGrant)
        );

        // A foreign caller with no grant never gets the object, regardless of
        // who the persisted owner is.
        let rows = [row("user", "alice", "owner")];
        let acl = acl_for(&rows, "carol", "carol");
        let decision = decide_export(&acl, "carol", ORG, NOW);
        assert!(!decision.is_allowed());
        assert_eq!(denial_code(decision.reason()), "no-grant");
    }
}
