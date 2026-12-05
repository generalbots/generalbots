//! `POST /api/sheet/credential/resolve` (#3198).
//!
//! The data-connector workspace keeps only a reference; resolving it is the
//! server's job. The answer carries the field names of the secret and a fixed
//! redacted reference — never the path, never a value.

use crate::auth::{resolve_user_id, SheetError, SheetUser};
use crate::credentials::{parse_reference, resolve, CredentialSummary};
use axum::{extract::Extension, Json};
use serde::{Deserialize, Serialize};

/// Body of the resolve call: a reference, nothing else.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CredentialResolveRequest {
    #[serde(default, alias = "credentialRef", alias = "credential_ref")]
    pub reference: String,
}

/// Resolves a `vault://` reference against the server secret store.
pub async fn handle_resolve_credential(
    user: Option<Extension<SheetUser>>,
    Json(req): Json<CredentialResolveRequest>,
) -> Result<Json<CredentialSummary>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let reference = parse_reference(&req.reference).map_err(|error| error.refusal())?;
    let summary = resolve(&reference).await.map_err(|error| error.refusal())?;
    // The path and the values stay server-side; only the field count is logged.
    log::info!(
        "sheet credential resolved for {user_id}: fields={} redacted=true",
        summary.fields.len()
    );
    Ok(Json(summary))
}

#[cfg(test)]
#[path = "credential_tests.rs"]
mod credential_tests;
