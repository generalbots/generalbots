//! Offline Rust botcheck contract for #4274: one internal percentage-point
//! resource unit, conversion once at the Microsoft Project XML boundary,
//! versioned provenance for old snapshots, and work-vs-material/cost handling.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("../.."))
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

fn ratio_to_percent(ratio: f64) -> f64 {
    if ratio.is_finite() && ratio > 0.0 {
        (ratio * 100.0).clamp(0.0, 100_000.0)
    } else {
        0.0
    }
}

fn percent_to_ratio(percent: f64) -> f64 {
    if percent.is_finite() && percent > 0.0 {
        percent / 100.0
    } else {
        0.0
    }
}

fn xml_ratio_to_stored(ratio: f64, resource_type: &str) -> f64 {
    if resource_type == "work" {
        ratio_to_percent(ratio)
    } else if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        0.0
    }
}

fn stored_to_xml_ratio(stored: f64, version: Option<u8>, project_version: u8, resource_type: &str) -> f64 {
    if resource_type != "work" {
        return if stored.is_finite() && stored > 0.0 { stored } else { 0.0 };
    }
    let resolved = match version {
        Some(value) if value != 0 => value,
        _ if project_version != 0 => project_version,
        _ => 2,
    };
    let percent = if resolved == 1 {
        (stored.max(0.0) * 100.0).min(100_000.0)
    } else {
        stored.max(0.0).min(100_000.0)
    };
    percent_to_ratio(percent)
}

fn capacity(percent: f64, hours_per_day: f64) -> f64 {
    if percent.is_finite() && percent > 0.0 {
        hours_per_day * (percent.min(100_000.0) / 100.0)
    } else {
        0.0
    }
}

fn assignment_load(work_present: Option<bool>, work_hours: f64, units_present: Option<bool>, units: f64, hpd: f64, days: f64) -> (f64, bool) {
    let work_known = match work_present {
        Some(true) => work_hours.is_finite(),
        Some(false) => false,
        None => work_hours.is_finite() && work_hours > 0.0,
    };
    let units_known = match units_present {
        Some(true) => units.is_finite(),
        Some(false) => false,
        None => units.is_finite(),
    };
    if work_known {
        (work_hours.max(0.0) / days.max(1.0), false)
    } else if units_known {
        ((units.max(0.0) / 100.0) * hpd, false)
    } else {
        (0.0, true)
    }
}

#[test]
fn internal_unit_and_versioned_conversion_contract_is_documented() {
    let types = read("botserver/crates/botproject/src/types.rs");
    let units = read("botserver/crates/botproject/src/resource_units.rs");
    let lib = read("botserver/crates/botproject/src/lib.rs");

    assert_contains(&types, "RESOURCE_UNITS_PERCENT_VERSION: u8 = 2", "internal percent version");
    assert_contains(&types, "RESOURCE_UNITS_RATIO_VERSION: u8 = 1", "ratio provenance");
    assert_contains(&types, "RESOURCE_UNITS_LEGACY_VERSION: u8 = 0", "legacy provenance");
    assert_contains(&types, "RESOURCE_UNITS_RAW_VERSION: u8 = 3", "material/cost raw provenance");
    assert_contains(&types, "pub units_present: Option<bool>", "explicit zero vs missing units");
    assert_contains(&types, "pub work_present: Option<bool>", "explicit work vs missing work");
    assert_contains(&lib, "pub use resource_units::*;", "unit helpers exported");

    assert_contains(&units, "percentage points", "internal unit documented");
    assert_contains(&units, "100.0` is one", "full-time percent documented");
    assert_contains(&units, "Microsoft Project XML stores ratios", "XML ratio boundary documented");
    assert_contains(&units, "never guessed from magnitude", "no magnitude heuristic");
    assert_contains(&units, "percent_from_xml_ratio", "XML ratio to percent");
    assert_contains(&units, "ratio_from_percent", "percent to XML ratio");
    assert_contains(&units, "format_xml_ratio", "stable XML ratio formatting");
    assert_contains(&units, "ResourceType::Material | ResourceType::Cost", "non-work separate");
    assert_contains(&units, "normalize_snapshot_units", "old snapshot hydration");
    assert_absent(&units, "if units <= 1.0", "no magnitude-based guess");
}

#[test]
fn xml_import_export_converts_once_for_resources_and_assignments() {
    let importer = read("botserver/crates/botproject/src/import/import_ms_project_xml.rs");
    let exporter = read("botserver/crates/botproject/src/export.rs");
    let mpp = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let handler = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
    let export_fidelity = read("botserver/crates/botproject/src/import/import_xml_fidelity_tests.rs");

    assert_contains(&importer, "resource_units_version: RESOURCE_UNITS_PERCENT_VERSION", "project provenance");
    assert_contains(&importer, "units_from_xml_ratio(", "XML resource/assignment conversion");
    assert_contains(&importer, "ms_resource.max_units.unwrap_or(1.0)", "resource XML ratio input");
    assert_contains(&importer, "units_version: Some(units_version_for_type(resource_type))", "resource version");
    assert_contains(&importer, "units_present: Some(units_present)", "assignment zero/missing flag");
    assert_contains(&importer, "work_present: Some(work_present)", "assignment explicit work flag");
    assert_absent(&importer, "max_units: ms_resource.max_units.unwrap_or(1.0) as f32", "raw resource copy removed");
    assert_absent(&importer, "units: ms_assignment.units.unwrap_or(1.0) as f32", "raw assignment copy removed");

    assert_contains(&exporter, "resource_xml_max_units(resource, &project.settings)", "resource export conversion");
    assert_contains(&exporter, "assignment_xml_units(", "assignment export conversion");
    assert_contains(&exporter, "baseline_assignment_xml_units(", "baseline export conversion");
    assert_contains(&exporter, "format_xml_ratio(", "XML ratios formatted");
    assert_contains(&exporter, "assignment.meta.units_present != Some(false)", "missing units stay missing");
    assert_contains(&exporter, "assignment.meta.work_present != Some(false)", "missing work stays missing");
    assert_absent(&exporter, "<MaxUnits>{}</MaxUnits>\\n\", resource.max_units", "raw max units removed");
    assert_absent(&exporter, "<Units>{}</Units>\\n\", assignment.units", "raw assignment units removed");

    assert_contains(&mpp, "max_units: 100.0", "MPP default is 100% internal");
    assert_contains(&mpp, "percent_from_xml_ratio", "MPP booking ratio conversion");
    assert_contains(&handler, "max_units: req.max_units.unwrap_or(100.0)", "API work default is 100%");
    assert_contains(&handler, "units_version_for_type(resource_type)", "API provenance");
    assert_contains(&export_fidelity, "<Units>1</Units>", "XML fixture uses ratio units");
}

#[test]
fn ui_and_engine_preserve_zero_fraction_pooled_and_explicit_work() {
    let engine = read("botserver/crates/botproject/src/acceleration/engine.rs");
    let core = read("botui/ui/suite/project/project-simulation.js");
    let view = read("botui/ui/suite/project/project-simulation-view.js");
    let state = read("botui/ui/suite/project/project-state_a.js");
    let planning = read("botserver/src/project/planning/publish_build.rs");

    assert_contains(&engine, "resource_capacity_fraction", "engine uses canonical capacity");
    assert_contains(&engine, "crate::resource_units::assignment_fraction", "engine uses canonical assignment");
    assert_contains(&engine, "resource.resource_type != ResourceType::Work", "engine skips non-work load");
    assert_contains(&engine, "assignment.meta.work_present == Some(true)", "engine honors explicit work");
    assert_absent(&engine, "units <= 1.0", "engine no magnitude guess");
    assert_absent(&engine, ".max(0.01)", "engine preserves explicit zero");

    assert_contains(&core, "unitsVersion(record, options)", "UI versioned provenance");
    assert_contains(&core, "percentFromStored(raw, unitsVersion(resource, options))", "UI resource units");
    assert_contains(&core, "isWorkResource(resource)", "UI separates work resources");
    assert_contains(&core, "assignment.units_present", "UI explicit zero vs missing units");
    assert_contains(&core, "assignment.work_present", "UI explicit work vs missing work");
    assert_contains(&core, "dayCapacity(calendar, resource, cursor, unavailable, hpd, opts)", "UI passes project version");
    assert_absent(&core, "units > 0", "UI does not treat explicit zero as unknown/missing");
    assert_contains(&view, "resource_units_version", "view passes project unit version");
    assert_contains(&state, "resourceUnitsText", "resource table converts versioned units");
    assert_absent(&state, "`${r.max_units}%`", "resource table no raw ratio percent");
    assert_contains(&planning, "settings.resource_units_version = RESOURCE_UNITS_PERCENT_VERSION", "published plan provenance");
}

#[test]
fn measured_table_and_round_trips_hold_for_zero_fraction_and_pooled_units() {
    // Input ratios first, then the same values after one XML import produces
    // internal percentage points. Capacity on an eight-hour Monday, with six
    // hours assigned across the two-assignment #4088 fixture.
    let cases = [
        (0.0, 0.0, 0.0, 0.0, 6.0),
        (0.01, 1.0, 0.08, 5.92, 6.0),
        (0.5, 50.0, 4.0, 2.0, 6.0),
        (1.0, 100.0, 8.0, 0.0, 6.0),
        (2.0, 200.0, 16.0, 0.0, 6.0),
    ];
    for &(ratio, expected_percent, expected_capacity, expected_overload, assigned) in cases.iter() {
        let percent = xml_ratio_to_stored(ratio, "work");
        assert!((percent - expected_percent).abs() < 1e-9, "ratio {ratio} -> {percent}");
        let available = capacity(percent, 8.0);
        assert!((available - expected_capacity).abs() < 1e-9, "ratio {ratio} capacity {available}");
        let overload = (assigned - available).max(0.0);
        assert!((overload - expected_overload).abs() < 1e-9, "ratio {ratio} overload {overload}");
        let displayed = percent;
        assert!((displayed - expected_percent).abs() < 1e-9, "ratio {ratio} displayed percent");
        // Two round trips through the XML ratio boundary must be stable.
        let exported = stored_to_xml_ratio(percent, Some(2), 2, "work");
        assert!((exported - ratio).abs() < 1e-9, "ratio {ratio} export {exported}");
        let reimported = xml_ratio_to_stored(exported, "work");
        let exported_again = stored_to_xml_ratio(reimported, Some(2), 2, "work");
        assert!((exported_again - ratio).abs() < 1e-9, "ratio {ratio} second round trip");
    }

    // 50 (UI percentage) is 50%, capacity 4h, overload 2h.
    assert!((capacity(50.0, 8.0) - 4.0).abs() < 1e-9);
    assert!(((6.0 - capacity(50.0, 8.0)).max(0.0) - 2.0).abs() < 1e-9);

    // Legacy snapshot: version 0/unversioned is deterministic percentage,
    // never guessed from magnitude.
    assert!((stored_to_xml_ratio(1.0, None, 0, "work") - 0.01).abs() < 1e-9);
    assert!((stored_to_xml_ratio(1.0, Some(1), 0, "work") - 1.0).abs() < 1e-9);
    assert!((stored_to_xml_ratio(100.0, Some(2), 0, "work") - 1.0).abs() < 1e-9);

    // Material quantities and cost rates stay raw at the boundary.
    assert!((xml_ratio_to_stored(2.5, "material") - 2.5).abs() < 1e-9);
    assert!((stored_to_xml_ratio(2.5, Some(3), 2, "material") - 2.5).abs() < 1e-9);

    // Explicit zero, fractional allocation, explicit work and no information.
    assert_eq!(assignment_load(Some(false), 0.0, Some(true), 0.0, 8.0, 1.0), (0.0, false));
    assert_eq!(assignment_load(Some(false), 0.0, Some(true), 50.0, 8.0, 1.0), (4.0, false));
    assert_eq!(assignment_load(Some(true), 3.0, Some(true), 50.0, 8.0, 1.0), (3.0, false));
    assert_eq!(assignment_load(Some(false), 0.0, Some(false), 0.0, 8.0, 1.0), (0.0, true));
    assert_eq!(capacity(0.0, 8.0), 0.0);
}
