//! #4274 — end-to-end resource unit conversion through the production
//! MS Project XML importer/exporter, capacity helpers and schedule engine.

use super::*;

use crate::export::export_ms_project_xml;
use crate::import::{ImportOptions, ImportResult, ProjectImportService};
use crate::{simulate_acceleration, AccelerationRequest};

const RATIO_CASES: [(&str, f64, f64, f64, f64, &str); 5] = [
    // name, XML ratio, internal percent, capacity on 8h day, overload for 6h
    ("ratio-0", 0.0, 0.0, 0.0, 6.0, "0"),
    ("ratio-0.01", 0.01, 1.0, 0.08, 5.92, "0.01"),
    ("ratio-0.5", 0.5, 50.0, 4.0, 2.0, "0.5"),
    ("ratio-1", 1.0, 100.0, 8.0, 0.0, "1"),
    ("ratio-2", 2.0, 200.0, 16.0, 0.0, "2"),
];

fn xml_fixture() -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>#4274 unit boundary</Name>
  <StartDate>2026-01-05T08:00:00</StartDate>
  <FinishDate>2026-01-05T17:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
"#,
    );
    let task_names = [
        "ratio-0",
        "ratio-0.01",
        "ratio-0.5",
        "ratio-1",
        "ratio-2",
        "material",
        "cost",
        "only-units",
        "explicit-work",
        "no-info",
        "explicit-zero",
    ];
    for (index, name) in task_names.iter().enumerate() {
        let uid = (index + 1) as i32;
        xml.push_str(&format!(
            "    <Task>\n      <UID>{uid}</UID>\n      <Name>{name}</Name>\n      <WBS>{uid}</WBS>\n      <OutlineLevel>1</OutlineLevel>\n      <Start>2026-01-05T08:00:00</Start>\n      <Finish>2026-01-05T17:00:00</Finish>\n      <Duration>PT8H</Duration>\n    </Task>\n"
        ));
    }
    xml.push_str("  </Tasks>\n  <Resources>\n");
    let resources = [
        ("ratio-0", 1, "0"),
        ("ratio-0.01", 1, "0.01"),
        ("ratio-0.5", 1, "0.5"),
        ("ratio-1", 1, "1"),
        ("ratio-2", 1, "2"),
        ("material", 0, "2.5"),
        ("cost", 2, "12.5"),
        ("only-units", 1, "1"),
        ("explicit-work", 1, "0.5"),
        ("no-info", 1, "1"),
        ("explicit-zero", 1, "1"),
    ];
    for (index, (name, kind, units)) in resources.iter().enumerate() {
        let uid = (index + 1) as i32;
        xml.push_str(&format!(
            "    <Resource>\n      <UID>{uid}</UID>\n      <Name>{name}</Name>\n      <Type>{kind}</Type>\n      <MaxUnits>{units}</MaxUnits>\n    </Resource>\n"
        ));
    }
    xml.push_str("  </Resources>\n  <Assignments>\n");
    let assignments = [
        ("ratio-0", "      <Units>0</Units>\n      <Work>PT6H</Work>\n"),
        ("ratio-0.01", "      <Units>0.01</Units>\n      <Work>PT6H</Work>\n"),
        ("ratio-0.5", "      <Units>0.5</Units>\n      <Work>PT6H</Work>\n"),
        ("ratio-1", "      <Units>1</Units>\n      <Work>PT6H</Work>\n"),
        ("ratio-2", "      <Units>2</Units>\n      <Work>PT6H</Work>\n"),
        ("material", "      <Units>2.5</Units>\n"),
        ("cost", "      <Units>12.5</Units>\n"),
        ("only-units", "      <Units>0.5</Units>\n"),
        (
            "explicit-work",
            "      <Units>0.5</Units>\n      <Work>PT3H</Work>\n",
        ),
        ("no-info", ""),
        ("explicit-zero", "      <Units>0</Units>\n"),
    ];
    for (index, (_, body)) in assignments.iter().enumerate() {
        let uid = (index + 1) as i32;
        xml.push_str(&format!(
            "    <Assignment>\n      <UID>{uid}</UID>\n      <TaskUID>{uid}</TaskUID>\n      <ResourceUID>{uid}</ResourceUID>\n{body}      <Start>2026-01-05T08:00:00</Start>\n      <Finish>2026-01-05T17:00:00</Finish>\n    </Assignment>\n"
        ));
    }
    xml.push_str("  </Assignments>\n</Project>\n");
    xml
}

fn import(xml: &str) -> ImportResult {
    ProjectImportService::new()
        .import(xml.as_bytes(), ImportOptions::default())
        .expect("fixture XML must import")
}

fn container_block<'a>(
    xml: &'a str,
    open_tag: &str,
    close_tag: &str,
    marker: &str,
) -> &'a str {
    let mut offset = 0;
    while let Some(relative) = xml[offset..].find(open_tag) {
        let start = offset + relative;
        let end_relative = xml[start..]
            .find(close_tag)
            .expect("container close tag");
        let end = start + end_relative + close_tag.len();
        let block = &xml[start..end];
        if block.contains(marker) {
            return block;
        }
        offset = end;
    }
    panic!("missing {open_tag} block containing {marker}");
}

fn tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(block[start..end].to_string())
}

fn resource_block<'a>(xml: &'a str, name: &str) -> &'a str {
    container_block(xml, "<Resource>", "</Resource>", &format!("<Name>{name}</Name>"))
}

fn task_uid(xml: &str, task_name: &str) -> String {
    let task = container_block(
        xml,
        "<Task>",
        "</Task>",
        &format!("<Name>{task_name}</Name>"),
    );
    tag_text(task, "UID").expect("task UID")
}

fn assignment_block<'a>(xml: &'a str, task_name: &str) -> &'a str {
    let uid = task_uid(xml, task_name);
    container_block(
        xml,
        "<Assignment>",
        "</Assignment>",
        &format!("<TaskUID>{uid}</TaskUID>"),
    )
}

fn resource_named<'a>(result: &'a ImportResult, name: &str) -> &'a Resource {
    result
        .resources
        .iter()
        .find(|resource| resource.name == name)
        .unwrap_or_else(|| panic!("resource {name}"))
}

fn assignment_for_task<'a>(
    result: &'a ImportResult,
    task_name: &str,
) -> (&'a ProjectTask, &'a ResourceAssignment) {
    let task = result
        .tasks
        .iter()
        .find(|task| task.name == task_name)
        .unwrap_or_else(|| panic!("task {task_name}"));
    let assignment = result
        .assignments
        .iter()
        .find(|assignment| assignment.task_id == task.id)
        .unwrap_or_else(|| panic!("assignment for {task_name}"));
    (task, assignment)
}

fn assert_close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "{label}: expected {expected}, got {actual}"
    );
}

fn assert_ratio_table(result: &ImportResult, exported: &str, label: &str) {
    assert_eq!(
        result.project.settings.resource_units_version,
        RESOURCE_UNITS_PERCENT_VERSION,
        "{label}: project provenance"
    );
    let settings = &result.project.settings;
    let hours_per_day = f64::from(settings.hours_per_day);
    assert_close(hours_per_day, 8.0, &format!("{label}: hours per day"));
    for (name, _ratio, percent, capacity, overload, ratio_text) in RATIO_CASES {
        let resource = resource_named(result, name);
        assert_eq!(resource.resource_type, ResourceType::Work);
        assert_eq!(
            resource.meta.units_version,
            Some(RESOURCE_UNITS_PERCENT_VERSION),
            "{label}: {name} provenance"
        );
        assert_close(
            f64::from(resource.max_units),
            percent,
            &format!("{label}: {name} internal percent"),
        );
        let available = hours_per_day * resource_capacity_fraction(resource, settings);
        assert_close(available, capacity, &format!("{label}: {name} capacity"));
        assert_close(
            (6.0 - available).max(0.0),
            overload,
            &format!("{label}: {name} overload"),
        );
        let (_, assignment) = assignment_for_task(result, name);
        assert_close(
            f64::from(assignment.units),
            percent,
            &format!("{label}: {name} assignment percent"),
        );
        assert_close(
            assignment_fraction(assignment, resource, settings),
            percent / 100.0,
            &format!("{label}: {name} assignment fraction"),
        );
        assert_eq!(assignment.meta.units_version, Some(RESOURCE_UNITS_PERCENT_VERSION));
        assert_eq!(assignment.meta.units_present, Some(true));
        assert_eq!(assignment.meta.work_present, Some(true));
        assert!(assignment.work_hours > 0.0);

        let resource_xml = resource_block(exported, name);
        assert_eq!(
            tag_text(resource_xml, "MaxUnits").as_deref(),
            Some(ratio_text),
            "{label}: {name} exported MaxUnits"
        );
        let assignment_xml = assignment_block(exported, name);
        assert_eq!(
            tag_text(assignment_xml, "Units").as_deref(),
            Some(ratio_text),
            "{label}: {name} exported assignment Units"
        );
    }
    let resource_json = serde_json::to_value(resource_named(result, "ratio-0.5")).expect("json");
    assert_eq!(resource_json["max_units"].as_f64(), Some(50.0));
    assert_eq!(
        resource_json["units_version"],
        serde_json::json!(RESOURCE_UNITS_PERCENT_VERSION)
    );
}

#[test]
fn xml_round_trips_preserve_ratio_table_and_explicit_work_through_production_boundary() {
    let xml = xml_fixture();
    let first = import(&xml);
    let first_export = export_ms_project_xml(
        &first.project,
        &first.tasks,
        &first.resources,
        &first.assignments,
    )
    .expect("MS Project XML export");
    assert_ratio_table(&first, &first_export, "first");

    let second = import(&first_export);
    let second_export = export_ms_project_xml(
        &second.project,
        &second.tasks,
        &second.resources,
        &second.assignments,
    )
    .expect("MS Project XML export");
    assert_ratio_table(&second, &second_export, "second");

    let third = import(&second_export);
    let third_export = export_ms_project_xml(
        &third.project,
        &third.tasks,
        &third.resources,
        &third.assignments,
    )
    .expect("MS Project XML export");
    assert_ratio_table(&third, &third_export, "third");

    // Material and cost rows keep raw quantities and are never capacity.
    let settings = &first.project.settings;
    for (name, raw, expected_version) in [
        ("material", 2.5, RESOURCE_UNITS_RAW_VERSION),
        ("cost", 12.5, RESOURCE_UNITS_RAW_VERSION),
    ] {
        let resource = resource_named(&first, name);
        assert_eq!(resource.meta.units_version, Some(expected_version));
        assert_close(f64::from(resource.max_units), raw, &format!("{name} raw"));
        assert_close(
            resource_capacity_fraction(resource, settings),
            0.0,
            &format!("{name} has no work capacity"),
        );
        let (_, assignment) = assignment_for_task(&first, name);
        assert_eq!(assignment.meta.units_version, Some(expected_version));
        assert_eq!(assignment.meta.work_present, Some(false));
        assert_close(
            assignment_fraction(assignment, resource, settings),
            0.0,
            &format!("{name} assignment has no work fraction"),
        );
        assert_eq!(
            tag_text(resource_block(&first_export, name), "MaxUnits").as_deref(),
            Some(if name == "material" { "2.5" } else { "12.5" })
        );
        assert_eq!(
            tag_text(assignment_block(&first_export, name), "Units").as_deref(),
            Some(if name == "material" { "2.5" } else { "12.5" })
        );
    }
}

#[test]
fn assignment_modes_round_trip_units_only_explicit_work_and_no_information() {
    let xml = xml_fixture();
    let first = import(&xml);
    let first_export = export_ms_project_xml(
        &first.project,
        &first.tasks,
        &first.resources,
        &first.assignments,
    )
    .expect("MS Project XML export");
    let second = import(&first_export);
    let second_export = export_ms_project_xml(
        &second.project,
        &second.tasks,
        &second.resources,
        &second.assignments,
    )
    .expect("MS Project XML export");

    for (result, exported) in [(&first, &first_export), (&second, &second_export)] {
        // Only Units: 0.5 ratio -> 50% internal, no explicit Work.
        let only_resource = resource_named(result, "only-units");
        let (_, only) = assignment_for_task(result, "only-units");
        assert_eq!(only.meta.units_present, Some(true));
        assert_eq!(only.meta.work_present, Some(false));
        assert_close(f64::from(only.units), 50.0, "only Units percent");
        assert_close(
            assignment_fraction(only, only_resource, &result.project.settings),
            0.5,
            "only Units fraction",
        );

        // Explicit Work 3h overrides the 50% allocation for effort.
        let work_resource = resource_named(result, "explicit-work");
        let (_, explicit) = assignment_for_task(result, "explicit-work");
        assert_eq!(explicit.meta.units_present, Some(true));
        assert_eq!(explicit.meta.work_present, Some(true));
        assert_close(f64::from(explicit.work_hours), 3.0, "explicit Work hours");
        assert_close(
            assignment_fraction(explicit, work_resource, &result.project.settings),
            0.5,
            "explicit Work keeps Units fraction",
        );

        // No Units and no Work stays unknown instead of defaulting to 100%.
        let no_resource = resource_named(result, "no-info");
        let (_, none) = assignment_for_task(result, "no-info");
        assert_eq!(none.meta.units_present, Some(false));
        assert_eq!(none.meta.work_present, Some(false));
        assert_close(
            assignment_fraction(none, no_resource, &result.project.settings),
            0.0,
            "no information is not 100%",
        );

        // Explicit zero Units stays an explicit zero, distinct from missing.
        let zero_resource = resource_named(result, "explicit-zero");
        let (_, zero) = assignment_for_task(result, "explicit-zero");
        assert_eq!(zero.meta.units_present, Some(true));
        assert_eq!(zero.meta.work_present, Some(false));
        assert_close(
            assignment_fraction(zero, zero_resource, &result.project.settings),
            0.0,
            "explicit zero fraction",
        );

        let only_xml = assignment_block(exported, "only-units");
        assert_eq!(tag_text(only_xml, "Units").as_deref(), Some("0.5"));
        assert_eq!(tag_text(only_xml, "Work"), None);
        let explicit_xml = assignment_block(exported, "explicit-work");
        assert_eq!(tag_text(explicit_xml, "Units").as_deref(), Some("0.5"));
        assert_eq!(tag_text(explicit_xml, "Work").as_deref(), Some("PT3H"));
        let none_xml = assignment_block(exported, "no-info");
        assert_eq!(tag_text(none_xml, "Units"), None);
        assert_eq!(tag_text(none_xml, "Work"), None);
        let zero_xml = assignment_block(exported, "explicit-zero");
        assert_eq!(tag_text(zero_xml, "Units").as_deref(), Some("0"));
        assert_eq!(tag_text(zero_xml, "Work"), None);
    }

    // The production schedule engine honors explicit Work (3h) rather than
    // deriving 4h from the 50% allocation on an 8h day.
    let work_task = first
        .tasks
        .iter()
        .find(|task| task.name == "explicit-work")
        .expect("explicit-work task")
        .clone();
    let work_resource = resource_named(&first, "explicit-work").clone();
    let work_assignment = first
        .assignments
        .iter()
        .find(|assignment| assignment.task_id == work_task.id)
        .expect("explicit-work assignment")
        .clone();
    let mut project = first.project.clone();
    project.end_date = Some(work_task.end_date);
    let simulation = simulate_acceleration(
        &project,
        &[work_task],
        &[work_resource],
        &[work_assignment],
        &AccelerationRequest {
            months: Some(1),
            ..AccelerationRequest::default()
        },
    )
    .expect("production acceleration simulation");
    let unchanged = simulation
        .candidates
        .iter()
        .find(|candidate| candidate.id == "unchanged")
        .expect("unchanged candidate");
    assert_close(unchanged.peak_load.before_hours, 3.0, "engine explicit work");
    assert_close(unchanged.peak_load.before_capacity, 4.0, "engine capacity");
    assert_close(unchanged.peak_load.overload_hours, 0.0, "engine overload");
}
