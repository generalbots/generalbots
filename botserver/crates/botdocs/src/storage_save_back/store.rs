//! Object-store surface, binding and policy for the Docs save-back (#3267).
//!
//! Split from `storage_save_back` to keep every file inside the project size
//! limit; nothing here knows about HTTP or the Docs copy.

use std::sync::Arc;

use botlib::traits::{
    BoxFutureOptionDriveMeta, BoxFutureUnit, BoxFutureVecU8, DriveObjectMetadata, DriveRepository,
};
use serde_json::{Value, json};

use crate::state::{DbPool, DocState};
use crate::storage_core::{get_user_docs_path, sanitize_owner};
use crate::storage_docx_source::DocxRegenerate;
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::DriveSource;

/// Content type of the package the editor patches in place.
pub const DOCX_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
pub(crate) const HTML_CONTENT_TYPE: &str = "text/html; charset=utf-8";
const BINDING_SUFFIX: &str = ".source.json";

/// The object-store operations a save-back needs, narrowed from
/// [`DriveRepository`] so the contract can be exercised without a live bucket.
pub trait SaveBackStore: Send + Sync + std::fmt::Debug {
    fn read(&self, bucket: &str, key: &str) -> BoxFutureVecU8;
    fn write(&self, bucket: &str, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit;
    fn metadata(&self, bucket: &str, key: &str) -> BoxFutureOptionDriveMeta;
    fn delete(&self, bucket: &str, key: &str) -> BoxFutureUnit;
}

/// [`SaveBackStore`] over the runtime Drive repository.
#[derive(Debug)]
pub struct DriveSaveBackStore {
    drive: Arc<dyn DriveRepository>,
}

impl DriveSaveBackStore {
    pub fn from_state(state: &DocState) -> Self {
        Self {
            drive: Arc::clone(&state.drive),
        }
    }
}

impl SaveBackStore for DriveSaveBackStore {
    fn read(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        self.drive.get_object(bucket, key)
    }

    fn write(&self, bucket: &str, key: &str, bytes: Vec<u8>, content_type: &str) -> BoxFutureUnit {
        self.drive
            .put_object(bucket, key, bytes, Some(content_type))
    }

    fn metadata(&self, bucket: &str, key: &str) -> BoxFutureOptionDriveMeta {
        self.drive.get_object_metadata(bucket, key)
    }

    fn delete(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        self.drive.delete_object(bucket, key)
    }
}

fn trimmed(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

/// Version token of a remote object. S3 has no version numbers here, so the
/// ETag is the identity; a store without one falls back to modification time
/// and finally to the size, which still detects the common "someone replaced
/// the file" case.
pub fn object_version(metadata: &DriveObjectMetadata) -> String {
    if let Some(etag) = trimmed(metadata.etag.as_deref()) {
        return etag.to_string();
    }
    if let Some(modified) = trimmed(metadata.last_modified.as_deref()) {
        return format!("mtime:{modified}");
    }
    format!("size:{}", metadata.size)
}

/// The Drive object a document was opened from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceBinding {
    pub bucket: String,
    pub key: String,
    /// Version recorded when the file was opened or last written back.
    pub version: String,
    pub size: u64,
}

impl SourceBinding {
    /// Sidecar holding the binding, in the caller's own docs namespace.
    pub fn sidecar_key(user_identifier: &str, doc_id: &str) -> String {
        format!(
            "{}/{doc_id}{BINDING_SUFFIX}",
            get_user_docs_path(user_identifier)
        )
    }

    pub fn to_json(&self) -> Value {
        json!({
            "bucket": self.bucket,
            "key": self.key,
            "version": self.version,
            "size": self.size,
        })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let bucket = trimmed(value.get("bucket").and_then(Value::as_str))?;
        let key = trimmed(value.get("key").and_then(Value::as_str))?;
        Some(Self {
            bucket: bucket.to_string(),
            key: key.to_string(),
            version: trimmed(value.get("version").and_then(Value::as_str))
                .unwrap_or_default()
                .to_string(),
            size: value.get("size").and_then(Value::as_u64).unwrap_or(0),
        })
    }
}

/// How faithfully the write landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFidelity {
    /// The DOCX package beside the document was kept or patched in place.
    Preserved,
    /// The opened object itself was patched.
    InPlace,
    /// #3264 — the caller explicitly opted into rebuilding the opened package
    /// from the flattened model; formatting the model cannot express is gone.
    Regenerated,
    /// #3264 — only the Docs copy was written and the opened file (or the
    /// stored DOCX package) is byte-for-byte untouched. `fidelity_reason` on
    /// the response carries the typed code.
    ModelOnly,
}

impl SaveFidelity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preserved => "preserved",
            Self::InPlace => "in_place",
            Self::Regenerated => "regenerated",
            Self::ModelOnly => "model_only",
        }
    }
}

/// One save request, as the storage layer needs it.
#[derive(Debug, Default)]
pub struct SaveBackRequest<'a> {
    pub content: &'a str,
    /// Document title, used only when the caller allows a rebuild.
    pub title: &'a str,
    pub overwrite: bool,
    /// Source named by the caller when no binding exists yet.
    pub requested: Option<&'a DriveSource>,
    /// #3264 — whether this caller permits rebuilding the package from the
    /// flattened model when it cannot be patched. Defaults to `Refuse`.
    pub regenerate: DocxRegenerate,
    /// #3710 — the sidecar version the caller loaded. `None` keeps the
    /// historical unconditional write; `Some` makes the Docs copy a conditional
    /// write that refuses a stale body with `409`.
    pub expected_version: Option<u64>,
}

/// Tenant gate and link revocation, injected so the contract is testable
/// without a database.
pub trait SaveBackPolicy: Send + Sync {
    /// May this caller write `bucket/key`? `Err(ReadOnly)` means no.
    fn authorize(&self, bucket: &str, key: &str) -> Result<(), SaveBackError>;
    /// Revoke every live public link on `bucket/key`. Failure fails closed.
    fn revoke(&self, bucket: &str, key: &str) -> Result<(), String>;
}

/// Production policy: the shared tenant gate plus the Drive link store.
pub struct TenantSaveBackPolicy<'a> {
    pool: &'a DbPool,
    default_bucket: &'a str,
    user_id: &'a str,
}

impl<'a> TenantSaveBackPolicy<'a> {
    pub fn new(pool: &'a DbPool, default_bucket: &'a str, user_id: &'a str) -> Self {
        Self {
            pool,
            default_bucket,
            user_id,
        }
    }
}

impl SaveBackPolicy for TenantSaveBackPolicy<'_> {
    fn authorize(&self, bucket: &str, key: &str) -> Result<(), SaveBackError> {
        let access = botdrive::tenant_access::authorize(
            self.pool,
            botdrive::tenant_access::BucketRequest::new(self.user_id, self.default_bucket, bucket),
        );
        let read_only = SaveBackError::ReadOnly {
            bucket: bucket.to_string(),
            key: key.to_string(),
        };
        if !access.is_allowed() {
            return Err(read_only);
        }
        // Same tenant is not the same user: another member's `users/<other>/`
        // file inside a shared bucket stays read-only for this caller.
        let owner = sanitize_owner(self.user_id);
        if !botdrive::tenant_access::path_belongs_to_owner(key, &owner) {
            return Err(read_only);
        }
        Ok(())
    }

    fn revoke(&self, bucket: &str, key: &str) -> Result<(), String> {
        botdrive::drive_handlers::revoke_links_for_pool(self.pool, bucket, key)
    }
}
