//! Server-side resolution of `vault://` credential references (#3198).
//!
//! The data-connector workspace used to keep its credential reference in
//! `localStorage` and "resolve" it with a hard-coded table: no Vault read ever
//! happened, so a real deployment silently connected with mock credentials.
//! This module resolves the reference against the server's secret store and
//! returns a **redacted** summary — the field names that exist, never a path
//! and never a value. A reference that is not in Vault is a typed 4xx
//! (`sheet_credential_not_found`), not a 500.
//!
//! Accepted forms:
//!
//! | Reference | Resolved |
//! |-----------|----------|
//! | `vault://secret/gbo/connectors/acme/db` | every field of that secret |
//! | `vault://secret/gbo/connectors/acme/db#password` | that one field |
//!
//! Only the `secret/gbo/connectors/` namespace is addressable: a sheet
//! connector has no business resolving the deployment's database or mail
//! credentials, and refusing the path keeps this route from doubling as an
//! existence oracle.
//!
//! A reference must be a reference: a literal password, key or token is
//! refused with `sheet_credential_value_rejected` before anything is read.

use std::collections::HashMap;

use axum::http::StatusCode;
use botcoresecrets::SecretsManager;

use crate::auth::SheetError;

/// Prefix a credential reference must carry. A bare value is never accepted.
pub const VAULT_SCHEME: &str = "vault://";
/// Longest path accepted (Vault itself allows far more).
const MAX_PATH_LEN: usize = 200;
/// Only connector credentials may be resolved here. Restricting the namespace
/// keeps the endpoint from becoming an existence oracle over every secret in
/// the deployment (tables, directory, alm, ...).
pub const ALLOWED_PREFIX: &str = "gbo/connectors/";
/// Longest field name accepted.
const MAX_FIELD_LEN: usize = 60;
/// The only text a resolved reference contributes to a response.
pub const REDACTED_REFERENCE: &str = "vault://redacted";

/// Stable refusal codes, part of the API contract.
pub mod credential_codes {
    /// The request carried no reference at all.
    pub const REFERENCE_REQUIRED: &str = "sheet_credential_reference_required";
    /// The reference is not a `vault://` reference (a literal secret was sent).
    pub const VALUE_REJECTED: &str = "sheet_credential_value_rejected";
    /// The reference is syntactically unusable.
    pub const INVALID_REFERENCE: &str = "sheet_credential_reference_invalid";
    /// The secret (or the requested field) does not exist.
    pub const NOT_FOUND: &str = "sheet_credential_not_found";
    /// The secret store could not be reached.
    pub const UNAVAILABLE: &str = "sheet_credential_unavailable";
}

/// A refused credential resolution: a stable code, an English message and the
/// HTTP class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CredentialError {
    pub code: &'static str,
    pub message: &'static str,
    pub status: StatusCode,
}

impl CredentialError {
    const fn unprocessable(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            status: StatusCode::UNPROCESSABLE_ENTITY,
        }
    }

    const fn not_found(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            status: StatusCode::NOT_FOUND,
        }
    }

    const fn unavailable(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            status: StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    /// The JSON error the handler returns.
    #[must_use]
    pub fn refusal(self) -> SheetError {
        (
            self.status,
            axum::Json(serde_json::json!({ "error": self.message, "code": self.code })),
        )
    }
}

/// A parsed `vault://` reference. Deliberately not serializable: it is
/// server-side input, never part of a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultReference {
    /// Logical path below the KV mount, without the `secret/` prefix.
    pub path: String,
    /// Optional field inside the secret.
    pub field: Option<String>,
}

/// What a caller is allowed to learn about a resolved secret.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialSummary {
    /// Always [`REDACTED_REFERENCE`]: the path never leaves the server.
    pub reference: String,
    /// Always true: the response carries no secret value.
    pub redacted: bool,
    /// The requested field, when the reference named one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Sorted field names that exist; never a value.
    pub fields: Vec<String>,
}

/// Parses and validates a reference. A bare value (anything without the
/// scheme) is refused as a secret value, so a pasted password is never stored
/// or echoed by a later error message.
pub fn parse_reference(raw: &str) -> Result<VaultReference, CredentialError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(CredentialError::unprocessable(
            credential_codes::REFERENCE_REQUIRED,
            "A vault:// credential reference is required",
        ));
    }
    let Some(rest) = text.strip_prefix(VAULT_SCHEME) else {
        return Err(CredentialError::unprocessable(
            credential_codes::VALUE_REJECTED,
            "Credential values are not accepted; use a vault:// reference",
        ));
    };
    let (path, field) = match rest.split_once('#') {
        Some((path, field)) => (path, Some(field)),
        None => (rest, None),
    };
    // Normalise before validation: both `secret/gbo/x` and `gbo/x` address the
    // same KV v2 secret and must pass the namespace rule identically.
    let path = path
        .trim()
        .trim_start_matches('/')
        .trim_start_matches("secret/")
        .to_string();
    if !valid_path(&path) {
        return Err(CredentialError::unprocessable(
            credential_codes::INVALID_REFERENCE,
            "A vault:// reference must point under secret/gbo/connectors/",
        ));
    }
    let field = match field.map(str::trim) {
        Some(value) if value.is_empty() => {
            return Err(CredentialError::unprocessable(
                credential_codes::INVALID_REFERENCE,
                "The field after # is empty",
            ))
        }
        Some(value) if !valid_field(value) => {
            return Err(CredentialError::unprocessable(
                credential_codes::INVALID_REFERENCE,
                "A field name may contain letters, digits, dot, dash and underscore",
            ))
        }
        Some(value) => Some(value.to_string()),
        None => None,
    };
    Ok(VaultReference { path, field })
}

fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_LEN
        && path.starts_with(ALLOWED_PREFIX)
        && path.len() > ALLOWED_PREFIX.len()
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != ".."
                && segment
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        })
}

fn valid_field(field: &str) -> bool {
    !field.is_empty()
        && field.len() <= MAX_FIELD_LEN
        && field
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// Redacted shape of a resolved reference. Used for logs and responses; it
/// never contains the path or a value.
#[must_use]
pub fn summary(reference: &VaultReference, fields: Vec<String>) -> CredentialSummary {
    CredentialSummary {
        reference: REDACTED_REFERENCE.to_string(),
        redacted: true,
        field: reference.field.clone(),
        fields,
    }
}

/// Resolves `reference` against the configured secret store.
pub async fn resolve(reference: &VaultReference) -> Result<CredentialSummary, CredentialError> {
    resolve_with(reference, |path| async move { read_secret(&path).await }).await
}

async fn read_secret(path: &str) -> Result<HashMap<String, String>, CredentialError> {
    let manager = SecretsManager::get_clone().map_err(|error| {
        log::warn!("sheet credential: secret store unavailable: {error}");
        CredentialError::unavailable(
            credential_codes::UNAVAILABLE,
            "The secret store is not available",
        )
    })?;
    manager.get_secret(path).await.map_err(|error| {
        log::warn!("sheet credential: secret read failed: {error}");
        CredentialError::unavailable(credential_codes::UNAVAILABLE, "The secret could not be read")
    })
}

/// Pure core of [`resolve`]: the reader is injected so the resolution and
/// redaction contract is testable without a live Vault.
pub async fn resolve_with<F, Fut>(
    reference: &VaultReference,
    read: F,
) -> Result<CredentialSummary, CredentialError>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<HashMap<String, String>, CredentialError>>,
{
    let data = read(reference.path.clone()).await?;
    // Vault answers an unknown path with the env fallback or an empty map;
    // both mean "this secret is not there", which is a 4xx, never a 500.
    if data.is_empty() {
        return Err(CredentialError::not_found(
            credential_codes::NOT_FOUND,
            "The referenced secret does not exist",
        ));
    }
    if let Some(field) = reference.field.as_deref() {
        if !data.contains_key(field) {
            return Err(CredentialError::not_found(
                credential_codes::NOT_FOUND,
                "The referenced secret has no such field",
            ));
        }
    }
    let mut fields: Vec<String> = data.keys().cloned().collect();
    fields.sort();
    Ok(summary(reference, fields))
}

#[cfg(test)]
#[path = "credentials_tests.rs"]
mod credentials_tests;
