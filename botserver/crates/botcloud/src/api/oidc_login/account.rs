//! Verified account linking for Cloud OIDC login (#4593).
//!
//! A provider subject is the durable login identity in `oauth_account_links`.
//! A new subject may link to an existing active `users` row only when the
//! provider asserted a verified, normalized e-mail matching that row. Linking
//! never creates a user, never changes roles/memberships and never rebinds a
//! slot already owned by another provider subject.

use super::*;
use diesel::prelude::*;
use botsecurity_auth::oidc_login::{OidcProvider, VerifiedOidcIdentity};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EmailAccountFacts {
    pub user_id: Uuid,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProviderSlot {
    pub user_id: Uuid,
    pub provider_subject: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AccountFacts {
    pub linked_user_id: Option<Uuid>,
    pub linked_user_active: bool,
    pub email_owner: Option<EmailAccountFacts>,
    pub duplicate_email_rows: bool,
    pub provider_slot: Option<ProviderSlot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccountDeny {
    EmailUnverified,
    AccountNotLinked,
    AccountDisabled,
    AccountConflict,
}

impl AccountDeny {
    pub(crate) fn as_code(self) -> &'static str {
        match self {
            Self::EmailUnverified => "email_unverified",
            Self::AccountNotLinked => "account_not_linked",
            Self::AccountDisabled => "account_disabled",
            Self::AccountConflict => "account_conflict",
        }
    }

    pub(crate) fn ui_code(self) -> &'static str {
        match self {
            Self::EmailUnverified => "email_unverified",
            Self::AccountNotLinked => "account_not_linked",
            Self::AccountDisabled => "account_disabled",
            Self::AccountConflict => "account_conflict",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AccountDecision {
    LoginExisting(Uuid),
    LinkExisting(Uuid),
    Deny(AccountDeny),
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedAccount {
    pub user_id: Uuid,
    pub email: String,
    pub username: String,
    pub display_name: String,
}

#[derive(Debug, Clone)]
pub(crate) struct AccountOutcome {
    pub account: ResolvedAccount,
    pub linked: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum AccountFailure {
    Deny(AccountDeny),
    Conflict,
    Database(String),
}

/// Pure account-linking policy. Verified e-mail alone may propose a link;
/// unverified, duplicate or conflicting identities fail closed.
pub(crate) fn resolve_account_decision(
    email_verified: bool,
    facts: &AccountFacts,
    provider_subject: &str,
) -> AccountDecision {
    if !email_verified {
        return AccountDecision::Deny(AccountDeny::EmailUnverified);
    }
    if let Some(linked_user_id) = facts.linked_user_id {
        return if facts.linked_user_active {
            AccountDecision::LoginExisting(linked_user_id)
        } else {
            AccountDecision::Deny(AccountDeny::AccountDisabled)
        };
    }
    if facts.duplicate_email_rows {
        return AccountDecision::Deny(AccountDeny::AccountConflict);
    }
    let Some(owner) = &facts.email_owner else {
        return AccountDecision::Deny(AccountDeny::AccountNotLinked);
    };
    if !owner.active {
        return AccountDecision::Deny(AccountDeny::AccountDisabled);
    }
    if let Some(slot) = &facts.provider_slot {
        if slot.user_id == owner.user_id {
            if slot.provider_subject == provider_subject {
                return AccountDecision::LoginExisting(owner.user_id);
            }
            return AccountDecision::Deny(AccountDeny::AccountConflict);
        }
        return AccountDecision::Deny(AccountDeny::AccountConflict);
    }
    AccountDecision::LinkExisting(owner.user_id)
}

#[derive(QueryableByName)]
struct LinkedRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
}

#[derive(QueryableByName)]
struct EmailUserRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
}

#[derive(QueryableByName)]
struct SlotRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    provider_user_id: String,
}

#[derive(QueryableByName)]
struct LinkUserRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: Uuid,
}

#[derive(QueryableByName)]
struct ActiveUserRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    username: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
}

fn provider_str(provider: OidcProvider) -> &'static str {
    provider.as_str()
}

pub(crate) fn load_account_facts(
    conn: &mut diesel::PgConnection,
    provider: OidcProvider,
    provider_subject: &str,
    normalized_email: &str,
) -> Result<AccountFacts, String> {
    let linked = diesel::sql_query(
        "SELECT l.user_id, COALESCE(u.is_active, false) AS is_active \
         FROM oauth_account_links l LEFT JOIN users u ON u.id = l.user_id \
         WHERE l.provider = $1 AND l.provider_user_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(provider_str(provider))
    .bind::<diesel::sql_types::Text, _>(provider_subject)
    .load::<LinkedRow>(conn)
    .map_err(|e| format!("linked subject lookup: {e}"))?
    .into_iter()
    .next();

    let email_rows = diesel::sql_query(
        "SELECT u.id AS user_id, u.is_active AS is_active FROM users u \
         WHERE lower(u.email) = lower($1) \
         ORDER BY u.is_active DESC, u.created_at ASC",
    )
    .bind::<diesel::sql_types::Text, _>(normalized_email)
    .load::<EmailUserRow>(conn)
    .map_err(|e| format!("email owner lookup: {e}"))?;
    let duplicate_email_rows = email_rows.len() > 1;
    let email_owner = email_rows.into_iter().next().map(|row| EmailAccountFacts {
        user_id: row.user_id,
        active: row.is_active,
    });

    let provider_slot = match &email_owner {
        Some(owner) => diesel::sql_query(
            "SELECT user_id, provider_user_id FROM oauth_account_links \
             WHERE user_id = $1 AND provider = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(owner.user_id)
        .bind::<diesel::sql_types::Text, _>(provider_str(provider))
        .load::<SlotRow>(conn)
        .map_err(|e| format!("provider slot lookup: {e}"))?
        .into_iter()
        .next()
        .map(|row| ProviderSlot {
            user_id: row.user_id,
            provider_subject: row.provider_user_id,
        }),
        None => None,
    };

    Ok(AccountFacts {
        linked_user_id: linked.as_ref().map(|row| row.user_id),
        linked_user_active: linked.is_some_and(|row| row.is_active),
        email_owner,
        duplicate_email_rows,
        provider_slot,
    })
}

fn bind_subject(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    provider: OidcProvider,
    identity: &VerifiedOidcIdentity,
) -> Result<bool, String> {
    diesel::sql_query(
        "INSERT INTO oauth_account_links \
         (id, user_id, provider, provider_user_id, email, display_name, \
          avatar_url, linked_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, NULL, NOW(), NOW()) \
         ON CONFLICT DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(provider_str(provider))
    .bind::<diesel::sql_types::Text, _>(&identity.subject)
    .bind::<diesel::sql_types::Text, _>(&identity.email)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(identity.name.as_deref())
    .execute(conn)
    .map_err(|e| format!("oauth link insert: {e}"))?;
    let bound = diesel::sql_query(
        "SELECT user_id FROM oauth_account_links \
         WHERE provider = $1 AND provider_user_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(provider_str(provider))
    .bind::<diesel::sql_types::Text, _>(&identity.subject)
    .load::<LinkUserRow>(conn)
    .map_err(|e| format!("oauth link re-read: {e}"))?
    .into_iter()
    .next()
    .map(|row| row.user_id);
    Ok(bound == Some(user_id))
}

fn load_active_account(
    conn: &mut diesel::PgConnection,
    user_id: Uuid,
    identity: &VerifiedOidcIdentity,
) -> Result<ResolvedAccount, AccountFailure> {
    let row = diesel::sql_query(
        "SELECT id, email, username, is_active FROM users WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load::<ActiveUserRow>(conn)
    .map_err(|e| AccountFailure::Database(format!("active user lookup: {e}")))?
    .into_iter()
    .next()
    .ok_or(AccountFailure::Deny(AccountDeny::AccountDisabled))?;
    if !row.is_active {
        return Err(AccountFailure::Deny(AccountDeny::AccountDisabled));
    }
    let email = row.email.trim().to_string();
    let email = if email.is_empty() {
        identity.email.clone()
    } else {
        email
    };
    let username = row.username.trim().to_string();
    let display_name = identity
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            if username.is_empty() {
                email.split('@').next().unwrap_or("User").to_string()
            } else {
                username.clone()
            }
        });
    let username = if username.is_empty() {
        email.split('@').next().unwrap_or("user").to_string()
    } else {
        username
    };
    Ok(ResolvedAccount {
        user_id: row.id,
        email,
        username,
        display_name,
    })
}

/// Resolves the provider identity against durable links or verified e-mail
/// ownership, inserting only the `oauth_account_links` row on a new match.
pub(crate) fn resolve_account(
    conn: &mut diesel::PgConnection,
    provider: OidcProvider,
    identity: &VerifiedOidcIdentity,
) -> Result<AccountOutcome, AccountFailure> {
    let facts = load_account_facts(conn, provider, &identity.subject, &identity.email)
        .map_err(AccountFailure::Database)?;
    match resolve_account_decision(identity.email_verified, &facts, &identity.subject) {
        AccountDecision::LoginExisting(user_id) => {
            let account = load_active_account(conn, user_id, identity)?;
            Ok(AccountOutcome {
                account,
                linked: false,
            })
        }
        AccountDecision::LinkExisting(user_id) => {
            let linked = bind_subject(conn, user_id, provider, identity)
                .map_err(AccountFailure::Database)?;
            if !linked {
                return Err(AccountFailure::Conflict);
            }
            let account = load_active_account(conn, user_id, identity)?;
            Ok(AccountOutcome {
                account,
                linked: true,
            })
        }
        AccountDecision::Deny(reason) => Err(AccountFailure::Deny(reason)),
    }
}
