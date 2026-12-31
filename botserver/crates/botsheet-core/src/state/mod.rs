use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use botcore::shared::analytics::MetricsCollector;
use uuid::Uuid;

use crate::sessions::SessionStore;
use crate::types::{Spreadsheet, SpreadsheetMetadata};

pub mod save_back;
pub use save_back::{
    PendingWriteRecord, SaveBackCode, SaveBackJournal, SaveBackPolicy, SaveBackState,
    SaveBackWriter,
};
mod save_back_committed;
pub use save_back_committed::{CommittedWriteRecord, SaveBackLedger};

/// #2459 — runtime-wide metrics handle. The runtime sets it once at boot with
/// the very collector the exporter scrapes, so states built here share it.
static METRICS: OnceLock<MetricsCollector> = OnceLock::new();

/// Install the shared office-metrics collector (idempotent, called at boot).
pub fn set_metrics_collector(collector: MetricsCollector) {
    if METRICS.set(collector).is_err() {
        log::warn!("botsheet-core: metrics collector already initialized");
    }
}

/// #2459 — the same collector the exporter scrapes, for callers outside
/// botsheet-core (e.g. the HTTP latency middleware). Initialising on demand
/// keeps the first request safe; boot normally installs it before serving.
pub fn metrics_collector() -> MetricsCollector {
    METRICS.get_or_init(MetricsCollector::new).clone()
}

/// #2459 — record one workbook recalculation duration into the shared
/// collector. `recalculate_workbook` is synchronous and is called from both
/// async handlers and plain code, so the async hook is driven without ever
/// blocking a live runtime: a running runtime gets a detached task, and plain
/// code gets a tiny current-thread runtime. No file name or user id is passed;
/// the hook only sees the opaque `app="sheet"` scope.
pub(crate) fn record_recalc_duration(duration_ms: f64) {
    if !duration_ms.is_finite() || duration_ms < 0.0 {
        return;
    }
    let collector = METRICS.get_or_init(MetricsCollector::new).clone();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            botcore::shared::analytics::track_office_recalc(&collector, "sheet", None, duration_ms)
                .await;
        });
        return;
    }
    match tokio::runtime::Builder::new_current_thread().build() {
        Ok(runtime) => runtime.block_on(async {
            botcore::shared::analytics::track_office_recalc(&collector, "sheet", None, duration_ms)
                .await;
        }),
        Err(e) => log::warn!("botsheet-core: cannot record recalc duration: {e}"),
    }
}

/// Post-save hook that runs after `save_sheet_to_drive` persists the JSON.
///
/// Used by the `botsheet` crate to write the package back to the original xlsx
/// in Drive. It reports what the export did (which cells were preserved
/// verbatim and which were re-emitted, #3265) **and** whether the file write
/// itself completed (#3272). The write is awaited with a bounded timeout
/// instead of running detached, so a failed or pending write is part of the
/// save result.
pub type SheetSaveHook = Arc<dyn SaveBackWriter>;

#[derive(Clone)]
pub struct SheetState {
    pub drive: Option<Arc<dyn DriveOps>>,
    pub on_save: Option<SheetSaveHook>,
    /// Live in-memory document sessions (#789): shared state, oplog,
    /// versioning, debounced persistence and idle eviction.
    pub sessions: SessionStore,
    /// #2459 — shared office metrics (workbook memory, export duration).
    pub metrics_collector: Arc<MetricsCollector>,
}

impl SheetState {
    pub fn new(drive: Option<Arc<dyn DriveOps>>) -> Self {
        Self {
            drive,
            on_save: None,
            sessions: SessionStore::default(),
            metrics_collector: Arc::new(METRICS.get_or_init(MetricsCollector::new).clone()),
        }
    }
}

/// Stable content identity for a workbook object. ETag/version remain the
/// authoritative storage markers when an adapter exposes them; the digest is
/// the common fallback that all backends can compare.
pub fn sheet_content_digest(bytes: &[u8]) -> String {
    let digest = Uuid::new_v5(&Uuid::NAMESPACE_URL, bytes)
        .simple()
        .to_string();
    format!("v5:{digest}")
}

/// Version markers returned with a stored workbook.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetObjectVersion {
    pub version: Option<String>,
    pub etag: Option<String>,
    pub digest: Option<String>,
}

impl SheetObjectVersion {
    pub fn is_known(&self) -> bool {
        self.version.is_some() || self.etag.is_some() || self.digest.is_some()
    }

    /// True when every shared authoritative field matches. Content digest
    /// wins when both sides carry one; version/ETag are fallbacks.
    pub fn matches(&self, current: &Self) -> bool {
        if let (Some(expected), Some(actual)) = (&self.digest, &current.digest) {
            return expected == actual;
        }
        if let (Some(expected), Some(actual)) = (&self.version, &current.version) {
            return expected == actual;
        }
        if let (Some(expected), Some(actual)) = (&self.etag, &current.etag) {
            return expected == actual;
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct StoredSheetObject {
    pub bytes: Vec<u8>,
    pub version: SheetObjectVersion,
}

/// Result of a conditional workbook write that could not be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionalSheetWriteError {
    /// The stored object no longer matches the revision the caller loaded.
    Conflict { current: SheetObjectVersion },
    /// The backend cannot perform the conditional write.
    Unsupported,
    /// The caller did not provide a comparable expected revision.
    MissingPrecondition,
    /// Any other storage failure; the object is expected to be unchanged.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetWriteError {
    Conflict { current: SheetObjectVersion },
    MissingPrecondition,
    Storage(String),
    Serialization(String),
}

impl std::fmt::Display for SheetWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Conflict { .. } => write!(f, "sheet revision conflict"),
            Self::MissingPrecondition => write!(f, "sheet revision precondition missing"),
            Self::Storage(message) | Self::Serialization(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for SheetWriteError {}

/// Precondition for one guarded writer call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetWritePrecondition {
    /// Legacy callers overwrite whatever is current; the writer still reads
    /// the current version so a concurrent change cannot be silently clobbered.
    Any,
    /// Create-only: the object must not exist yet.
    CreateOnly,
    /// The object must still match the loaded/known revision.
    Match(SheetObjectVersion),
}

#[async_trait]
pub trait DriveOps: Send + Sync {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
    ) -> Result<(), String>;

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String>;

    /// Reads an object together with its version markers. The default derives
    /// a content digest from the bytes; storage adapters that expose ETag or
    /// object version should override so conditional writes use it.
    async fn get_object_versioned(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<StoredSheetObject, String> {
        let bytes = self.get_object(bucket, key).await?;
        let version = SheetObjectVersion {
            digest: Some(sheet_content_digest(&bytes)),
            ..Default::default()
        };
        Ok(StoredSheetObject { bytes, version })
    }

    /// Conditional write. `expected = None` means create-only. The default is
    /// a best-effort preflight compare followed by the adapter's PUT, kept for
    /// in-memory/legacy adapters; the production Drive adapter overrides this
    /// with storage-native If-Match/If-None-Match so the precondition is
    /// enforced atomically across processes.
    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
        expected: Option<&SheetObjectVersion>,
    ) -> Result<SheetObjectVersion, ConditionalSheetWriteError> {
        let current = match self.get_object_versioned(bucket, key).await {
            Ok(stored) => Some(stored.version),
            Err(error) if drive_error_is_not_found(&error) => None,
            Err(error) => return Err(ConditionalSheetWriteError::Failed(error)),
        };
        match expected {
            None => {
                if let Some(current) = current {
                    return Err(ConditionalSheetWriteError::Conflict { current });
                }
            }
            Some(expected) => {
                if !expected.is_known() {
                    return Err(ConditionalSheetWriteError::MissingPrecondition);
                }
                match current {
                    Some(ref current) if expected.matches(current) => {}
                    Some(current) => {
                        return Err(ConditionalSheetWriteError::Conflict { current });
                    }
                    None => {
                        return Err(ConditionalSheetWriteError::Conflict {
                            current: SheetObjectVersion::default(),
                        });
                    }
                }
            }
        }
        let digest = sheet_content_digest(&body);
        self.put_object(bucket, key, body, content_type)
            .await
            .map_err(ConditionalSheetWriteError::Failed)?;
        Ok(SheetObjectVersion {
            digest: Some(digest),
            ..Default::default()
        })
    }

    /// #3576 — optional object size, so an importer can refuse an oversized
    /// file before buffering it. Backends that cannot report a size return
    /// `None` and the caller checks the length after the read instead.
    async fn get_object_metadata(
        &self,
        _bucket: &str,
        _key: &str,
    ) -> Result<Option<u64>, String> {
        Ok(None)
    }

    async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String>;

    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String>;
}

pub fn get_user_sheets_path(user_id: &str) -> String {
    format!("users/{}/sheets", user_id)
}

/// Returns true when the sheet owner is the legacy placeholder, meaning
/// pre-identity sheets remain readable for compatibility (#789).
fn is_legacy_owned(owner: &str) -> bool {
    owner.is_empty() || owner == "default-user"
}

/// Read access rule (#789): the owner, any shared user, and every legacy
/// (pre-identity) sheet are readable; otherwise access is denied.
pub fn can_read_sheet(user_id: &str, sheet: &crate::types::Spreadsheet) -> bool {
    if sheet.owner_id == user_id {
        return true;
    }
    if is_legacy_owned(&sheet.owner_id) {
        return true;
    }
    sheet.acl.contains_key(user_id)
}

/// Write access rule (#789, #3053): owner, legacy sheets, or an explicit
/// write-capable grant. Collab's `editor`/`owner` and the legacy `write`
/// spelling all mean write; `viewer`/`commenter` never do.
pub fn can_write_sheet(user_id: &str, sheet: &crate::types::Spreadsheet) -> bool {
    if sheet.owner_id == user_id {
        return true;
    }
    if is_legacy_owned(&sheet.owner_id) {
        return true;
    }
    matches!(
        sheet
            .acl
            .get(user_id)
            .map(|role| role.trim().to_ascii_lowercase())
            .as_deref(),
        Some("edit" | "editor" | "write" | "owner")
    )
}

/// The share role a caller holds on a workbook, in the vocabulary the
/// range-access rules use (#3303): `owner`, `editor` or `viewer`.
///
/// The role is derived from the same grant table as [`can_write_sheet`], so the
/// permission that decides "may write at all" and the role a range rule names
/// are one decision. A grant recorded by display name only (no resolved id) is
/// not matched here, exactly as in [`can_write_sheet`]; such a caller is a
/// `viewer` and any rule naming another role leaves the range untouched.
#[must_use]
pub fn shared_role(user_id: &str, sheet: &crate::types::Spreadsheet) -> &'static str {
    if sheet.owner_id == user_id || is_legacy_owned(&sheet.owner_id) {
        return "owner";
    }
    match sheet
        .acl
        .get(user_id)
        .map(|role| role.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("edit" | "editor" | "write" | "owner") => "editor",
        _ => "viewer",
    }
}

/// Returns `Ok(())` when the user may mutate the sheet; otherwise an
/// `Access denied` error suitable for a 403-style response.
pub fn ensure_write_allowed(
    user_id: &str,
    sheet: &crate::types::Spreadsheet,
) -> Result<(), String> {
    if can_write_sheet(user_id, sheet) {
        Ok(())
    } else {
        Err("Access denied".to_string())
    }
}

mod drive_catalog;
mod drive_catalog_shared;
use drive_catalog_shared::append_shared_sheets;
pub use drive_catalog::{
    drive_error_is_not_found, list_own_sheets_from_drive, list_sheets_for,
    list_sheets_from_drive, SHEET_NOT_FOUND,
};

mod drive_delete;
pub use drive_delete::delete_sheet_from_drive;

mod persistence;
pub use persistence::{
    load_persisted_sheet_by_id, load_sheet_by_id, load_sheet_by_id_versioned,
    load_sheet_from_drive, persist_sheet_to_drive, persist_sheet_to_drive_guarded,
    resolve_sheet_id, save_sheet_to_drive, save_sheet_to_drive_guarded,
};

mod shared_access;
pub(crate) use shared_access::apply_shared_access_to_cached;
pub use shared_access::{
    persist_share_grant, resolve_shared_sheet_access, resolve_shared_sheet_access_async,
    resolve_shared_sheet_access_for_state, shared_sheet_targets, SharedSheetAccess,
    SharedSheetTarget,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "revision_tests.rs"]
mod revision_tests;

#[cfg(test)]
#[path = "shared_catalog_tests.rs"]
mod shared_catalog_tests;
