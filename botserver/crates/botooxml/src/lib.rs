//! Pure-Rust OOXML/XML core boundary.
//!
//! This crate owns envelope validation, bounded OPC inventory, lossless XML
//! source maps, revision-bound targets, immutable splices, candidate
//! verification and the recoverable conditional-commit protocol. It has no
//! dependency on any app crate, HTTP layer, credential service, database,
//! renderer or native codec; the only dependency is pure-Rust DEFLATE.

#![forbid(unsafe_code)]

pub mod edit;
pub mod error;
pub mod format;
pub mod input;
pub mod limits;
pub mod opc;
pub mod report;
pub mod sha256;
pub mod transaction;
pub mod verify;
pub mod xml;
pub mod zip;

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
pub use report::{
    CheckStatus, EvidenceItem, VerificationCheck, VerificationReport,
};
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

#[cfg(test)]
mod tests;
