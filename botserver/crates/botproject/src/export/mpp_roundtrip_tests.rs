use std::collections::BTreeMap;

use serde_json::json;

use super::*;

fn write_dir_entry(entry: &mut [u8], name: &str, object_type: u8) {
    let units: Vec<u16> = name.encode_utf16().collect();
    for (index, unit) in units.iter().take(31).enumerate() {
        let start = index * 2;
        entry[start..start + 2].copy_from_slice(&unit.to_le_bytes());
    }
    let name_len = ((units.len().min(31) + 1) * 2) as u16;
    entry[64..66].copy_from_slice(&name_len.to_le_bytes());
    entry[66] = object_type;
}

/// Deterministic minimal OLE/CFB header plus one directory sector.
fn cfb_fixture(stream_name: &str) -> Vec<u8> {
    let mut bytes = vec![0u8; 1536];
    bytes[..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    bytes[0x18..0x1A].copy_from_slice(&0x003Eu16.to_le_bytes());
    bytes[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes());
    bytes[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes());
    bytes[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes());
    bytes[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
    bytes[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
    bytes[0x30..0x34].copy_from_slice(&1u32.to_le_bytes());
    bytes[0x4C..0x50].copy_from_slice(&0u32.to_le_bytes());
    let fat = &mut bytes[512..1024];
    fat[0..4].copy_from_slice(&0xFFFF_FFFDu32.to_le_bytes());
    fat[4..8].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
    let directory = &mut bytes[1024..1536];
    write_dir_entry(&mut directory[0..128], "Root Entry", 5);
    write_dir_entry(&mut directory[128..256], stream_name, 2);
    bytes
}

fn sample_plan() -> MppPlanSnapshot {
    let mut custom_fields = BTreeMap::new();
    custom_fields.insert("Text1".to_string(), "Fabricated".to_string());
    let task = MppTaskSnapshot {
        unique_id: 42,
        name: "Renamed erection task".to_string(),
        duration_minutes: 960,
        start_offset_minutes: 480,
        finish_offset_minutes: 1440,
        outline_level: 2,
        parent_unique_id: Some(1),
        shifts: vec![MppShiftSnapshot {
            start_offset_minutes: 480,
            finish_offset_minutes: 960,
        }],
        links: vec![MppLinkSnapshot {
            predecessor_unique_id: 41,
            dependency_type: "FS".to_string(),
            signed_lag_minutes: -120,
        }],
        assignments: vec![MppAssignmentSnapshot {
            resource_unique_id: 7,
            units_percent: 100,
            work_minutes: 960,
            start_offset_minutes: 480,
            finish_offset_minutes: 1440,
        }],
        actual_start_offset_minutes: Some(480),
        actual_finish_offset_minutes: Some(960),
        actual_work_minutes: 480,
        baselines: vec![MppBaselineSnapshot {
            slot: 0,
            start_offset_minutes: 480,
            finish_offset_minutes: 1440,
            duration_minutes: 960,
            work_minutes: 960,
            cost_cents: 125_000,
        }],
        custom_fields,
    };
    let predecessor = MppTaskSnapshot {
        unique_id: 41,
        name: "Prepared erection".to_string(),
        duration_minutes: 480,
        start_offset_minutes: 480,
        finish_offset_minutes: 960,
        outline_level: 1,
        parent_unique_id: None,
        shifts: vec![MppShiftSnapshot {
            start_offset_minutes: 480,
            finish_offset_minutes: 960,
        }],
        links: Vec::new(),
        assignments: Vec::new(),
        actual_start_offset_minutes: None,
        actual_finish_offset_minutes: None,
        actual_work_minutes: 0,
        baselines: Vec::new(),
        custom_fields: BTreeMap::new(),
    };
    MppPlanSnapshot {
        tasks: vec![task, predecessor],
        schedule: MppScheduleSnapshot {
            options: MppCalculationOptions {
                calculation_mode: "automatic".to_string(),
                honor_constraints: true,
                split_in_progress_tasks: true,
                move_actuals_with_edits: false,
            },
            driving_path_unique_ids: vec![41, 42],
            project_finish_offset_minutes: 1440,
        },
    }
}

fn verified_record(native: &[u8]) -> MppVerifiedRoundTrip {
    let mut checks = BTreeMap::new();
    for check in MPP_DESKTOP_ROUND_TRIP_CHECKS {
        checks.insert((*check).to_string(), true);
    }
    let independent_reader = read_native_mpp_independently(native)
        .expect("fixture must pass independent reader");
    MppVerifiedRoundTrip {
        build: "test-build".to_string(),
        project_version: "MPP14".to_string(),
        microsoft_project_version: "Microsoft Project 2021".to_string(),
        platform: "windows".to_string(),
        writer_candidate: "microsoft_project_desktop".to_string(),
        checks,
        reopened_in_general_bots: true,
        independent_reader,
        expected: sample_plan(),
        actual: sample_plan(),
    }
}

#[test]
fn independent_reader_accepts_native_cfb_and_rejects_fake_containers() {
    let native = cfb_fixture("Project");
    let report = read_native_mpp_independently(&native).expect("native fixture accepted");
    assert!(report.native_cfb);
    assert!(report.has_project_stream);
    assert_eq!(report.stream_names, vec!["Project".to_string()]);

    let mut renamed_xml = b"<?xml version=\"1.0\"?><Project/>".to_vec();
    renamed_xml.resize(512, b' ');
    assert!(read_native_mpp_independently(&renamed_xml).is_err());

    let workbook = cfb_fixture("Workbook");
    let error = read_native_mpp_independently(&workbook)
        .expect_err("non-project CFB container rejected");
    assert!(error.contains("Microsoft Project"));
}

#[test]
fn comparison_detects_every_required_round_trip_category() {
    let expected = sample_plan();
    assert!(compare_mpp_round_trip(&expected, &expected).is_empty());

    let mut actual = expected.clone();
    if let Some(task) = actual.tasks.first_mut() {
        task.name = "Different".to_string();
        task.duration_minutes = 480;
        task.links[0].signed_lag_minutes = 120;
        task.outline_level = 1;
        task.shifts[0].finish_offset_minutes = 900;
        task.assignments[0].units_percent = 50;
        task.actual_work_minutes = 240;
        task.baselines[0].cost_cents = 1;
        task.custom_fields
            .insert("Text1".to_string(), "Changed".to_string());
    }
    actual.schedule.options.honor_constraints = false;
    actual.schedule.driving_path_unique_ids = vec![42];
    actual.schedule.project_finish_offset_minutes = 960;

    let categories: Vec<String> = compare_mpp_round_trip(&expected, &actual)
        .into_iter()
        .map(|mismatch| mismatch.category)
        .collect();
    for required in [
        "renamed_task",
        "duration",
        "signed_lag",
        "hierarchy",
        "shifts",
        "resource_assignments",
        "actuals",
        "baselines",
        "custom_fields",
        "calculation_options",
        "driving_path",
        "finish",
    ] {
        assert!(
            categories.iter().any(|category| category == required),
            "missing {required} in {categories:?}"
        );
    }
}

#[test]
fn round_trip_verification_accepts_complete_fixture_and_rejects_failures() {
    let native = cfb_fixture("Project");
    let record = verified_record(&native);
    assert!(verify_mpp_round_trip(&record, &native).is_ok());

    let mut missing_check = record.clone();
    missing_check
        .checks
        .insert(MPP_DESKTOP_ROUND_TRIP_CHECKS[0].to_string(), false);
    let failures = verify_mpp_round_trip(&missing_check, &native)
        .expect_err("missing desktop check rejected");
    assert!(failures.iter().any(|failure| failure.contains("round-trip check")));

    let mut renamed = record.clone();
    if let Some(task) = renamed.actual.tasks.first_mut() {
        task.name = "Lost rename".to_string();
    }
    let failures =
        verify_mpp_round_trip(&renamed, &native).expect_err("renamed task mismatch rejected");
    assert!(failures.iter().any(|failure| failure.contains("renamed_task")));

    let mut xml = b"<?xml version=\"1.0\"?><Project/>".to_vec();
    xml.resize(512, b' ');
    assert!(verify_mpp_round_trip(&record, &xml).is_err());
}

#[test]
fn round_trip_verification_rejects_inconsistent_or_duplicate_plans() {
    let native = cfb_fixture("Project");
    let record = verified_record(&native);
    assert!(validate_mpp_plan_snapshot(&record.expected).is_empty());

    let mut duplicate = record.clone();
    if let Some(task) = duplicate.expected.tasks.first().cloned() {
        duplicate.expected.tasks.push(task);
    }
    let failures = verify_mpp_round_trip(&duplicate, &native)
        .expect_err("duplicate unique ids rejected");
    assert!(failures
        .iter()
        .any(|failure| failure.contains("duplicate task unique id")));

    let mut wrong_finish = record.clone();
    wrong_finish.actual.schedule.project_finish_offset_minutes = 960;
    let failures = verify_mpp_round_trip(&wrong_finish, &native)
        .expect_err("recalculated finish mismatch rejected");
    assert!(failures
        .iter()
        .any(|failure| failure.contains("does not match latest task finish")));

    let mut missing_driver = record.clone();
    missing_driver.expected.schedule.driving_path_unique_ids = vec![41, 999];
    let failures = verify_mpp_round_trip(&missing_driver, &native)
        .expect_err("driving path must reference real tasks");
    assert!(failures
        .iter()
        .any(|failure| failure.contains("driving path references missing task")));
}

#[test]
fn save_copy_seam_rejects_fake_outputs_and_preserves_original() {
    let original = cfb_fixture("Project");
    let mut edited = original.clone();
    edited[1300] = 7;
    let artifact = deliver_mpp_copy(Uuid::from_u128(9), Some(&original), true, || Ok(edited.clone()))
        .expect("valid changed native copy accepted");
    assert!(artifact.independent_reader.native_cfb);

    let fake = deliver_mpp_copy(Uuid::from_u128(9), Some(&original), true, || {
        let mut xml = b"<?xml version=\"1.0\"?><Project/>".to_vec();
        xml.resize(512, b' ');
        Ok(xml)
    })
    .expect_err("renamed XML rejected");
    assert_eq!(fake.error, "not_native_mpp");

    let unchanged = deliver_mpp_copy(Uuid::from_u128(9), Some(&original), true, || {
        Ok(original.clone())
    })
    .expect_err("unchanged original after edits rejected");
    assert_eq!(unchanged.error, "unchanged_source_bytes");

    let workbook = deliver_mpp_copy(Uuid::from_u128(9), None, false, || {
        Ok(cfb_fixture("Workbook"))
    })
    .expect_err("non-project CFB rejected");
    assert_eq!(workbook.error, "not_native_mpp");
}

#[test]
fn version_results_mark_every_unverified_generation_unavailable() {
    let caps = crate::export::mpp::capabilities_json();
    assert_eq!(caps["export"]["mpp"]["write"], json!(false));
    assert_eq!(caps["export"]["mpp"]["write_versions"], json!([]));
    assert_eq!(caps["export"]["mpp"]["verified_round_trips"], json!([]));
    let results = caps["export"]["mpp"]["version_results"]
        .as_object()
        .expect("version results object");
    assert_eq!(results.len(), MPP_UNVERIFIED_WRITE_VERSIONS.len());
    for version in MPP_UNVERIFIED_WRITE_VERSIONS {
        let entry = results.get(*version).expect("version entry");
        assert_eq!(entry["status"], json!("unavailable"));
        assert_eq!(entry["write"], json!(false));
    }
}
