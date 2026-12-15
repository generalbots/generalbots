//! #3722 — active-content sanitization for the Docs export surfaces.
//!
//! Exports are generated from the editor model, but a document can contain
//! pasted HTML, remote images or embedded objects. These helpers apply the
//! shared policy and keep the receipt in the exported file instead of exposing
//! a partial claim in the handler.

use botsecurity_core::office_active_content::{sanitize_html_fragment, ConversionSurface};

/// Sanitizes editor HTML before it becomes Markdown.
pub(super) fn sanitize_markdown(content: &str) -> String {
    let sanitized = sanitize_html_fragment(content, ConversionSurface::Export);
    let mut markdown = crate::utils::html_to_markdown(&sanitized.html);
    let receipt = sanitized.receipt.html_comment();
    if !receipt.is_empty() {
        markdown.push_str("\n\n");
        markdown.push_str(&receipt);
    }
    markdown
}

/// Sanitizes editor HTML and appends the bounded receipt comment.
pub(super) fn sanitize_html(content: &str) -> String {
    let sanitized = sanitize_html_fragment(content, ConversionSurface::Export);
    let receipt = sanitized.receipt.html_comment();
    format!("{}{}", sanitized.html, receipt)
}
