use super::*;
use crate::shared::memory_admission::cgroup::FALLBACK_LIMIT_BYTES;
use crate::shared::memory_admission::policy::MIB;
use std::time::Duration;

#[test]
fn concurrent_office_classes_share_peak_budget_and_release_on_drop() -> Result<(), AdmissionError> {
    let gate = MemoryAdmission::new(MemoryPolicy::from_ceiling(CgroupMemory {
        limit_bytes: 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    }));
    let held = gate.try_admit_for(WorkClass::DocsImport, 20 * MIB, Some("tenant-a"))?;
    assert!(matches!(
        gate.try_admit_for(WorkClass::SheetsImport, 10 * MIB, Some("tenant-b")),
        Err(AdmissionError::Busy { .. })
    ));
    let small = gate.try_admit_for(WorkClass::OfficeJsonSave, MIB, Some("tenant-c"))?;
    assert_eq!(gate.snapshot().reserved_peak_bytes, 248 * MIB);
    drop(held);
    drop(small);
    assert_eq!(gate.snapshot().reserved_peak_bytes, 0);
    let _admitted = gate.try_admit_for(WorkClass::SheetsImport, 10 * MIB, Some("tenant-b"))?;
    Ok(())
}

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
fn snapshot_exposes_cgroup_and_queue_state() {
    let admission = fallback();
    let snapshot = admission.snapshot();
    assert_eq!(snapshot.cgroup_limit_bytes, FALLBACK_LIMIT_BYTES);
    assert_eq!(snapshot.cgroup_source, CgroupSource::Fallback);
    assert_eq!(snapshot.request_budget_bytes, 384 * MIB);
    assert_eq!(snapshot.queued, [0; 6]);
    assert_eq!(snapshot.active, [0; 6]);
}

#[tokio::test]
async fn queued_waiter_is_observable_and_cancellation_safe() {
    let ceiling = CgroupMemory {
        limit_bytes: 4 * 1024 * MIB,
        current_bytes: None,
        source: CgroupSource::V2,
    };
    let mut policy = MemoryPolicy::from_ceiling(ceiling);
    let index = WorkClass::DocsImport.index();
    policy.classes[index].max_concurrency = 0;
    let admission = Arc::new(MemoryAdmission::new(policy));

    let waiting = {
        let admission = Arc::clone(&admission);
        tokio::spawn(async move { admission.admit_for(WorkClass::DocsImport, 1, None).await })
    };
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(admission.queued_for(WorkClass::DocsImport), 1);
    assert_eq!(admission.snapshot().queued[0], 1);

    waiting.abort();
    match waiting.await {
        Ok(_) => {}
        Err(_) => {}
    }
    assert_eq!(admission.queued_for(WorkClass::DocsImport), 0);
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
        assert_eq!(admission.snapshot().active[4], 1);
        drop(permit);
    }
    assert_eq!(admission.snapshot().active[4], 0);
}

#[test]
fn export_resizing_respects_other_classes_and_releases_the_updated_peak() -> Result<(), AdmissionError> {
    let gate = fallback();
    let mut export = gate.try_admit(WorkClass::OfficeExport, MIB)?;
    let import = gate.try_admit(WorkClass::DocsImport, 20 * MIB)?;
    assert!(matches!(
        export.resize(10 * MIB, None),
        Err(AdmissionError::Busy { .. })
    ));
    assert_eq!(gate.snapshot().reserved_peak_bytes, 256 * MIB);
    drop(import);
    export.resize(10 * MIB, None)?;
    assert_eq!(gate.snapshot().reserved_peak_bytes, 160 * MIB);
    export.resize(2 * MIB, None)?;
    assert_eq!(gate.snapshot().reserved_peak_bytes, 32 * MIB);
    drop(export);
    assert_eq!(gate.snapshot().reserved_peak_bytes, 0);
    Ok(())
}
