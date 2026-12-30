//! DOCX fidelity helpers (#4248, #4255, #4256, #4257, #4258).
//!
//! Keeps editor formatting and significant spaces, refuses edits that would
//! detach review/field/bookmark/note anchors, and validates section, header,
//! list and floating-object preservation around body patches.

pub mod anchors;
pub mod display;
pub mod fields;
pub mod fingerprint;
pub mod format;
pub mod notes;
pub mod package;
pub mod review;
pub mod revisions;
pub mod rich;
pub mod sections;
pub mod source;
pub mod story_map;
pub mod styles;
pub mod validate;

pub use anchors::{
    snapshot_bookmarks, BookmarkOwnership, BookmarkSnapshot, StoryLocation,
};
pub use display::{
    attach_unsupported_display, is_local_reference, record_unsupported_display,
    UnsupportedDisplayRecord,
};
pub use fields::{
    field_structures_in_part, snapshot_fields, validate_field_structure, FieldKind, FieldSnapshot,
    FieldStructure, ToggleState,
};
pub(crate) use field_depth::FieldDepthMap;
mod field_depth;
pub use fingerprint::{
    count_logical_floating_objects, fingerprint_document, AnchorMark, StructuralFingerprint,
};
pub use format::{patch_rich_paragraph, FidelitySplice, RichPatchResult};
pub use notes::{
    note_references_in_part, parse_note_part, resolve_note_links, validate_note_parts, NoteKind,
    NoteLink, NotePartSnapshot, NoteReference,
};
pub use package::{
    list_restarts_from_numbering, validate_package_fidelity, validate_sections_in_package,
    ListRestart,
};
pub use rich::{parse_editor_paragraphs, CharStyle, RichParagraph, RichRun};
pub use sections::{
    even_and_odd_headers_enabled, section_summaries_from_document, HeaderFooterRef, SectionSummary,
};
pub use source::{
    parse_source_paragraph, parse_source_paragraph_with_depth,
    parse_source_paragraph_with_styles, parse_source_paragraph_with_styles_depth,
    Marker, SourceParagraph, SourceRun,
};
pub use revisions::{
    decide_revision, document_view, list_pending_revisions, track_replacement,
    DecideRevisionRequest, PendingRevision, ParagraphRevisionView, RevisionDocumentView,
    RevisionError as TextRevisionError, RevisionSpan, TrackReplacementRequest,
};
pub use styles::StyleTable;
pub use story_map::{
    build_story_map, story_kind_for_part, StoryBoundary, StoryBoundaryKind, StoryHandle, StoryKind,
    StoryMap, StoryMapError, StoryNode, StoryNodeKind,
};
pub use validate::{
    validate_document_preservation, validate_review_pairing, validate_text_edit_allowed,
    validate_text_edit_allowed_with_depth,
};

#[cfg(test)]
#[path = "../docx_fidelity_4257_support.rs"]
mod docx_fidelity_4257_support;
#[cfg(test)]
#[path = "../docx_fidelity_4257_tests.rs"]
mod docx_fidelity_4257_tests;
#[cfg(test)]
#[path = "../docx_fidelity_4257_patch_tests.rs"]
mod docx_fidelity_4257_patch_tests;
