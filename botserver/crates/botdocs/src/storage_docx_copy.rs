//! #4210 — persist an explicitly requested lower-fidelity DOCX rebuild as a
//! distinct sibling copy, never replacing the stored package or fingerprint.

use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_docx_source::DOCX_CONTENT_TYPE;

/// Distinct sibling key for a lower-fidelity rebuild of `key`: the opened or
/// stored package is never replaced by a regenerated copy.
pub(crate) fn regenerated_copy_key(key: &str) -> String {
    match key.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty() && !extension.is_empty() && !extension.contains('/') =>
        {
            format!("{stem}.regenerated.{extension}")
        }
        _ => format!("{key}.regenerated"),
    }
}

/// Write the rebuilt bytes to `<doc_id>.regenerated.docx` beside the Docs copy.
/// The stored package, its fingerprint and the process cache stay untouched so
/// recoverable formatting is never replaced by regenerated text.
pub(crate) async fn persist_regenerated_copy(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let source = format!("{}/{}.docx", get_user_docs_path(user_identifier), doc_id);
    let destination = regenerated_copy_key(&source);
    // GHSA-7g4m-qrx4-c49j — a copy overwrites any existing key of the same
    // name, so revoke public links before writing; tests skip the DB lookup.
    #[cfg(test)]
    let skip_revoke = state.skip_public_link_revocation;
    #[cfg(not(test))]
    let skip_revoke = false;
    if !skip_revoke {
        botdrive::drive_handlers::revoke_links_for_pool(
            &state.pool,
            &state.bucket_name,
            &destination,
        )
        .map_err(|error| format!("revoke public links for {destination}: {error}"))?;
    }
    state
        .drive
        .put_object(
            &state.bucket_name,
            &destination,
            bytes.to_vec(),
            Some(DOCX_CONTENT_TYPE),
        )
        .await
        .map_err(|error| format!("Failed to store the regenerated DOCX copy: {error}"))?;
    Ok(destination)
}
