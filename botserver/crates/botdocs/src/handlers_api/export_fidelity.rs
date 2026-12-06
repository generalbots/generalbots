//! #3264 — the headers that tell a DOCX export caller how faithful the bytes
//! are.
//!
//! Split from the handler so the contract "a rebuild is never labelled
//! `preserved`" is testable without a running server or a stored document.

use axum::http::{HeaderMap, HeaderValue};

use crate::docx_patch::DocxPatchReport;
use crate::storage_docx_source::DocxFidelity;

pub(crate) const CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
pub(crate) const FIDELITY_HEADER: &str = "x-gb-docx-fidelity";
/// Named only when the package was not patched (`degraded`/`regenerated`).
pub(crate) const REASON_HEADER: &str = "x-gb-docx-fidelity-reason";
pub(crate) const PRESERVED_HEADER: &str = "x-gb-docx-paragraphs-preserved";
pub(crate) const RE_EMITTED_HEADER: &str = "x-gb-docx-paragraphs-re-emitted";
pub(crate) const WARNINGS_HEADER: &str = "x-gb-docx-patch-warnings";

fn insert_count(headers: &mut HeaderMap, name: &'static str, count: usize) {
    // The value is machine-made (a `usize`); an invalid one is simply omitted.
    if let Ok(value) = HeaderValue::from_str(&count.to_string()) {
        headers.insert(name, value);
    }
}

fn insert_text(headers: &mut HeaderMap, name: &'static str, text: &str) {
    if let Ok(value) = HeaderValue::from_str(text) {
        headers.insert(name, value);
    }
}

/// Headers for one DOCX export.
///
/// `fidelity` is the label the client sees and it comes straight from how the
/// bytes were produced: only a patched (or untouched) stored package is
/// `preserved`; a package that existed but could not be patched is `degraded`
/// and no package at all is `regenerated`. `reason` carries the typed code of
/// the refusal and is present for every rebuild, never for `preserved`.
pub(crate) fn docx_headers(
    fidelity: DocxFidelity,
    patch: &DocxPatchReport,
    reason: Option<&str>,
) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static(CONTENT_TYPE),
    );
    headers.insert(FIDELITY_HEADER, HeaderValue::from_static(fidelity.as_str()));
    insert_count(&mut headers, PRESERVED_HEADER, patch.preserved);
    insert_count(&mut headers, RE_EMITTED_HEADER, patch.re_emitted);
    if patch.is_refused() {
        insert_text(&mut headers, WARNINGS_HEADER, &patch.warning_codes());
    }
    if let Some(reason) = reason {
        insert_text(&mut headers, REASON_HEADER, reason);
    }
    headers
}

#[cfg(test)]
#[path = "export_fidelity_tests.rs"]
mod tests;
