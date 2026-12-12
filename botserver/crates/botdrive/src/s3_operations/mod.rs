//! Object operations for [`S3Repository`] (issue #1468).
//!
//! Split from `s3_repository` to keep files inside the project size limit.
//! Every method here is on the same type; only the file moved.

mod read;
mod write;

/// Upper bound for a read-side object-store listing. Without it a stalled
/// OtterIO held Drive's bucket, list and quota requests for 12-60 s (#3334).
/// Writes are not bounded here: an upload may legitimately take longer.
pub(super) const LIST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
