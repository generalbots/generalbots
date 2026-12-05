//! One-shot migration of pre-encryption mail credentials
//! (GHSA-c5rc-7x8x-v9hr).
//!
//! Credentials written before authenticated encryption was introduced are
//! standard Base64. `crate::secret_box::open` still accepts them so existing
//! accounts keep working, but a database, replica or backup leak can decode
//! them without a key. `backfill_once` re-seals every such row with
//! AES-256-GCM on the first credential read, so no database migration is needed
//! and the readable form does not outlive the next boot.
//!
//! A value is only rewritten when it is still exactly the legacy value that was
//! read (`WHERE <column> = $old`), which makes the pass idempotent and safe
//! against a concurrent rotation or a second worker.
//!
//! A value that is neither an envelope nor legacy Base64 is left untouched and
//! reported by account id and column only. That covers writers outside this
//! crate that stored a plaintext password (for example the directory
//! provisioner); guessing would risk sealing the wrong bytes, and the value is
//! never logged.

use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

use crate::secret_box;

/// Column that stores a sealed credential on `user_email_accounts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CredentialColumn {
    Password,
    AccessToken,
    RefreshToken,
}

impl CredentialColumn {
    /// Name used in log lines. It is never interpolated into SQL: the three
    /// update statements below are written out, one per column.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Password => "password_encrypted",
            Self::AccessToken => "access_token_encrypted",
            Self::RefreshToken => "refresh_token_encrypted",
        }
    }
}

#[derive(Debug, QueryableByName)]
struct CredentialRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    password_encrypted: String,
    #[diesel(sql_type = Nullable<Text>)]
    access_token_encrypted: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    refresh_token_encrypted: Option<String>,
}

/// Decodes a value only when it is a legacy Base64 credential.
///
/// Returns `Ok(None)` for a sealed envelope and for the empty value an OAuth2
/// account carries before its first consent. An error means the value is
/// neither format, so the caller leaves the row alone.
pub(crate) fn legacy_plaintext(stored: &str) -> Result<Option<String>, String> {
    if !secret_box::needs_reseal(stored) {
        return Ok(None);
    }
    secret_box::open(stored).map(Some)
}

/// Re-seals every legacy credential in `user_email_accounts`.
///
/// Returns the number of columns rewritten. Best effort per row: an unreadable
/// value is logged and skipped, a failed write is reported, and the remaining
/// rows are still processed.
pub(crate) fn migrate_legacy_credentials(conn: &mut PgConnection) -> Result<usize, String> {
    let rows = diesel::sql_query(
        "SELECT id, password_encrypted, access_token_encrypted, refresh_token_encrypted \
         FROM user_email_accounts",
    )
    .load::<CredentialRow>(conn)
    .map_err(|error| format!("Failed to load mail credentials for migration: {error}"))?;

    let mut migrated = 0;
    for row in rows {
        if migrate_column(
            conn,
            row.id,
            CredentialColumn::Password,
            &row.password_encrypted,
        )? {
            migrated += 1;
        }
        for (column, stored) in [
            (
                CredentialColumn::AccessToken,
                row.access_token_encrypted.as_deref(),
            ),
            (
                CredentialColumn::RefreshToken,
                row.refresh_token_encrypted.as_deref(),
            ),
        ] {
            let Some(stored) = stored else { continue };
            if migrate_column(conn, row.id, column, stored)? {
                migrated += 1;
            }
        }
    }
    Ok(migrated)
}

/// Whether the one-time sweep already completed in this process.
static BACKFILL_DONE: AtomicBool = AtomicBool::new(false);

/// Re-seals every legacy credential once per process.
///
/// The first credential read resolves the sweep on the connection it already
/// holds, so inactive accounts are migrated too and no start-up hook is needed.
/// A failed sweep is retried by the next read instead of disabling itself.
pub(crate) fn backfill_once(conn: &mut PgConnection) {
    if BACKFILL_DONE.load(Ordering::Relaxed) {
        return;
    }
    match migrate_legacy_credentials(conn) {
        Ok(count) => {
            BACKFILL_DONE.store(true, Ordering::Relaxed);
            if count > 0 {
                log::info!("Re-sealed {count} legacy mail credential column(s)");
            }
        }
        Err(error) => {
            log::warn!("Mail credential re-seal pass failed; the next read retries: {error}");
        }
    }
}

/// Re-seals one column when it still holds the legacy value.
fn migrate_column(
    conn: &mut PgConnection,
    account_id: Uuid,
    column: CredentialColumn,
    stored: &str,
) -> Result<bool, String> {
    let plaintext = match legacy_plaintext(stored) {
        Ok(Some(plaintext)) => plaintext,
        Ok(None) => return Ok(false),
        Err(error) => {
            log::warn!(
                "Mail credential {account_id}:{} is neither sealed nor legacy Base64; \
                 left unchanged ({error})",
                column.label()
            );
            return Ok(false);
        }
    };

    let sealed = secret_box::seal(&plaintext).map_err(|error| {
        format!(
            "Could not seal mail credential {account_id}:{}: {error}",
            column.label()
        )
    })?;

    let updated = match column {
        CredentialColumn::Password => diesel::sql_query(
            "UPDATE user_email_accounts SET password_encrypted = $1, updated_at = now() \
             WHERE id = $2 AND password_encrypted = $3",
        )
        .bind::<Text, _>(&sealed)
        .bind::<SqlUuid, _>(account_id)
        .bind::<Text, _>(stored)
        .execute(conn),
        CredentialColumn::AccessToken => diesel::sql_query(
            "UPDATE user_email_accounts SET access_token_encrypted = $1, updated_at = now() \
             WHERE id = $2 AND access_token_encrypted = $3",
        )
        .bind::<Text, _>(&sealed)
        .bind::<SqlUuid, _>(account_id)
        .bind::<Text, _>(stored)
        .execute(conn),
        CredentialColumn::RefreshToken => diesel::sql_query(
            "UPDATE user_email_accounts SET refresh_token_encrypted = $1, updated_at = now() \
             WHERE id = $2 AND refresh_token_encrypted = $3",
        )
        .bind::<Text, _>(&sealed)
        .bind::<SqlUuid, _>(account_id)
        .bind::<Text, _>(stored)
        .execute(conn),
    }
    .map_err(|error| {
        format!(
            "Could not store sealed mail credential {account_id}:{}: {error}",
            column.label()
        )
    })?;

    Ok(updated > 0)
}

#[cfg(test)]
mod tests {
    use super::{legacy_plaintext, CredentialColumn};
    use crate::secret_box::{open, seal};
    use base64::{engine::general_purpose, Engine as _};

    #[test]
    fn a_sealed_envelope_is_not_migrated_again() {
        let sealed = seal("already-sealed").expect("seal");
        assert_eq!(legacy_plaintext(&sealed), Ok(None));
        assert_eq!(legacy_plaintext(""), Ok(None));
    }

    #[test]
    fn a_legacy_base64_value_yields_its_plaintext() {
        let legacy = general_purpose::STANDARD.encode("old-password");
        assert_eq!(
            legacy_plaintext(&legacy),
            Ok(Some("old-password".to_string()))
        );
    }

    #[test]
    fn a_non_base64_value_is_reported_instead_of_guessed() {
        let error = legacy_plaintext("plaintext-written-elsewhere").expect_err("not base64");
        assert!(error.contains("could not be decoded"), "{error}");
    }

    #[test]
    fn a_migrated_value_opens_with_the_envelope_decoder() {
        let legacy = general_purpose::STANDARD.encode("row-password");
        let plaintext = legacy_plaintext(&legacy)
            .expect("classify legacy")
            .expect("legacy plaintext");
        let resealed = seal(&plaintext).expect("seal legacy value");

        assert_eq!(open(&resealed), Ok("row-password".to_string()));
        assert_ne!(resealed, legacy);
        assert_eq!(legacy_plaintext(&resealed), Ok(None));
    }

    #[test]
    fn column_labels_are_the_database_column_names() {
        assert_eq!(CredentialColumn::Password.label(), "password_encrypted");
        assert_eq!(
            CredentialColumn::AccessToken.label(),
            "access_token_encrypted"
        );
        assert_eq!(
            CredentialColumn::RefreshToken.label(),
            "refresh_token_encrypted"
        );
    }
}
