//! DOCX fidelity helpers (#4248, #4255, #4256, #4257, #4258).
//!
//! Keeps editor formatting and significant spaces, refuses edits that would
//! detach review/field/bookmark/note anchors, and validates section, header,
//! list and floating-object preservation around body patches.

pub mod format;
pub mod package;
pub mod rich;
pub mod source;
pub mod validate;

pub use format::{patch_rich_paragraph, FidelitySplice, RichPatchResult};
pub use package::{
    list_restarts_from_numbering, section_summaries_from_document,
    validate_package_fidelity, validate_sections_in_package, HeaderFooterRef, ListRestart,
    SectionSummary,
};
pub use rich::{parse_editor_paragraphs, CharStyle, RichParagraph, RichRun};
pub use source::{parse_source_paragraph, Marker, SourceParagraph, SourceRun};
pub use validate::{
    fingerprint_document, validate_document_preservation, validate_review_pairing,
    validate_text_edit_allowed, AnchorMark, StructuralFingerprint,
};
