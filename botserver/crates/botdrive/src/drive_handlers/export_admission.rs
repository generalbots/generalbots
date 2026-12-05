//! Concurrency admission for Drive folder export (GHSA-6fxx-f4xc-mhrq).
//!
//! `export_archive` caps one request — entry count, aggregate source bytes and
//! archive bytes — but those caps say nothing about how many exports run at
//! the same time. Every request holds its own in-memory sink (up to 64 MiB)
//! plus the object it is currently reading, so an authenticated caller that
//! fires many exports at once could still multiply the footprint until the
//! shared process runs out of memory.
//!
//! This module takes one permit from `botcore::memory_admission` before the
//! archive is built and releases it by RAII when the response is returned or
//! the client disconnects. It adds no limits of its own: `WorkClass::DriveUpload`
//! is the Drive memory class (two concurrent Drive operations) and the
//! bounded queue answers 429 instead of waiting forever.

use axum::{http::StatusCode, Json};
use botcore::{AdmissionError, AdmissionPermit, MemoryAdmission, WorkClass};
use std::sync::OnceLock;

/// Process-wide gate, built once from the boot-time cgroup snapshot. `fallback`
/// keeps it usable on hosts without a readable cgroup, never panics.
static ADMISSION: OnceLock<MemoryAdmission> = OnceLock::new();

fn admission() -> &'static MemoryAdmission {
    ADMISSION.get_or_init(MemoryAdmission::from_system)
}

type Rejection = (StatusCode, Json<serde_json::Value>);

/// Maps a typed refusal to the status and JSON body of the shared contract.
fn reject(error: AdmissionError) -> Rejection {
    (error.status_code(), Json(error.json_body()))
}

/// Waits for a Drive memory slot, then refuses with 429/507 when the queue is
/// full (`payload_bytes` stays 0: the byte budgets live in `export_archive`,
/// this call only bounds how many archives exist at once).
async fn admit_on(
    gate: &MemoryAdmission,
    tenant: Option<&str>,
) -> Result<AdmissionPermit, Rejection> {
    gate.admit_for(WorkClass::DriveUpload, 0, tenant)
        .await
        .map_err(reject)
}

/// One export slot; drop the permit to release the slot.
pub(super) async fn admit_export(tenant: Option<&str>) -> Result<AdmissionPermit, Rejection> {
    admit_on(admission(), tenant).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcore::{CgroupMemory, CgroupSource, MemoryPolicy};

    const MIB: u64 = 1024 * 1024;

    fn gate(limit_mib: u64) -> MemoryAdmission {
        let ceiling = CgroupMemory {
            limit_bytes: limit_mib * MIB,
            current_bytes: None,
            source: CgroupSource::V2,
        };
        MemoryAdmission::new(MemoryPolicy::from_ceiling(ceiling))
    }

    fn slot_index() -> usize {
        WorkClass::DriveUpload.index()
    }

    #[tokio::test]
    async fn a_third_concurrent_export_is_refused_with_429() {
        let gate = gate(4096);
        let first = admit_on(&gate, Some("tenant-a")).await;
        let second = admit_on(&gate, Some("tenant-a")).await;
        assert!(first.is_ok());
        assert!(second.is_ok());
        assert_eq!(gate.snapshot().active[slot_index()], 2);

        let refused = admit_on(&gate, Some("tenant-a")).await;
        assert!(
            refused.is_err(),
            "a third concurrent export must be refused"
        );
        if let Err(rejection) = refused {
            assert_eq!(rejection.0, StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(rejection.1 .0["error"], "office_busy");
            assert_eq!(rejection.1 .0["class"], "drive_upload");
        }
    }

    #[tokio::test]
    async fn dropping_the_permit_releases_the_slot() {
        let gate = gate(4096);
        let first = admit_on(&gate, None).await;
        let second = admit_on(&gate, None).await;
        assert!(first.is_ok());
        assert!(second.is_ok());
        drop(first);
        assert_eq!(gate.snapshot().active[slot_index()], 1);

        let third = admit_on(&gate, None).await;
        assert!(third.is_ok());
        assert_eq!(gate.snapshot().active[slot_index()], 2);
    }

    #[tokio::test]
    async fn the_permit_reports_the_drive_class() {
        let gate = gate(4096);
        let admitted = admit_on(&gate, None).await;
        assert!(admitted.is_ok(), "a fresh gate must admit an export");
        if let Ok(permit) = admitted {
            assert_eq!(permit.class(), WorkClass::DriveUpload);
        }
    }
}
