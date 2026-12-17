//! #4274 — versioned snapshot normalization through the production helpers.

use super::*;

use crate::import::{ImportOptions, ProjectImportService};

const SNAPSHOT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>#4274 snapshot provenance</Name>
  <StartDate>2026-01-05T08:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>full</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-01-05T08:00:00</Start><Finish>2026-01-05T17:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>half</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-01-05T08:00:00</Start><Finish>2026-01-05T17:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>3</UID><Name>material-task</Name><WBS>3</WBS><OutlineLevel>1</OutlineLevel><Start>2026-01-05T08:00:00</Start><Finish>2026-01-05T17:00:00</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
  <Resources>
    <Resource><UID>1</UID><Name>full</Name><Type>1</Type><MaxUnits>1</MaxUnits></Resource>
    <Resource><UID>2</UID><Name>half</Name><Type>1</Type><MaxUnits>0.5</MaxUnits></Resource>
    <Resource><UID>3</UID><Name>material</Name><Type>0</Type><MaxUnits>2.5</MaxUnits></Resource>
  </Resources>
  <Assignments>
    <Assignment><UID>1</UID><TaskUID>1</TaskUID><ResourceUID>1</ResourceUID><Units>1</Units></Assignment>
    <Assignment><UID>2</UID><TaskUID>2</TaskUID><ResourceUID>2</ResourceUID><Units>0.5</Units></Assignment>
    <Assignment><UID>3</UID><TaskUID>3</TaskUID><ResourceUID>3</ResourceUID><Units>2.5</Units></Assignment>
  </Assignments>
</Project>
"#;

fn assert_close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "{label}: expected {expected}, got {actual}"
    );
}

#[test]
fn legacy_snapshots_resolve_units_from_provenance_never_magnitude() {
    let imported = ProjectImportService::new()
        .import(SNAPSHOT_XML.as_bytes(), ImportOptions::default())
        .expect("snapshot fixture imports");
    let mut projects = vec![imported.project.clone()];
    let mut resources = imported.resources.clone();
    let mut assignments = imported.assignments.clone();

    // Legacy unversioned project/resource stored 1 means 1%, never guessed 100%.
    projects[0].settings.resource_units_version = RESOURCE_UNITS_LEGACY_VERSION;
    let full_resource = &mut resources[0];
    full_resource.max_units = 1.0;
    full_resource.meta.units_version = None;
    let half_resource = &mut resources[1];
    half_resource.max_units = 0.5;
    half_resource.meta.units_version = Some(RESOURCE_UNITS_RATIO_VERSION);
    let material_resource = &mut resources[2];
    material_resource.max_units = 2.5;
    material_resource.meta.units_version = Some(RESOURCE_UNITS_RAW_VERSION);

    assignments[0].units = 1.0;
    assignments[0].meta.units_version = None;
    assignments[1].units = 0.5;
    assignments[1].meta.units_version = Some(RESOURCE_UNITS_RATIO_VERSION);
    assignments[2].units = 2.5;
    assignments[2].meta.units_version = Some(RESOURCE_UNITS_RAW_VERSION);

    normalize_snapshot_units(&mut projects, &mut resources, &mut assignments);

    assert_eq!(
        projects[0].settings.resource_units_version,
        RESOURCE_UNITS_PERCENT_VERSION
    );
    assert_close(f64::from(resources[0].max_units), 1.0, "legacy stored 1 is 1%");
    assert_eq!(
        resources[0].meta.units_version,
        Some(RESOURCE_UNITS_PERCENT_VERSION)
    );
    assert_close(
        f64::from(resources[1].max_units),
        50.0,
        "explicit ratio version 0.5 is 50%",
    );
    assert_eq!(
        resources[1].meta.units_version,
        Some(RESOURCE_UNITS_PERCENT_VERSION)
    );
    assert_close(
        f64::from(resources[2].max_units),
        2.5,
        "material raw quantity preserved",
    );
    assert_eq!(
        resources[2].meta.units_version,
        Some(RESOURCE_UNITS_RAW_VERSION)
    );
    assert_close(f64::from(assignments[0].units), 1.0, "legacy assignment 1 is 1%");
    assert_close(f64::from(assignments[1].units), 50.0, "ratio assignment 0.5 is 50%");
    assert_close(f64::from(assignments[2].units), 2.5, "material assignment raw");

    // A stored 1 under ratio provenance is 100%, while the same 1 under
    // percent provenance remains 1%; magnitude is never inspected.
    assert_close(
        percent_from_stored(
            1.0,
            Some(RESOURCE_UNITS_RATIO_VERSION),
            RESOURCE_UNITS_PERCENT_VERSION,
        ),
        100.0,
        "ratio provenance 1 is 100%",
    );
    assert_close(
        percent_from_stored(
            1.0,
            Some(RESOURCE_UNITS_PERCENT_VERSION),
            RESOURCE_UNITS_PERCENT_VERSION,
        ),
        1.0,
        "percent provenance 1 is 1%",
    );
    assert_close(
        percent_from_stored(1.0, None, RESOURCE_UNITS_LEGACY_VERSION),
        1.0,
        "legacy 1 is 1%",
    );
}
