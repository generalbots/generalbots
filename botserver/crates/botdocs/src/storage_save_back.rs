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
//!
//! #3264 — a `.docx` whose patch cannot be applied is refused with
//! `doc_save_fidelity_refused` and the opened file stays byte-for-byte
//! untouched; the Docs copy still holds the edit and the response says
//! `fidelity:"model_only"` plus the typed reason. Rebuilding the package from
//! the flattened text model happens only when the caller sends
//! `allow_regenerate:true`, is reported as `regenerated`, and is never labelled
//! `preserved`.

pub(crate) use payload::apply_package_refusal;
mod payload;
mod lower_fidelity;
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
#[path = "storage_save_back_regenerate_tests.rs"]
mod regenerate_tests;
#[cfg(test)]
#[path = "storage_save_back_cold_tests.rs"]
mod cold_tests;
#[cfg(test)]
#[path = "storage_save_back_table_tests.rs"]
mod table_tests;
#[cfg(test)]
#[path = "storage_save_back_tests.rs"]
mod tests;
