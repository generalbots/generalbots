//! Pure-Rust OOXML/XML core boundary and portable rendering primitives.
//!
//! This crate owns envelope validation, bounded OPC inventory, lossless XML
//! source maps, revision-bound targets, immutable splices, candidate
//! verification and the recoverable conditional-commit protocol, plus the
//! portable display list, deterministic text shaping, worksheet viewport,
//! static slide scene, constrained document pagination, Project Gantt
//! geometry, bounded native/WASM bridge and semantic preview comparison.
//!
//! It has no dependency on any app crate, HTTP layer, credential service,
//! database, renderer or native codec; the only dependency is pure-Rust
//! DEFLATE (`flate2` with its pure-Rust backend). The bounded WASM ABI module
//! uses checked raw-memory operations and is compiled only for
//! `wasm32-unknown-unknown`.

pub mod body_edit;
pub mod bridge;
pub mod compare;
pub mod compare_office;
pub mod display_list;
pub mod edit;
pub mod error;
pub mod fixture;
pub mod format;
pub mod formatted_range;
mod formatted_range_codec;
pub mod gantt;
pub mod input;
pub mod limits;
pub mod opc;
pub mod pagination;
pub mod report;
pub mod scene;
pub mod sha256;
pub mod slide_group;
pub mod slide_group_codec;
pub mod text;
pub mod text_revision;
mod text_revision_codec;
pub mod transaction;
pub mod units;
pub mod verify;
pub mod viewport;
pub mod xlsb_layout;
pub mod xlsb_records;
pub mod xlsb_preview;
pub mod xml;
pub mod zip;

#[cfg(target_arch = "wasm32")]
pub mod wasm;

pub use edit::{
    apply_splices, apply_xml_splices, escape_xml, resolve_operation, selector_value,
    EditOperation, ElementStep, EscapeContext, Splice, TargetSelector,
};
pub use error::CoreError;
pub use format::{DeclaredFormat, DocumentFormat, EnvelopeKind};
pub use input::{detect_envelope, validate_envelope, ValidatedInput};
pub use limits::Limits;
pub use opc::content_types::ContentTypes;
pub use opc::inventory::{MemberRole, OpcMember, OpcPackage, PackageProfile};
pub use opc::relationships::{
    rels_part_to_owner, traverse_parts, verify_external_targets, Relationship, Relationships,
    TargetMode,
};
pub use report::{CheckStatus, EvidenceItem, VerificationCheck, VerificationReport};
pub use sha256::{hex, sha256};
pub use transaction::{
    commit, prepare_commit, prepare_verified_commit, rebuild_source_map, CommitBackend,
    CommitIdentity, CommitOutcome, CommitOutcomeStatus, CommitRequest, MemoryBackend,
    PreparedCommit, SourceMapSummary,
};
pub use verify::{
    verify_and_require, verify_candidate, AllowedChange, EffectKind, ReopenedCandidate,
    RequiredValue, SemanticEffect, VerificationOutcome, VerificationRequest,
};
pub use xml::{XmlAttribute, XmlElement, XmlMisc, XmlSourceMap, XmlText};
pub use zip::{ZipArchive, ZipMember};

/// Version of the portable display-list record schema.
pub const SCHEMA_VERSION: u32 = 1;

/// Crate version string included in render environment records.
pub const RENDERER_VERSION: &str = concat!("botooxml/", env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod tests;
#[cfg(test)]
mod wasm_tests;
