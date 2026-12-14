//! #3370/#3371 — share notifications and canonical recipient resolution.
//!
//! A collab grant used to be a silent database write: the recipient got no
//! in-app signal and no email, and the grantee string was stored exactly as
//! typed, so `User2@Example.com` never matched `user2@example.com` at read
//! time. This module owns the two halves of the fix:
//!
//! * [`normalize_grantee_email`] / [`resolve_share_recipient`] turn the
//!   free-text dialog value into a real, workspace-scoped account (or refuse
//!   it), so a grant always names somebody who can redeem it.
//! * [`insert_share_notification`] writes one in-app row per
//!   (user, resource) — the unique index makes a repeat share a no-op instead
//!   of a second notification — and `plan_share_email` (in the sibling
//!   `share_email` module) prepares the platform-sender email when the address
//!   and mail transport exist.
//!
//! Delivery problems are reported, never swallowed: the grant returns the
//! observed in-app/email status so the Share dialog can show a warning instead
//! of a green check. Credentials stay in Vault (`NotificationSender`); nothing
//! in this module stores or returns them.

use super::*;

/// Kind of every notification produced by a share.
pub(crate) const SHARE_KIND: &str = "share";

/// Practical RFC 5321 bound, matching the shared validator.
const MAX_EMAIL_LEN: usize = 254;

/// Normalize a grantee email for storage and lookup: trim, lowercase, then
/// validate with the shared security validator. `None` means the value is not
/// an address at all and must be refused before any row is written (#3371).
pub(crate) fn normalize_grantee_email(raw: &str) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() || value.len() > MAX_EMAIL_LEN {
        return None;
    }
    match botsecurity_core::validation::validate_email(&value) {
        Ok(()) => Some(value),
        Err(_) => None,
    }
}

/// A real account in the local `users` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShareRecipient {
    pub(crate) user_id: uuid::Uuid,
    pub(crate) email: String,
}

/// Outcome of resolving a dialog value against the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecipientResolution {
    /// The account exists and may receive a grant from the caller.
    Found(ShareRecipient),
    /// No active user has this address: a typo, an alias or a foreign account.
    NotFound,
    /// The account belongs to other organizations only; refusing it also
    /// closes the cross-tenant read grant (#3371).
    OutsideWorkspace,
}

/// Pure workspace rule. With a real caller organization, a recipient who is a
/// member of it is in scope; a recipient with no membership rows at all is a
/// legacy/local account (the bootstrap admin, a desktop install) and stays
/// usable; one who is a member somewhere else is out of scope. A caller with
/// no verifiable organization (legacy/local session) has no tenant boundary to
/// enforce and therefore permits the lookup.
pub(crate) fn workspace_membership_permits(
    caller_org_scoped: bool,
    memberships: i64,
    in_caller_org: i64,
) -> bool {
    if !caller_org_scoped {
        return true;
    }
    in_caller_org > 0 || memberships == 0
}

#[derive(QueryableByName)]
struct RecipientRow {
    #[diesel(sql_type = SqlUuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    email: String,
}

#[derive(QueryableByName)]
struct MembershipCount {
    #[diesel(sql_type = BigInt)]
    total: i64,
}

fn count_memberships(
    conn: &mut PgConnection,
    user_id: uuid::Uuid,
    org_id: Option<uuid::Uuid>,
) -> Result<(i64, i64), diesel::result::Error> {
    let total = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS total FROM user_organizations WHERE user_id = $1",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<MembershipCount>(conn)?
    .total;
    let in_org = match org_id {
        Some(org_id) if org_id != uuid::Uuid::nil() => diesel::sql_query(
            "SELECT COUNT(*)::bigint AS total FROM user_organizations \
             WHERE user_id = $1 AND org_id = $2",
        )
        .bind::<SqlUuid, _>(user_id)
        .bind::<SqlUuid, _>(org_id)
        .get_result::<MembershipCount>(conn)?
        .total,
        _ => 0,
    };
    Ok((total, in_org))
}

/// Resolve a normalized address to an active local user. The lookup is
/// case-insensitive on both sides, so an account stored with any legacy
/// spelling is still found. A store error is propagated (the handler answers
/// 500) instead of being mistaken for "unknown recipient".
pub(crate) fn resolve_share_recipient(
    conn: &mut PgConnection,
    email: &str,
    caller_org: Option<uuid::Uuid>,
) -> Result<RecipientResolution, diesel::result::Error> {
    let found = diesel::sql_query(
        "SELECT id, email FROM users \
         WHERE lower(btrim(email)) = $1 AND is_active = true \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<Text, _>(email)
    .get_result::<RecipientRow>(conn)
    .optional()?;
    let Some(row) = found else {
        return Ok(RecipientResolution::NotFound);
    };
    let caller_org_scoped = caller_org.is_some_and(|org| org != uuid::Uuid::nil());
    let (memberships, in_caller_org) = count_memberships(conn, row.id, caller_org)?;
    if !workspace_membership_permits(caller_org_scoped, memberships, in_caller_org) {
        return Ok(RecipientResolution::OutsideWorkspace);
    }
    Ok(RecipientResolution::Found(ShareRecipient {
        user_id: row.id,
        email: email.to_string(),
    }))
}

/// Deep-link target for a shared resource. The first value is the shell app
/// id, the second a short kind used in the (optional) link line.
///
/// The collaboration API accepts both spellings the apps actually send:
/// Notes and Tasks post a singular `resource_type` (`note`, `task`), while the
/// registry ids and every earlier grant use the plural. Both must resolve to
/// the app, never to the generic desktop item.
pub(crate) fn resource_deep_target(resource_type: &str) -> (&'static str, &'static str) {
    match resource_type {
        "docs" | "doc" | "paper" => ("docs", "docs"),
        "slides" | "slide" => ("slides", "slides"),
        "notes" | "note" => ("notes", "notes"),
        "tasks" | "task" => ("tasks", "tasks"),
        "sheet" | "sheets" => ("sheet", "sheet"),
        "drive" | "file" => ("drive", "drive"),
        "calendar" | "event" => ("calendar", "calendar"),
        _ => ("desktop", "item"),
    }
}

/// Parameters the target app reads from a deep link. Most apps take the
/// resource id as `id`; Tasks and Notes use their own key, so both are emitted
/// to keep older and newer shells working.
pub(crate) fn resource_deep_params(resource_type: &str, resource_id: &str) -> serde_json::Value {
    match resource_type {
        "tasks" | "task" => serde_json::json!({ "id": resource_id, "task_id": resource_id }),
        "notes" | "note" => serde_json::json!({ "id": resource_id, "note_id": resource_id }),
        _ => serde_json::json!({ "id": resource_id }),
    }
}

/// Query parameter that addresses the resource on its app page. Only the
/// email half builds a URL, so a build without a transport does not carry it.
#[cfg(any(test, feature = "mail", feature = "digest"))]
pub(crate) fn resource_query_param(resource_type: &str) -> &'static str {
    match resource_type {
        "tasks" | "task" => "task_id",
        "notes" | "note" => "note_id",
        _ => "id",
    }
}

/// What the grant handler reports to the caller. Any value other than
/// `created` / `sent` is surfaced by the Share dialog instead of pretending
/// the notification worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShareDelivery {
    pub(crate) in_app: &'static str,
    pub(crate) email: &'static str,
}

impl ShareDelivery {
    pub(crate) fn self_share() -> Self {
        Self {
            in_app: "self",
            email: "self",
        }
    }

    pub(crate) fn failed() -> Self {
        Self {
            in_app: "failed",
            email: "failed",
        }
    }

    pub(crate) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "in_app": self.in_app,
            "email": self.email,
            "ok": self.in_app != "failed" && self.email != "failed",
        })
    }
}

/// Everything the audit trail knows about the share.
pub(crate) struct ShareNotice<'a> {
    pub(crate) actor_id: &'a str,
    pub(crate) actor_name: &'a str,
    pub(crate) resource_type: &'a str,
    pub(crate) resource_id: &'a str,
    pub(crate) role: &'a str,
    pub(crate) org_id: Option<uuid::Uuid>,
}

pub(crate) fn localized_role(locale: &botcore::i18n::Locale, role: &str) -> String {
    match role {
        "viewer" | "commenter" | "editor" | "owner" => {
            botlib::i18n::translate(locale, &format!("role-{role}"), &[])
        }
        _ => role.to_string(),
    }
}

/// Insert the in-app notification. `Ok(true)` means this call created it;
/// `Ok(false)` means an earlier share of the same resource already did, so no
/// second notification (and no second email) is produced.
pub(crate) fn insert_share_notification(
    conn: &mut PgConnection,
    recipient: &ShareRecipient,
    notice: &ShareNotice<'_>,
) -> Result<bool, diesel::result::Error> {
    let locale = botcore::i18n::locale_for_user(conn, recipient.user_id);
    let title = botlib::i18n::translate(&locale, "notification-title-shared", &[]);
    let role_label = localized_role(&locale, notice.role);
    let body = botlib::i18n::translate(
        &locale,
        "notification-share-body",
        &[
            ("sharer", notice.actor_name),
            ("role", role_label.as_str()),
        ],
    );
    let (app, _) = resource_deep_target(notice.resource_type);
    let params = resource_deep_params(notice.resource_type, notice.resource_id).to_string();

    let inserted = diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, org_id, kind, resource_type, resource_id, title, body, \
          deep_app, deep_params, actor_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb, $10) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(recipient.user_id)
    .bind::<Nullable<SqlUuid>, _>(notice.org_id)
    .bind::<Text, _>(SHARE_KIND)
    .bind::<Text, _>(notice.resource_type)
    .bind::<Text, _>(notice.resource_id)
    .bind::<Text, _>(&title)
    .bind::<Text, _>(&body)
    .bind::<Text, _>(app)
    .bind::<Text, _>(&params)
    .bind::<Text, _>(notice.actor_id)
    .execute(conn)?;
    Ok(inserted > 0)
}

/// `notifications.email_shares` — absent means enabled.
pub(crate) fn email_shares_enabled(
    conn: &mut PgConnection,
    user_id: uuid::Uuid,
) -> Result<bool, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct PrefRow {
        #[diesel(sql_type = Nullable<Text>)]
        value: Option<String>,
    }
    let row = diesel::sql_query(
        "SELECT preference_value->>'email_shares' AS value FROM user_preferences \
         WHERE user_id = $1 AND preference_key = 'notifications' LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<PrefRow>(conn)
    .optional()?;
    let enabled = match row.and_then(|row| row.value) {
        Some(value) => !value.eq_ignore_ascii_case("false"),
        None => true,
    };
    Ok(enabled)
}


/// The prepared email, when the build has a notification transport. A build
/// without `mail`/`digest` aliases this to `()`, so the grant handler compiles
/// without a feature-specific branch at its call site.
#[cfg(any(feature = "mail", feature = "digest"))]
pub(crate) type PendingEmail = super::share_email::ShareEmail;
#[cfg(not(any(feature = "mail", feature = "digest")))]
pub(crate) type PendingEmail = ();

/// Builds without a notification transport never send mail; the plan's own
/// verdict is reported unchanged.
#[cfg(not(any(feature = "mail", feature = "digest")))]
pub(crate) async fn finish_share_email(
    _pool: botcore::shared::utils::DbPool,
    _pending: Option<PendingEmail>,
    _user_id: uuid::Uuid,
    _resource_type: String,
    _resource_id: String,
    fallback: &'static str,
) -> &'static str {
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_are_trimmed_and_lowercased() {
        assert_eq!(
            normalize_grantee_email("  User2@Example.COM \t"),
            Some("user2@example.com".to_string())
        );
    }

    #[test]
    fn invalid_addresses_are_refused() {
        for raw in ["", "   ", "not-an-email", "user2@", "@example.com", "a b@c.de"] {
            assert_eq!(normalize_grantee_email(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn workspace_membership_allows_legacy_accounts_and_own_org_only() {
        // A member of the caller's org.
        assert!(workspace_membership_permits(true, 2, 1));
        // No memberships at all: bootstrap/local account.
        assert!(workspace_membership_permits(true, 0, 0));
        // Member of other organizations only: cross-tenant, refused.
        assert!(!workspace_membership_permits(true, 1, 0));
        // Caller without a verifiable organization: no boundary to enforce.
        assert!(workspace_membership_permits(false, 1, 0));
    }

    #[test]
    fn every_share_has_a_deep_link_target() {
        for resource in ["docs", "slides", "notes", "tasks", "paper", "drive"] {
            let (app, kind) = resource_deep_target(resource);
            assert!(!app.is_empty() && !kind.is_empty(), "{resource}");
        }
    }

    #[test]
    fn singular_note_and_task_grants_reach_their_app() {
        // The Notes and Tasks apps post the singular resource type; the
        // notification must not fall back to the desktop shell.
        assert_eq!(resource_deep_target("note"), ("notes", "notes"));
        assert_eq!(resource_deep_target("task"), ("tasks", "tasks"));
        assert_eq!(resource_deep_target("notes"), resource_deep_target("note"));
        assert_eq!(resource_deep_target("tasks"), resource_deep_target("task"));
    }

    #[test]
    fn deep_link_params_match_the_target_app() {
        // Tasks reads `task_id`; docs and other apps read `id`.
        assert_eq!(resource_deep_params("task", "42")["task_id"], "42");
        assert_eq!(resource_deep_params("task", "42")["id"], "42");
        assert_eq!(resource_deep_params("note", "n7")["note_id"], "n7");
        assert_eq!(resource_deep_params("docs", "d1")["id"], "d1");
        assert!(resource_deep_params("docs", "d1").get("task_id").is_none());
        assert_eq!(resource_query_param("task"), "task_id");
        assert_eq!(resource_query_param("note"), "note_id");
        assert_eq!(resource_query_param("docs"), "id");
    }

    #[test]
    fn delivery_json_marks_unexpected_states_as_not_ok() {
        assert_eq!(ShareDelivery::self_share().to_json()["ok"], true);
        assert_eq!(ShareDelivery::failed().to_json()["ok"], false);
    }
}
