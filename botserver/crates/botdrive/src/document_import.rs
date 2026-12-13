//! #3576 — one bounded, fail-closed gate for every document import.
//!
//! Docs, Slides, Sheets and Drive each import a file into an in-memory model.
//! The upload gate already bounds the *bytes* of a multipart request, but an
//! import can also arrive from Drive (no request body), can carry a shape that
//! explodes after parsing (rows, slides, tasks) and can run far longer than a
//! request should. This module gives all four formats the same contract:
//!
//! * a byte cap taken from the endpoint's own [`UploadClass`];
//! * the shared row/page budget ([`ImportBudget`]) before a model is built;
//! * a wall-clock budget that is checked before anything is persisted, so a
//!   timed-out import leaves no half-written document, sheet or deck;
//! * a bounded Drive read that checks the object size *before* buffering it.
//!
//! Every refusal is typed, content-free and safe to return to the client.
//! Callers roll back any object they already wrote when a later step fails
//! ([`cleanup_partial_write`]), so a failure never leaves an import behind.

use axum::http::StatusCode;
use botcore::{BudgetError, ImportBudget, ImportSize};
use botlib::traits::DriveRepository;
use botsecurity_core::upload_policy::{self, UploadClass};
use std::time::{Duration, Instant};

/// Optional wall-clock override, in milliseconds. It may only tighten the
/// default, matching the "configuration can fail closed, never open" rule of
/// the shared import budget.
pub const ENV_MAX_MILLIS: &str = "GBO_DOCUMENT_IMPORT_MAX_MILLIS";
/// A document import that has not finished in two minutes is refused. Parsing
/// a real 25–50 MiB package stays well below this on a normal host.
pub const DEFAULT_MAX_MILLIS: u64 = 120_000;
/// One Drive read (metadata + body) may not hold a request longer than this.
pub const DRIVE_READ_TIMEOUT_SECS: u64 = 30;

/// Which document import is being admitted. The variant selects the upload
/// cap and the shared row/page budget class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentImportKind {
    Docs,
    Slides,
    Sheets,
    Drive,
}

impl DocumentImportKind {
    /// Endpoint class whose byte cap and extension allowlist apply.
    #[must_use]
    pub fn upload_class(self) -> UploadClass {
        match self {
            Self::Docs => UploadClass::DocumentImport,
            Self::Slides => UploadClass::PresentationImport,
            Self::Sheets => UploadClass::SpreadsheetImport,
            // Drive has no multipart body here: `import_document` writes a
            // document, so the document cap is the right one (not the 100 MiB
            // general file cap).
            Self::Drive => UploadClass::DocumentImport,
        }
    }

    /// Stable token for logs and refusal bodies.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::Slides => "slides",
            Self::Sheets => "sheets",
            Self::Drive => "drive",
        }
    }

    /// Byte cap for this import.
    #[must_use]
    pub fn max_bytes(self) -> u64 {
        upload_policy::max_bytes(self.upload_class()) as u64
    }
}

/// A typed, content-free refusal from the document import gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportLimitError {
    TooLarge {
        bytes: u64,
        max_bytes: u64,
    },
    TooManyRows {
        rows: u64,
        max_rows: u64,
    },
    TooManyPages {
        pages: u64,
        max_pages: u64,
    },
    TimedOut {
        elapsed_ms: u64,
        max_millis: u64,
    },
    ReadTimedOut {
        timeout_secs: u64,
    },
    SizeUnknown {
        max_bytes: u64,
    },
}

impl ImportLimitError {
    fn from_budget(error: BudgetError) -> Self {
        match error {
            BudgetError::TooLarge { bytes, max_bytes } => Self::TooLarge { bytes, max_bytes },
            BudgetError::TooManyRows { rows, max_rows } => Self::TooManyRows { rows, max_rows },
            BudgetError::TooManyPages { pages, max_pages } => {
                Self::TooManyPages { pages, max_pages }
            }
        }
    }

    /// Stable machine code for the client.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::TooLarge { .. } => "office_payload_too_large",
            Self::TooManyRows { .. } => "office_import_too_many_rows",
            Self::TooManyPages { .. } => "office_import_too_many_pages",
            Self::TimedOut { .. } => "office_import_timeout",
            Self::ReadTimedOut { .. } => "office_import_read_timeout",
            Self::SizeUnknown { .. } => "office_import_size_unknown",
        }
    }

    /// Reuses the existing office admission catalogue entries; no new locale
    /// key is introduced by this module.
    #[must_use]
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::TooLarge { .. } | Self::TooManyRows { .. } | Self::TooManyPages { .. } => {
                "office.admission.payload-too-large"
            }
            Self::TimedOut { .. } | Self::ReadTimedOut { .. } | Self::SizeUnknown { .. } => {
                "office.admission.busy"
            }
        }
    }

    #[must_use]
    pub fn status_code(self) -> StatusCode {
        match self {
            Self::TooLarge { .. } | Self::TooManyRows { .. } | Self::TooManyPages { .. } => {
                StatusCode::PAYLOAD_TOO_LARGE
            }
            Self::TimedOut { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::ReadTimedOut { .. } => StatusCode::GATEWAY_TIMEOUT,
            Self::SizeUnknown { .. } => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    /// User-safe message. It names the limit, never the file or its content.
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::TooLarge { bytes, max_bytes } => format!(
                "This document is too large for this import ({bytes} bytes; limit {max_bytes} bytes)."
            ),
            Self::TooManyRows { rows, max_rows } => format!(
                "This spreadsheet has too many rows ({rows}; limit {max_rows}). Split it into smaller sheets."
            ),
            Self::TooManyPages { pages, max_pages } => format!(
                "This presentation has too many slides ({pages}; limit {max_pages}). Split it into smaller decks."
            ),
            Self::TimedOut {
                elapsed_ms,
                max_millis,
            } => format!(
                "This import took too long ({elapsed_ms} ms; limit {max_millis} ms). Try a smaller file."
            ),
            Self::ReadTimedOut { timeout_secs } => format!(
                "Reading the file from Drive took longer than {timeout_secs} seconds. Try again."
            ),
            Self::SizeUnknown { max_bytes } => format!(
                "The file size could not be verified before reading (limit {max_bytes} bytes). Try again."
            ),
        }
    }

    /// Content-free JSON body with the stable code, the shared i18n key and
    /// only allow-listed size fields.
    #[must_use]
    pub fn json_body(self) -> serde_json::Value {
        let mut body = serde_json::json!({
            "error": self.code(),
            "i18n_key": self.i18n_key(),
            "message": self.message(),
        });
        if let Some(object) = body.as_object_mut() {
            match self {
                Self::TooLarge { bytes, max_bytes } => {
                    object.insert("bytes".to_string(), serde_json::json!(bytes));
                    object.insert("limit_bytes".to_string(), serde_json::json!(max_bytes));
                }
                Self::TooManyRows { rows, max_rows } => {
                    object.insert("rows".to_string(), serde_json::json!(rows));
                    object.insert("limit_rows".to_string(), serde_json::json!(max_rows));
                }
                Self::TooManyPages { pages, max_pages } => {
                    object.insert("pages".to_string(), serde_json::json!(pages));
                    object.insert("limit_pages".to_string(), serde_json::json!(max_pages));
                }
                Self::TimedOut {
                    elapsed_ms,
                    max_millis,
                } => {
                    object.insert("elapsed_ms".to_string(), serde_json::json!(elapsed_ms));
                    object.insert("limit_ms".to_string(), serde_json::json!(max_millis));
                }
                Self::ReadTimedOut { timeout_secs } => {
                    object.insert(
                        "limit_seconds".to_string(),
                        serde_json::json!(timeout_secs),
                    );
                }
                Self::SizeUnknown { max_bytes } => {
                    object.insert("limit_bytes".to_string(), serde_json::json!(max_bytes));
                }
            }
        }
        body
    }
}

impl std::fmt::Display for ImportLimitError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl std::error::Error for ImportLimitError {}

/// Wall-clock budget for one import. `check` is pure: it reads no clock state
/// beyond the `Instant` captured at construction.
#[derive(Debug, Clone, Copy)]
pub struct ImportClock {
    started: Instant,
    max_millis: u64,
}

impl ImportClock {
    #[must_use]
    pub fn new(started: Instant, max_millis: u64) -> Self {
        Self {
            started,
            max_millis,
        }
    }

    /// Starts the clock with the resolved (possibly tightened) default.
    #[must_use]
    pub fn start() -> Self {
        Self::new(Instant::now(), resolved_max_millis())
    }

    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }

    #[must_use]
    pub fn max_millis(&self) -> u64 {
        self.max_millis
    }

    pub fn check(&self) -> Result<(), ImportLimitError> {
        let elapsed_ms = self.elapsed_ms();
        if elapsed_ms > self.max_millis {
            return Err(ImportLimitError::TimedOut {
                elapsed_ms,
                max_millis: self.max_millis,
            });
        }
        Ok(())
    }
}

/// One import's byte/count/time gate. Construct it at the top of the handler,
/// use `budget()` for the parser's own pre-scan, and call `check_time()` before
/// writing anything.
#[derive(Debug, Clone, Copy)]
pub struct ImportGuard {
    kind: DocumentImportKind,
    budget: ImportBudget,
    clock: ImportClock,
}

impl ImportGuard {
    #[must_use]
    pub fn new(kind: DocumentImportKind) -> Self {
        Self {
            kind,
            budget: ImportBudget::from_env(kind.max_bytes()),
            clock: ImportClock::start(),
        }
    }

    #[must_use]
    pub fn kind(&self) -> DocumentImportKind {
        self.kind
    }

    #[must_use]
    pub fn budget(&self) -> ImportBudget {
        self.budget
    }

    #[must_use]
    pub fn max_bytes(&self) -> u64 {
        self.budget.max_bytes
    }

    pub fn check_bytes(&self, bytes: u64) -> Result<(), ImportLimitError> {
        self.budget
            .check(ImportSize {
                bytes,
                ..ImportSize::default()
            })
            .map_err(ImportLimitError::from_budget)
    }

    pub fn check_counts(&self, rows: u64, pages: u64) -> Result<(), ImportLimitError> {
        self.budget
            .check(ImportSize {
                rows,
                pages,
                ..ImportSize::default()
            })
            .map_err(ImportLimitError::from_budget)
    }

    pub fn check_time(&self) -> Result<(), ImportLimitError> {
        self.clock.check()
    }

    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.clock.elapsed_ms()
    }

    #[must_use]
    pub fn max_millis(&self) -> u64 {
        self.clock.max_millis()
    }
}

/// Resolves the wall-clock cap. Absent, unparsable, zero and values above the
/// default all fall back to (or are clamped to) [`DEFAULT_MAX_MILLIS`].
#[must_use]
pub fn resolved_max_millis() -> u64 {
    max_millis_from(std::env::var(ENV_MAX_MILLIS).ok().as_deref())
}

/// Pure parser, kept separate so the rule is testable without mutating the
/// process-wide environment.
#[must_use]
pub fn max_millis_from(raw: Option<&str>) -> u64 {
    match raw {
        Some(value) => match value.trim().parse::<u64>() {
            Ok(parsed) if parsed > 0 => parsed.min(DEFAULT_MAX_MILLIS),
            _ => DEFAULT_MAX_MILLIS,
        },
        None => DEFAULT_MAX_MILLIS,
    }
}

/// Bounded read of one Drive object.
///
/// The size is checked from metadata *before* the body is buffered, and again
/// after the read in case the backend answered with a stale or absent size.
/// Both calls are wrapped in [`DRIVE_READ_TIMEOUT_SECS`] so a stalled backend
/// cannot hold the request open indefinitely.
pub async fn read_object_bounded(
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, DriveReadError> {
    let timeout = Duration::from_secs(DRIVE_READ_TIMEOUT_SECS);

    let metadata = tokio::time::timeout(timeout, drive.get_object_metadata(bucket, key))
        .await
        .map_err(|_| DriveReadError::Refused(ImportLimitError::ReadTimedOut {
            timeout_secs: DRIVE_READ_TIMEOUT_SECS,
        }))?
        .map_err(DriveReadError::Drive)?;

    match metadata {
        Some(metadata) if metadata.size > max_bytes => {
            return Err(DriveReadError::Refused(ImportLimitError::TooLarge {
                bytes: metadata.size,
                max_bytes,
            }));
        }
        Some(_) | None => {}
    }

    let bytes = tokio::time::timeout(timeout, drive.get_object(bucket, key))
        .await
        .map_err(|_| DriveReadError::Refused(ImportLimitError::ReadTimedOut {
            timeout_secs: DRIVE_READ_TIMEOUT_SECS,
        }))?
        .map_err(DriveReadError::Drive)?;

    if bytes.len() as u64 > max_bytes {
        return Err(DriveReadError::Refused(ImportLimitError::TooLarge {
            bytes: bytes.len() as u64,
            max_bytes,
        }));
    }
    Ok(bytes)
}

/// Why a bounded Drive read did not return bytes.
#[derive(Debug)]
pub enum DriveReadError {
    /// The import gate refused the read (size or timeout).
    Refused(ImportLimitError),
    /// The backend failed. The caller decides whether that is 404 or 500; the
    /// message is logged, never echoed with internal detail.
    Drive(String),
}

/// Best-effort removal of objects written by a failed import.
///
/// A failure is logged and ignored: the caller is already returning the
/// original error, and cleanup must never replace it with a second one.
pub async fn cleanup_partial_write(drive: &dyn DriveRepository, bucket: &str, keys: &[String]) {
    for key in keys {
        if let Err(error) = drive.delete_object(bucket, key).await {
            log::warn!("document import cleanup: could not remove {bucket}/{key}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_uses_the_endpoint_cap() {
        for (kind, class) in [
            (DocumentImportKind::Docs, UploadClass::DocumentImport),
            (DocumentImportKind::Slides, UploadClass::PresentationImport),
            (DocumentImportKind::Sheets, UploadClass::SpreadsheetImport),
            (DocumentImportKind::Drive, UploadClass::DocumentImport),
        ] {
            assert_eq!(kind.upload_class(), class);
            assert_eq!(kind.max_bytes(), upload_policy::max_bytes(class) as u64);
        }
    }

    #[test]
    fn the_time_cap_can_only_tighten_the_default() {
        assert_eq!(max_millis_from(None), DEFAULT_MAX_MILLIS);
        assert_eq!(max_millis_from(Some("")), DEFAULT_MAX_MILLIS);
        assert_eq!(max_millis_from(Some("0")), DEFAULT_MAX_MILLIS);
        assert_eq!(max_millis_from(Some("abc")), DEFAULT_MAX_MILLIS);
        assert_eq!(max_millis_from(Some("1500")), 1500);
        let doubled = (DEFAULT_MAX_MILLIS * 2).to_string();
        assert_eq!(max_millis_from(Some(doubled.as_str())), DEFAULT_MAX_MILLIS);
    }

    #[test]
    fn the_clock_refuses_only_after_the_limit() {
        let limit = 10;
        let fresh = ImportClock::new(Instant::now(), limit);
        assert!(fresh.check().is_ok());
        let expired = ImportClock::new(Instant::now() - Duration::from_millis(limit + 1), limit);
        match expired.check() {
            Err(ImportLimitError::TimedOut {
                elapsed_ms,
                max_millis,
            }) => {
                assert!(elapsed_ms > limit);
                assert_eq!(max_millis, limit);
            }
            other => panic!("expected a timeout, got {other:?}"),
        }
    }

    #[test]
    fn refusals_are_content_free_and_keep_the_http_contract() {
        const SECRET: &str = "confidential-salary-sheet.xlsx";
        let cases = [
            (
                ImportLimitError::TooLarge {
                    bytes: 26,
                    max_bytes: 25,
                },
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
            (
                ImportLimitError::TooManyRows {
                    rows: 251,
                    max_rows: 250,
                },
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
            (
                ImportLimitError::TooManyPages {
                    pages: 6,
                    max_pages: 5,
                },
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
            (
                ImportLimitError::TimedOut {
                    elapsed_ms: 121_000,
                    max_millis: 120_000,
                },
                StatusCode::TOO_MANY_REQUESTS,
            ),
            (
                ImportLimitError::ReadTimedOut { timeout_secs: 30 },
                StatusCode::GATEWAY_TIMEOUT,
            ),
            (
                ImportLimitError::SizeUnknown { max_bytes: 25 },
                StatusCode::SERVICE_UNAVAILABLE,
            ),
        ];
        for (error, status) in cases {
            assert_eq!(error.status_code(), status);
            assert!(error.i18n_key().starts_with("office.admission."));
            let body = error.json_body().to_string();
            assert!(!body.contains(SECRET));
            assert!(!body.contains("tenant"));
            assert!(!error.to_string().contains(SECRET));
        }
    }

    #[test]
    fn the_guard_budget_never_exceeds_the_kind_cap() {
        let guard = ImportGuard::new(DocumentImportKind::Sheets);
        assert!(guard.max_bytes() <= DocumentImportKind::Sheets.max_bytes());
        assert!(guard.max_millis() > 0);
        assert!(guard.check_bytes(1).is_ok());
        assert!(guard.check_bytes(guard.max_bytes() + 1).is_err());
    }
}
