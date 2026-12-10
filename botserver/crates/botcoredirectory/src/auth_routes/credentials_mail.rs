//! Mailbox half of a password change: Stalwart principals and the sealed rows.
//!
//! Split from `credentials.rs` to keep both files readable. The orchestration
//! (verify, directory update, rollback decisions) lives in the parent module;
//! this one owns the database rows and the one Stalwart call per mailbox.

use super::*;
use diesel::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use super::credentials::CredentialError;

#[derive(Default)]
pub(super) struct MailboxUpdate {
    updated_addresses: BTreeSet<String>,
    rows: Vec<MailboxRow>,
    external_skipped: usize,
    admin: Option<crate::mail_admin::StalwartAdmin>,
}

#[derive(Debug, Clone)]
struct MailboxRow {
    id: Uuid,
}

impl MailboxUpdate {
    fn is_empty(&self) -> bool {
        self.updated_addresses.is_empty()
    }

    pub(super) fn mailboxes_updated(&self) -> usize {
        self.updated_addresses.len()
    }

    pub(super) fn rows_updated(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn external_skipped(&self) -> usize {
        self.external_skipped
    }
}

#[cfg(feature = "mail")]
#[derive(diesel::QueryableByName)]
struct MailboxQueryRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    imap_server: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    auth_mode: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    oauth_provider: Option<String>,
}

/// Update one Stalwart secret per local mailbox address and remember the rows
/// that must be re-sealed. External/OAuth mailboxes are counted and skipped.
#[cfg(feature = "mail")]
pub(super) async fn update_mailboxes(
    state: &Arc<AppState>,
    login_name: &str,
    current_password: &str,
    new_password: &str,
) -> Result<MailboxUpdate, CredentialError> {
    let mut conn = state.conn.get().map_err(|_| CredentialError::Storage)?;
    let internal_id = internal_user_id(&mut conn, login_name).unwrap_or_else(Uuid::nil);
    let rows: Vec<MailboxQueryRow> = diesel::sql_query(
        "SELECT id, lower(email) AS email, imap_server, \
                COALESCE(auth_mode, '') AS auth_mode, oauth_provider \
         FROM user_email_accounts \
         WHERE is_active = true AND (user_id = $1 OR lower(email) = lower($2)) \
         ORDER BY email, id",
    )
    .bind::<diesel::sql_types::Uuid, _>(internal_id)
    .bind::<diesel::sql_types::Text, _>(login_name)
    .load(&mut conn)
    .map_err(|error| {
        warn!("Could not load the caller's mailboxes: {error}");
        CredentialError::Storage
    })?;

    let mut update = MailboxUpdate::default();
    let mut addresses: BTreeMap<String, Vec<MailboxRow>> = BTreeMap::new();
    for row in rows {
        if !is_local_mailbox(&row) {
            update.external_skipped += 1;
            continue;
        }
        let address = row.email.trim().to_lowercase();
        if address.is_empty() {
            update.external_skipped += 1;
            continue;
        }
        addresses
            .entry(address)
            .or_default()
            .push(MailboxRow { id: row.id });
    }

    if addresses.is_empty() {
        return Ok(update);
    }

    let admin = crate::mail_admin::StalwartAdmin::resolve()
        .await
        .map_err(|error| {
            warn!("{}", error.detail());
            CredentialError::MailUnavailable(error.detail())
        })?;
    debug!("Using the Stalwart management API at {}", admin.base_url());

    for address in addresses.keys() {
        match admin.set_principal_secret(address, new_password).await {
            Ok(()) => {
                update.updated_addresses.insert(address.clone());
            }
            Err(crate::mail_admin::MailAdminError::PrincipalNotFound) => {
                debug!("Mailbox {address} has no Stalwart principal; leaving its row alone");
            }
            Err(error) => {
                warn!("{}", error.detail());
                rollback_addresses(&admin, &update.updated_addresses, current_password).await;
                return Err(CredentialError::MailUnavailable(error.detail()));
            }
        }
    }

    for (address, rows) in addresses {
        if update.updated_addresses.contains(&address) {
            update.rows.extend(rows);
        }
    }
    update.admin = Some(admin);
    Ok(update)
}

#[cfg(not(feature = "mail"))]
pub(super) async fn update_mailboxes(
    state: &Arc<AppState>,
    login_name: &str,
    current_password: &str,
    new_password: &str,
) -> Result<MailboxUpdate, CredentialError> {
    let _ = (state, login_name, current_password, new_password);
    Ok(MailboxUpdate::default())
}

#[cfg(feature = "mail")]
fn is_local_mailbox(row: &MailboxQueryRow) -> bool {
    let oauth = row.oauth_provider.as_deref().unwrap_or("").trim();
    !row.auth_mode.eq_ignore_ascii_case("oauth2")
        && oauth.is_empty()
        && !is_public_mail_host(&row.imap_server)
}

#[cfg(feature = "mail")]
fn is_public_mail_host(host: &str) -> bool {
    const EXTERNAL: &[&str] = &[
        "gmail.com",
        "googlemail.com",
        "outlook.com",
        "office365.com",
        "live.com",
        "hotmail.com",
        "msn.com",
        "yahoo.com",
        "yahoo.com.br",
        "icloud.com",
        "me.com",
        "aol.com",
        "protonmail.com",
        "proton.me",
        "zoho.com",
        "gmx.com",
        "mail.com",
        "yandex.com",
    ];
    let host = host.trim().to_lowercase();
    !host.is_empty()
        && EXTERNAL
            .iter()
            .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

#[cfg(feature = "mail")]
fn internal_user_id(conn: &mut diesel::PgConnection, email: &str) -> Option<Uuid> {
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query("SELECT id FROM users WHERE lower(email) = lower($1) LIMIT 1")
        .bind::<diesel::sql_types::Text, _>(email)
        .get_result::<IdRow>(conn)
        .ok()
        .map(|row| row.id)
}

/// Re-seal the new mailbox secret into every matching row.
pub(super) fn persist_mailbox_rows(
    state: &Arc<AppState>,
    update: &MailboxUpdate,
    new_password: &str,
) -> Result<(), String> {
    if update.is_empty() {
        return Ok(());
    }
    let mut conn = state.conn.get().map_err(|error| error.to_string())?;
    let sealed = seal(new_password)?;
    let ids: Vec<Uuid> = update.rows.iter().map(|row| row.id).collect();
    // One statement keeps the duplicate rows atomic: a failure leaves every
    // row on its previous secret instead of splitting the mailbox in two.
    diesel::sql_query(
        "UPDATE user_email_accounts SET password_encrypted = $1, updated_at = NOW(), \
                last_error = NULL, last_error_at = NULL WHERE id = ANY($2)",
    )
    .bind::<diesel::sql_types::Text, _>(&sealed)
    .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(ids.as_slice())
    .execute(&mut conn)
    .map_err(|error| format!("could not update the mailbox rows: {error}"))?;
    Ok(())
}

#[cfg(feature = "mail")]
fn seal(password: &str) -> Result<String, String> {
    botemail::secret_box::seal(password)
}

#[cfg(not(feature = "mail"))]
fn seal(password: &str) -> Result<String, String> {
    let _ = password;
    Err("mail support is not compiled in".to_string())
}

pub(super) async fn rollback_mailboxes(update: &MailboxUpdate, current_password: &str) {
    let Some(admin) = &update.admin else {
        return;
    };
    rollback_addresses(admin, &update.updated_addresses, current_password).await;
    // The DB rows were not written before the directory accepted the change,
    // so only the principals need restoring. A later successful change
    // re-seals the rows.
}

async fn rollback_addresses(
    admin: &crate::mail_admin::StalwartAdmin,
    addresses: &BTreeSet<String>,
    current_password: &str,
) {
    for address in addresses {
        if let Err(error) = admin.set_principal_secret(address, current_password).await {
            warn!(
                "Could not restore the previous mailbox secret: {}",
                error.detail()
            );
        }
    }
}
