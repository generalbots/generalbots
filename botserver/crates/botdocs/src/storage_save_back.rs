//! #3267 — write a Drive document back to the object it was opened from.
//!
//! Opening a Drive file in Docs records a *source binding* (bucket, key, version,
//! size) in a sidecar beside the document. A save then keeps the Docs copy — the
//! editor's own store — and additionally patches the opened object in place, so
//! the file the user believes they are editing really changes.
//!
//! Contract:
//! * the destination is re-authorized against the caller's tenant before any
//!   read or write; a read-only destination is a typed refusal;
//! * public links on the key are revoked *before* the new bytes land
//!   (GHSA-7g4m-qrx4-c49j), and a failed revocation fails closed;
//! * a source that moved on since it was opened is refused with
//!   `doc_save_conflict` carrying both versions, unless the caller retries with
//!   `overwrite:true` — the newer remote bytes are never lost silently;
//! * the response always names the object written, whether it was overwritten,
//!   and the sizes/versions around the write.
//!
//! Only `.docx` (text patched into the original package, #2042) and `.html`
//! can carry an in-place edit today; every other format keeps the Docs copy and
//! says so in the response instead of pretending the source was updated.

mod payload;
mod store;
mod write;

pub use payload::{
    SaveBackOutcome, describe_namespace_target, describe_unbound_source,
    describe_unwritten_source, save_with_write_back,
};
pub use store::{
    DOCX_CONTENT_TYPE, DriveSaveBackStore, SaveBackPolicy, SaveBackRequest, SaveBackStore,
    SaveFidelity, SourceBinding, TenantSaveBackPolicy, object_version,
};
pub use write::{SaveBackPlan, SourceSaveBack};

#[cfg(test)]
#[path = "storage_save_back_test_support.rs"]
mod test_support;
#[cfg(test)]
#[path = "storage_save_back_refusal_tests.rs"]
mod refusal_tests;
#[cfg(test)]
#[path = "storage_save_back_tests.rs"]
mod tests;
