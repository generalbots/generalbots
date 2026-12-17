//! #4207 — upgrade paragraph-only copies of existing DOCX documents to the
//! shared table HTML model when the stored package still matches their text.

use crate::state::DocState;
use crate::storage_core::{get_user_docs_path, html_to_paragraphs};

/// Replaces the old flattened paragraph HTML with the shared table model only
/// when the paragraphs still match exactly; divergent user edits are kept.
pub fn upgrade_stored_table_html(stored_html: &str, package_bytes: &[u8]) -> Option<String> {
    if stored_html.to_ascii_lowercase().contains("<table") {
        return None;
    }
    let imported = crate::storage_docx::convert_docx_to_html(package_bytes).ok()?;
    if !imported.to_ascii_lowercase().contains("<table") {
        return None;
    }
    if html_to_paragraphs(&imported) != html_to_paragraphs(stored_html) {
        return None;
    }
    Some(imported)
}

/// Load-time upgrade hook for existing stored documents.
pub async fn upgrade_loaded_content(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    content: &mut String,
) {
    let path = format!("{}/{}.docx", get_user_docs_path(user_identifier), doc_id);
    if let Ok(package_bytes) = state.drive.get_object(&state.bucket_name, &path).await {
        if let Some(upgraded) = upgrade_stored_table_html(content, &package_bytes) {
            *content = upgraded;
        }
    }
}
