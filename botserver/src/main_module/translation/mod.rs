//! Translation workspace (#3096).
//!
//! GB7 could translate inside a chat turn but had no workspace: no glossary to
//! enforce, no reviewable draft, no strategy a reviewer could choose in plain
//! language and no budget to spend against. This module owns all four.
//!
//! The shape of the feature:
//!
//! - **Detection** (`detect`) names the source language locally, so a document
//!   with no tag costs nothing to classify.
//! - **Segmentation** (`segments`) turns a document into reviewable slices:
//!   source and target side by side, one row per slice.
//! - **Strategies** (`strategy`) are three named ways of translating, each with
//!   its cost and latency in words; no model id is ever shown or accepted.
//! - **Glossaries** (`glossary`, `store_glossary`) are enforced verbatim on the
//!   model output, on a reviewer's edit and in an approved version.
//! - **Drafts and versions** (`store`, `store_versions`) keep every approval as
//!   a numbered snapshot that stays restorable.
//! - **The run lifecycle** (`job`, `store_job`) queues a start request, moves
//!   it through running to done, failed or cancelled, records a typed reason
//!   on every stop, and answers a repeated request with the job it already has.
//! - **Budget** (`budget`) prices a run from the deployment's rates and stops
//!   it at the caller's cap.
//! - **The engine** (`engine`, `engine_stream`) resolves the same per-bot
//!   provider a chat turn uses, sanitises every segment and charges every call.
//! - **The HTTP surface** (`handlers`) is authenticated, scoped to the caller
//!   and answers sanitized errors only.
//!
//! `diesel migration run`, `diesel print-schema` and the `botschema` update are
//! pending: the tables live in migration `6.9.11-translation_workspace` and this
//! module reads them through raw SQL, so no `table!` is declared outside
//! `botschema` (#1497).

pub mod budget;
pub mod detect;
pub mod engine;
pub mod engine_stream;
pub mod glossary;
pub mod handlers;
pub mod job;
pub mod prompt;
pub mod sanitize;
pub mod segments;
pub mod store;
pub mod store_glossary;
pub mod store_job;
pub mod store_spend;
pub mod store_versions;
pub mod strategy;
pub mod types;

pub use handlers::router;
pub use types::{
    BudgetReport, Draft, DraftSummary, Glossary, GlossaryDifference, GlossaryTerm, JobFailure,
    JobMode, JobRun, Segment, Strategy, Version, VersionDetail,
};

#[path = "fixture_tests.rs"]
#[cfg(test)]
mod fixture_tests;
