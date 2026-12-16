use super::*;
use crate::shared::memory_admission::cgroup::FALLBACK_LIMIT_BYTES;
use crate::shared::memory_admission::FairnessRefusal;
use crate::shared::memory_admission::policy::MIB;
use std::time::Duration;

fn four_gib() -> MemoryAdmission {
    let ceiling = CgroupMemory {
        limit_bytes: 4 * 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    };
    MemoryAdmission::new(MemoryPolicy::from_ceiling(ceiling))
}

fn fallback() -> MemoryAdmission {
    let ceiling = CgroupMemory {
        limit_bytes: FALLBACK_LIMIT_BYTES,
        current_bytes: None,
        source: CgroupSource::Fallback,
    };
    MemoryAdmission::new(MemoryPolicy::from_ceiling(ceiling))
}

fn one_gib() -> MemoryAdmission {
    let ceiling = CgroupMemory {
        limit_bytes: 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    };
    MemoryAdmission::new(MemoryPolicy::from_ceiling(ceiling))
}

#[test]
fn over_upload_cap_returns_413() {
    let admission = four_gib();
    let over = 26 * MIB;
    let result = admission.try_admit(WorkClass::DocsImport, over);
    assert!(result.is_err(), "26 MiB must exceed the 25 MiB Docs cap");
    if let Err(error) = result {
        assert_eq!(error.status_code().as_u16(), 413);
    }
    assert_eq!(admission.snapshot().rejected_total, 1);
    assert_eq!(admission.snapshot().admitted_total, 0);
}

#[test]
fn small_ceiling_refuses_a_peak_that_a_laptop_admits() {
    let laptop = four_gib();
    assert!(laptop.try_admit(WorkClass::SheetsImport, 25 * MIB).is_ok());

    let small = fallback();
    let result = small.try_admit(WorkClass::SheetsImport, 25 * MIB);
    assert!(result.is_err(), "600 MiB peak must exceed a 384 MiB budget");
    if let Err(error) = result {
        assert_eq!(
            error,
            AdmissionError::BudgetExceeded {
                class: WorkClass::SheetsImport,
                estimated_peak_bytes: 25 * MIB * 24,
                budget_bytes: 384 * MIB,
            }
        );
        assert_eq!(error.status_code().as_u16(), 507);
    }
}

#[test]
fn busy_class_returns_429_then_recovers_on_drop() {
    let admission = four_gib();
    let first = admission.try_admit(WorkClass::SlidesImport, 10 * MIB);
    assert!(first.is_ok(), "first Slides import must be admitted");
    if let Ok(permit) = first {
        assert_eq!(permit.available_permits(), 0);
        let second = admission.try_admit(WorkClass::SlidesImport, 10 * MIB);
        assert!(second.is_err(), "second Slides import must be busy");
        if let Err(error) = second {
            assert_eq!(error.status_code().as_u16(), 429);
        }
        assert_eq!(admission.snapshot().active[2], 1);
        drop(permit);
    }
    assert_eq!(admission.snapshot().active[2], 0);
    assert!(admission
        .try_admit(WorkClass::SlidesImport, 10 * MIB)
        .is_ok());
}

#[test]
fn classes_do_not_share_permits() {
    let admission = four_gib();
    let docs = admission.try_admit(WorkClass::DocsImport, 10 * MIB);
    assert!(docs.is_ok(), "Docs import must be admitted");
    assert!(admission
        .try_admit(WorkClass::SheetsImport, 10 * MIB)
        .is_ok());
    drop(docs);
}

#[test]
fn snapshot_exposes_cgroup_queue_and_fairness_state() {
    let admission = fallback();
    let snapshot = admission.snapshot();
    assert_eq!(snapshot.cgroup_limit_bytes, FALLBACK_LIMIT_BYTES);
    assert_eq!(snapshot.cgroup_source, CgroupSource::Fallback);
    assert_eq!(snapshot.request_budget_bytes, 384 * MIB);
    assert_eq!(snapshot.queued, [0; 6]);
    assert_eq!(snapshot.queued_bytes, [0; 6]);
    assert_eq!(snapshot.active, [0; 6]);
    assert_eq!(snapshot.reserved_peak_bytes, 0);
    assert_eq!(snapshot.peak_reserved_bytes, 0);
    assert_eq!(snapshot.tenant_buckets, 0);
    assert_eq!(snapshot.max_leases_per_tenant, 4);
    assert_eq!(snapshot.budget_refusals_total, 0);
    assert_eq!(snapshot.tenant_refusals_total, 0);
    assert_eq!(snapshot.queue_full_refusals_total, 0);
}

#[tokio::test]
async fn queued_waiter_is_observable_and_cancellation_safe() {
    let mut policy = MemoryPolicy::from_ceiling(CgroupMemory {
        limit_bytes: 4 * 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    });
    let index = WorkClass::DocsImport.index();
    policy.classes[index].max_concurrency = 0;
    let admission = Arc::new(MemoryAdmission::new(policy));

    let waiting = {
        let admission = Arc::clone(&admission);
        tokio::spawn(async move {
            admission
                .admit_for(WorkClass::DocsImport, 1024, Some("tenant-a"))
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(admission.queued_for(WorkClass::DocsImport), 1);
    assert_eq!(admission.snapshot().queued[0], 1);
    assert_eq!(admission.snapshot().queued_bytes[0], 1024);

    waiting.abort();
    match waiting.await {
        Ok(_) => {}
        Err(_) => {}
    }
    assert_eq!(admission.queued_for(WorkClass::DocsImport), 0);
    assert_eq!(admission.snapshot().queued_bytes[0], 0);
    assert_eq!(admission.snapshot().rejected_total, 0);
}

#[tokio::test]
async fn async_admission_succeeds_when_a_slot_is_free() {
    let admission = four_gib();
    let result = admission
        .admit_for(WorkClass::OfficeJsonSave, MIB, Some("tenant-1"))
        .await;
    assert!(result.is_ok(), "free JSON save slot must be admitted");
    if let Ok(permit) = result {
        assert_eq!(permit.class(), WorkClass::OfficeJsonSave);
        assert_eq!(permit.reserved_peak_bytes(), 8 * MIB);
        assert_eq!(admission.snapshot().active[4], 1);
        assert_eq!(admission.snapshot().reserved_peak_bytes, 8 * MIB);
        drop(permit);
    }
    assert_eq!(admission.snapshot().active[4], 0);
    assert_eq!(admission.snapshot().reserved_peak_bytes, 0);
}

/// Two apps must not reserve the same headroom independently: a Docs import
/// and a Sheets import share one budget, so the second is refused while the
/// first is held, and dropping the first releases the bytes for the second.
#[test]
fn the_peak_budget_is_shared_across_office_classes() {
    let admission = one_gib();
    let docs = admission.try_admit_for(WorkClass::DocsImport, 20 * MIB, Some("tenant-a"));
    assert!(docs.is_ok(), "240 MiB must fit a 384 MiB budget");
    assert_eq!(admission.snapshot().reserved_peak_bytes, 240 * MIB);

    let sheets = admission.try_admit_for(WorkClass::SheetsImport, 10 * MIB, Some("tenant-b"));
    assert!(
        sheets.is_err(),
        "another 240 MiB would exceed the shared budget"
    );
    if let Err(error) = sheets {
        assert_eq!(error.status_code().as_u16(), 429);
    }
    let snapshot = admission.snapshot();
    assert_eq!(snapshot.budget_refusals_total, 1);
    assert_eq!(snapshot.reserved_peak_bytes, 240 * MIB);
    assert_eq!(snapshot.peak_reserved_bytes, 240 * MIB);

    drop(docs);
    assert_eq!(admission.snapshot().reserved_peak_bytes, 0);
    assert!(admission
        .try_admit_for(WorkClass::SheetsImport, 10 * MIB, Some("tenant-b"))
        .is_ok());
}

/// A large export and a large deck may use most of the budget, but the small
/// JSON save must still be admitted: the refusal lands on the next *heavy*
/// request, never on the cheap one.
#[test]
fn a_small_save_is_not_starved_by_large_office_work() {
    let admission = four_gib();
    let export = admission.try_admit_for(WorkClass::OfficeExport, 50 * MIB, Some("tenant-a"));
    let sheets = admission.try_admit_for(WorkClass::SheetsImport, 25 * MIB, Some("tenant-b"));
    assert!(export.is_ok(), "an 800 MiB export must fit");
    assert!(sheets.is_ok(), "a 600 MiB import must fit beside it");
    assert_eq!(admission.snapshot().reserved_peak_bytes, 1400 * MIB);

    let slides = admission.try_admit_for(WorkClass::SlidesImport, 50 * MIB, Some("tenant-c"));
    assert!(slides.is_err(), "a third 600 MiB peak must be refused");
    if let Err(error) = slides {
        assert_eq!(error.status_code().as_u16(), 429);
    }
    assert_eq!(admission.snapshot().budget_refusals_total, 1);

    let save = admission.try_admit_for(WorkClass::OfficeJsonSave, MIB, Some("tenant-d"));
    assert!(save.is_ok(), "an 8 MiB save must still be admitted");
    assert_eq!(admission.snapshot().reserved_peak_bytes, 1408 * MIB);
}

/// One tenant cannot occupy every Office class: after its fourth lease the
/// fifth is refused, while a different tenant still gets the same class.
#[test]
fn one_tenant_cannot_hold_every_office_class() {
    let admission = four_gib();
    let sheets = admission.try_admit_for(WorkClass::SheetsImport, MIB, Some("tenant-a"));
    let docs = admission.try_admit_for(WorkClass::DocsImport, MIB, Some("tenant-a"));
    let slides = admission.try_admit_for(WorkClass::SlidesImport, MIB, Some("tenant-a"));
    let save = admission.try_admit_for(WorkClass::OfficeJsonSave, MIB, Some("tenant-a"));
    assert!(sheets.is_ok());
    assert!(docs.is_ok());
    assert!(slides.is_ok());
    assert!(save.is_ok());
    assert_eq!(admission.snapshot().busiest_tenant_leases, 4);

    let export = admission.try_admit_for(WorkClass::OfficeExport, MIB, Some("tenant-a"));
    assert!(
        export.is_err(),
        "a fifth heavy lease must exceed the tenant share"
    );
    assert_eq!(admission.snapshot().tenant_refusals_total, 1);
    assert_eq!(admission.snapshot().busiest_tenant_leases, 4);

    let other = admission.try_admit_for(WorkClass::OfficeExport, MIB, Some("tenant-b"));
    assert!(other.is_ok(), "another tenant is not blocked by the first");
    assert_eq!(admission.snapshot().tenant_buckets, 2);
}

/// Waiting work is bounded by the bytes it holds. One full class upload may
/// wait; the next file is refused with a retryable 429 instead of buffering
/// behind a busy class forever.
#[tokio::test]
async fn the_waiting_queue_is_bounded_by_upload_bytes() {
    let mut policy = MemoryPolicy::from_ceiling(CgroupMemory {
        limit_bytes: 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    });
    let index = WorkClass::SheetsImport.index();
    policy.classes[index].max_concurrency = 0;
    let admission = Arc::new(MemoryAdmission::new(policy));
    let limit = admission.policy().queue_bytes_limit(WorkClass::SheetsImport);
    assert_eq!(limit, 25 * MIB);

    let mut waiters = Vec::new();
    for _ in 0..13 {
        let admission = Arc::clone(&admission);
        waiters.push(tokio::spawn(async move {
            admission
                .admit_for(WorkClass::SheetsImport, 4 * MIB, Some("tenant-a"))
                .await
        }));
    }
    tokio::time::sleep(Duration::from_millis(50)).await;

    let snapshot = admission.snapshot();
    assert_eq!(
        snapshot.queued[index], 6,
        "only six 4 MiB uploads fit the 25 MiB queue bound"
    );
    assert_eq!(snapshot.queued_bytes[index], 24 * MIB);
    assert_eq!(snapshot.queue_full_refusals_total, 7);
    assert_eq!(snapshot.rejected_total, 7);

    for waiter in &waiters {
        waiter.abort();
    }
    for waiter in waiters {
        match waiter.await {
            Ok(_) => {}
            Err(_) => {}
        }
    }
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(admission.snapshot().queued[index], 0);
    assert_eq!(admission.snapshot().queued_bytes[index], 0);
}

/// Zero-byte classes (Drive exports) hold no upload bytes, so the count bound
/// is what keeps their queue finite.
#[tokio::test]
async fn the_waiting_queue_is_bounded_by_count() {
    let mut policy = MemoryPolicy::from_ceiling(CgroupMemory {
        limit_bytes: 4 * 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    });
    let index = WorkClass::DriveUpload.index();
    policy.classes[index].max_concurrency = 0;
    let admission = Arc::new(MemoryAdmission::new(policy));

    let mut waiters = Vec::new();
    for _ in 0..(MAX_QUEUED_PER_CLASS + 1) {
        let admission = Arc::clone(&admission);
        waiters.push(tokio::spawn(async move {
            admission.admit_for(WorkClass::DriveUpload, 0, Some("tenant-a")).await
        }));
    }
    tokio::time::sleep(Duration::from_millis(50)).await;

    let snapshot = admission.snapshot();
    assert_eq!(snapshot.queued[index], MAX_QUEUED_PER_CLASS);
    assert_eq!(snapshot.queued_bytes[index], 0);
    assert_eq!(snapshot.queue_full_refusals_total, 1);

    for waiter in &waiters {
        waiter.abort();
    }
    for waiter in waiters {
        match waiter.await {
            Ok(_) => {}
            Err(_) => {}
        }
    }
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(admission.snapshot().queued[index], 0);
}

/// The health snapshot is numeric only: even after a named tenant reserved
/// bytes, no tenant id, filename or document text appears in it, and no new
/// field escapes the allow-list.
#[test]
fn the_snapshot_stays_content_free() {
    const SECRET_TENANT: &str = "tenant-acme-corp-007";
    const SECRET_FILE: &str = "confidential-salary-sheet.xlsx";
    let admission = four_gib();
    let permit = admission.try_admit_for(WorkClass::SheetsImport, 4 * MIB, Some(SECRET_TENANT));
    assert!(permit.is_ok());

    let serialized = serde_json::to_value(admission.snapshot()).expect("snapshot serializes");
    let text = serialized.to_string();
    for secret in [SECRET_TENANT, SECRET_FILE] {
        assert!(!text.contains(secret), "snapshot leaked {secret}: {text}");
    }
    if let Some(object) = serialized.as_object() {
        let allowed = [
            "cgroup_limit_bytes",
            "cgroup_source",
            "cgroup_current_bytes",
            "request_budget_bytes",
            "reserved_peak_bytes",
            "peak_reserved_bytes",
            "active",
            "queued",
            "queued_bytes",
            "tenant_buckets",
            "busiest_tenant_leases",
            "max_leases_per_tenant",
            "admitted_total",
            "rejected_total",
            "budget_refusals_total",
            "tenant_refusals_total",
            "queue_full_refusals_total",
        ];
        for key in object.keys() {
            assert!(
                allowed.contains(&key.as_str()),
                "unexpected snapshot field {key}"
            );
        }
    }
}

/// A refusal is transient and leaves the ledger untouched: retrying after the
/// holder is gone succeeds and the counters show no drift.
#[test]
fn a_refused_reservation_leaves_no_drift() {
    let admission = one_gib();
    let held = admission.try_admit_for(WorkClass::DocsImport, 20 * MIB, Some("tenant-a"));
    assert!(held.is_ok());
    let before = admission.snapshot();
    for _ in 0..3 {
        let refused = admission.try_admit_for(WorkClass::SheetsImport, 10 * MIB, Some("tenant-b"));
        assert!(refused.is_err());
    }
    let after = admission.snapshot();
    assert_eq!(after.reserved_peak_bytes, before.reserved_peak_bytes);
    assert_eq!(after.active, before.active);
    assert_eq!(after.budget_refusals_total, before.budget_refusals_total + 3);
    assert_eq!(after.rejected_total, before.rejected_total + 3);
    assert_eq!(after.admitted_total, before.admitted_total);
}

/// `FairnessRefusal` stays a retryable, content-free enum even though the gate
/// maps it to the shared `Busy` 429 contract.
#[test]
fn fairness_refusals_are_retryable() {
    let refusal = FairnessRefusal::TenantShare {
        tenant_leases: 4,
        max_leases: 4,
    };
    assert!(refusal.is_retryable());
    assert_eq!(refusal.reason(), "tenant_share");
}
