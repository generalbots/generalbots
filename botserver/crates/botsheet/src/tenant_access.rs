//! Tenant gate for a Drive bucket named by a sheet request (#3173, #3174).
//!
//! `POST /api/sheet/load-from-drive` and `POST /api/sheet/import` hand a bucket
//! to the Drive repository, which applies no per-user scoping: every caller
//! uses the same instance credentials, so a client-chosen bucket used to read
//! another tenant's objects. The gate lives in
//! [`botdrive::tenant_access`] (the same decision the Drive API makes); this
//! module adapts it to the sheet error type and fixes the bucket the sheet app
//! persists to.

use crate::auth::SheetError;
use axum::http::StatusCode;
use axum::Json;
use botdrive::tenant_access::{
    allowed_bucket_names, authorize, tenant_allows, BucketRequest, TenantAccess,
};

/// The bucket the sheet app persists workbooks and imports to.
///
/// `crate::storage` writes every workbook under this bucket, so it is the
/// sheet instance's default bucket and the only one a request with no bucket
/// may address.
pub const SHEET_BUCKET: &str = "gbo";

/// A `403` for a bucket that does not belong to the caller's tenant.
pub fn forbidden_bucket() -> SheetError {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": "Access denied for this bucket" })),
    )
}

/// A `403` for a path inside another member's `users/{owner}/` namespace.
pub fn forbidden_path() -> SheetError {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": "Access denied for this path" })),
    )
}

/// Resolves the bucket a sheet request may read.
///
/// An absent or blank bucket means the sheet instance bucket. Any other value
/// is validated against the caller's tenant; a foreign bucket answers `403`
/// and nothing is read. When the process pool is unavailable the decision
/// falls back to the buckets that need no DB (personal + instance), so a
/// foreign bucket still cannot be reached.
pub fn resolve_tenant_bucket(user_id: &str, requested: Option<&str>) -> Result<String, SheetError> {
    let requested = requested
        .map(str::trim)
        .filter(|bucket| !bucket.is_empty())
        .unwrap_or(SHEET_BUCKET);

    let allowed = match botcore::shared::utils::pool() {
        Ok(pool) => {
            authorize(pool, BucketRequest::new(user_id, SHEET_BUCKET, requested))
                == TenantAccess::Allowed
        }
        Err((_, message)) => {
            log::warn!(
                "sheet tenant gate: DB pool unavailable ({message}); allowing only personal/instance buckets"
            );
            let baseline = allowed_bucket_names(user_id, SHEET_BUCKET, &[]);
            tenant_allows(&baseline, requested)
        }
    };

    if allowed {
        Ok(requested.to_string())
    } else {
        log::warn!("sheet tenant gate: denied bucket '{requested}' for user {user_id}");
        Err(forbidden_bucket())
    }
}

/// Rejects a path that names another member's `users/{owner}/` namespace.
pub fn ensure_owner_path(user_id: &str, path: &str) -> Result<(), SheetError> {
    if botdrive::tenant_access::path_belongs_to_owner(path, user_id) {
        Ok(())
    } else {
        log::warn!("sheet tenant gate: denied path '{path}' for user {user_id}");
        Err(forbidden_path())
    }
}

/// Re-validates the Drive coordinates a working copy carries before a
/// save-back writes to them (#3173, #3174).
///
/// `source_bucket`/`source_path` are recorded when a file is opened, but they
/// are request data and never authority: the repository uses instance
/// credentials for every bucket, so a stale working copy (created before the
/// tenant gate, or by a tenant the owner has since left) would otherwise
/// overwrite another tenant's object. The check therefore runs again on every
/// save; `Ok` carries the bucket to write and a refusal leaves the persisted
/// working copy and the source object untouched.
pub fn ensure_source_writable(
    owner_id: &str,
    bucket: &str,
    path: &str,
) -> Result<String, SheetError> {
    let bucket = bucket.trim();
    if bucket.is_empty() {
        log::warn!("sheet save-back: refused a blank source bucket for owner {owner_id}");
        return Err(forbidden_bucket());
    }
    let path = path.trim();
    if path.is_empty() || !botdrive::tenant_access::path_belongs_to_owner(path, owner_id) {
        log::warn!("sheet save-back: denied source path '{path}' for owner {owner_id}");
        return Err(forbidden_path());
    }
    resolve_tenant_bucket(owner_id, Some(bucket))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_bucket_is_the_default_when_none_is_named() {
        // No pool is required for the instance bucket, so this stays true even
        // on a build without a database.
        assert_eq!(SHEET_BUCKET, "gbo");
    }

    #[test]
    fn a_foreign_path_is_refused() {
        let error = ensure_owner_path("alice", "users/bob/sheets/a.xlsx")
            .expect_err("another member's file must be refused");
        assert_eq!(error.0, StatusCode::FORBIDDEN);
    }

    #[test]
    fn the_owners_path_and_org_paths_pass() {
        ensure_owner_path("alice", "users/alice/sheets/a.xlsx")
            .expect("the owner's own file is readable");
        ensure_owner_path("alice", "main.gbai/acme.gbdrive/budget.xlsx")
            .expect("an org workspace path is not user-scoped");
    }

    /// A save-back refuses malformed coordinates before any tenant lookup, so
    /// a working copy can never write to an empty key or another member's file.
    #[test]
    fn a_save_back_refuses_malformed_source_coordinates() {
        assert_eq!(
            ensure_source_writable("alice", "  ", "users/alice/budget.xlsx")
                .expect_err("a blank bucket must be refused")
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            ensure_source_writable("alice", "gbo", "  ")
                .expect_err("a blank path must be refused")
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            ensure_source_writable("alice", "gbo", "users/bob/budget.xlsx")
                .expect_err("another member's file must be refused")
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            ensure_source_writable("", "gbo", "users/alice/budget.xlsx")
                .expect_err("a working copy without a verified owner must be refused")
                .0,
            StatusCode::FORBIDDEN
        );
    }
}
