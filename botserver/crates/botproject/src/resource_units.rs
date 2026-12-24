//! #4274 — one internal unit for work resource capacity and assignment units.
//!
//! Native API, UI and snapshots store percentage points: `100.0` is one
//! full-time work resource (100%), `50.0` is half time, `200.0` is a pooled
//! resource of two full-time people. Microsoft Project XML stores ratios
//! (`1.0` = 100%, `0.5` = 50%, `2.0` = 200%), so conversion happens exactly
//! once at the XML import/export boundary.
//!
//! `units_version` records provenance for stored numbers: 0 is a legacy
//! unversioned snapshot whose numbers were already displayed as percentage
//! points, 1 is a ratio, 2 is percentage points and 3 is raw material/cost
//! quantity. Legacy values are resolved deterministically from provenance,
//! never guessed from magnitude: a stored `1` is not assumed to be 100%.

use std::collections::HashMap;

use uuid::Uuid;

use crate::types::*;

/// Upper bound for pathological percentages (1000 full-time resources).
pub const MAX_RESOURCE_UNITS_PERCENT: f64 = 100_000.0;

/// P06 — supported unit provenance versions. Unknown versions must be refused
/// instead of being interpreted as if they were percentage points.
pub const KNOWN_RESOURCE_UNITS_VERSIONS: [u8; 4] = [
    RESOURCE_UNITS_LEGACY_VERSION,
    RESOURCE_UNITS_RATIO_VERSION,
    RESOURCE_UNITS_PERCENT_VERSION,
    RESOURCE_UNITS_RAW_VERSION,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceUnitsError {
    pub record_version: Option<u8>,
    pub project_version: u8,
}

impl std::fmt::Display for ResourceUnitsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "unknown resource unit scaling version (record={:?}, project={}); refusing to guess units",
            self.record_version, self.project_version
        )
    }
}

impl std::error::Error for ResourceUnitsError {}

pub fn units_version_is_known(version: u8) -> bool {
    KNOWN_RESOURCE_UNITS_VERSIONS.contains(&version)
}

/// P06 — refuse an unknown scaling version before any conversion happens.
pub fn validate_units_version(
    record_version: Option<u8>,
    project_version: u8,
) -> Result<u8, ResourceUnitsError> {
    if let Some(version) = record_version {
        if !units_version_is_known(version) {
            return Err(ResourceUnitsError {
                record_version: Some(version),
                project_version,
            });
        }
    }
    if !units_version_is_known(project_version) {
        return Err(ResourceUnitsError {
            record_version,
            project_version,
        });
    }
    Ok(resolved_units_version(record_version, project_version))
}

/// P06 — validate the project and every stored resource/assignment provenance
/// version before a write or an export converts units.
pub fn validate_resource_units(
    project: &Project,
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<(), ResourceUnitsError> {
    let project_version = project.settings.resource_units_version;
    validate_units_version(None, project_version)?;
    for resource in resources {
        validate_units_version(resource.meta.units_version, project_version)?;
    }
    for assignment in assignments {
        validate_units_version(assignment.meta.units_version, project_version)?;
    }
    Ok(())
}

fn non_negative(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Resolve which unit version applies to one stored number. Per-record
/// provenance wins; otherwise the project snapshot version; legacy snapshots
/// default to percentage points (the historic API/UI contract).
pub fn resolved_units_version(record_version: Option<u8>, project_version: u8) -> u8 {
    match record_version {
        Some(version) if version != RESOURCE_UNITS_LEGACY_VERSION => version,
        _ if project_version != RESOURCE_UNITS_LEGACY_VERSION => project_version,
        _ => RESOURCE_UNITS_PERCENT_VERSION,
    }
}

fn percent_for_known_version(value: f32, version: u8) -> f64 {
    let raw = non_negative(f64::from(value));
    match version {
        RESOURCE_UNITS_RATIO_VERSION => (raw * 100.0).min(MAX_RESOURCE_UNITS_PERCENT),
        RESOURCE_UNITS_RAW_VERSION => raw,
        _ => raw.min(MAX_RESOURCE_UNITS_PERCENT),
    }
}

/// Convert one stored value to the canonical internal percentage points.
pub fn percent_from_stored(value: f32, record_version: Option<u8>, project_version: u8) -> f64 {
    percent_for_known_version(
        value,
        resolved_units_version(record_version, project_version),
    )
}

/// Checked conversion used where an unknown scaling version must be refused
/// instead of silently treated as a percentage.
pub fn percent_from_stored_checked(
    value: f32,
    record_version: Option<u8>,
    project_version: u8,
) -> Result<f64, ResourceUnitsError> {
    let version = validate_units_version(record_version, project_version)?;
    Ok(percent_for_known_version(value, version))
}

/// Convert one stored value to a capacity/assignment fraction (1.0 = 100%).
pub fn fraction_from_stored(value: f32, record_version: Option<u8>, project_version: u8) -> f64 {
    percent_from_stored(value, record_version, project_version) / 100.0
}

/// Convert an MS Project XML ratio to canonical internal percentage points.
pub fn percent_from_xml_ratio(ratio: f64) -> f32 {
    (non_negative(ratio) * 100.0).clamp(0.0, MAX_RESOURCE_UNITS_PERCENT) as f32
}

/// Convert canonical internal percentage points to an MS Project XML ratio.
pub fn ratio_from_percent(percent: f64) -> f64 {
    non_negative(percent) / 100.0
}

/// Stable decimal formatting for XML ratios without exposing f32 noise.
pub fn format_xml_ratio(ratio: f64) -> String {
    let mut text = format!("{:.8}", non_negative(ratio));
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text.is_empty() {
        "0".to_string()
    } else {
        text
    }
}

/// The unit version a new record of this resource type is stored with.
pub fn units_version_for_type(resource_type: ResourceType) -> u8 {
    match resource_type {
        ResourceType::Work => RESOURCE_UNITS_PERCENT_VERSION,
        ResourceType::Material | ResourceType::Cost => RESOURCE_UNITS_RAW_VERSION,
    }
}

/// Work resources convert XML ratios to percentages; material quantities and
/// cost rates stay raw at the XML boundary.
pub fn units_from_xml_ratio(ratio: f64, resource_type: ResourceType) -> f32 {
    match resource_type {
        ResourceType::Work => percent_from_xml_ratio(ratio),
        ResourceType::Material | ResourceType::Cost => non_negative(ratio) as f32,
    }
}

/// P06 — value written to `<MaxUnits>` for a resource (ratio for work).
/// Unknown unit provenance is refused instead of falling back to percentages.
pub fn resource_xml_max_units(
    resource: &Resource,
    settings: &ProjectSettings,
) -> Result<f64, ResourceUnitsError> {
    let version = validate_units_version(
        resource.meta.units_version,
        settings.resource_units_version,
    )?;
    match resource.resource_type {
        ResourceType::Work => Ok(ratio_from_percent(percent_for_known_version(
            resource.max_units,
            version,
        ))),
        ResourceType::Material | ResourceType::Cost => Ok(non_negative(f64::from(resource.max_units))),
    }
}

/// P06 — value written to an assignment's `<Units>` (ratio for work
/// resources). Unknown unit provenance is refused.
pub fn assignment_xml_units(
    assignment: &ResourceAssignment,
    resource_type: ResourceType,
    settings: &ProjectSettings,
) -> Result<f64, ResourceUnitsError> {
    let version = validate_units_version(
        assignment.meta.units_version,
        settings.resource_units_version,
    )?;
    match resource_type {
        ResourceType::Work => Ok(ratio_from_percent(percent_for_known_version(
            assignment.units,
            version,
        ))),
        ResourceType::Material | ResourceType::Cost => Ok(non_negative(f64::from(assignment.units))),
    }
}

/// P06 — value written to a baseline assignment's `<Units>`.
pub fn baseline_assignment_xml_units(
    units: f32,
    resource_type: ResourceType,
    settings: &ProjectSettings,
) -> Result<f64, ResourceUnitsError> {
    let version = validate_units_version(None, settings.resource_units_version)?;
    match resource_type {
        ResourceType::Work => Ok(ratio_from_percent(percent_for_known_version(units, version))),
        ResourceType::Material | ResourceType::Cost => Ok(non_negative(f64::from(units))),
    }
}

/// Work capacity fraction; zero max units means zero capacity, never 1%.
pub fn resource_capacity_fraction(resource: &Resource, settings: &ProjectSettings) -> f64 {
    if resource.resource_type != ResourceType::Work {
        return 0.0;
    }
    fraction_from_stored(
        resource.max_units,
        resource.meta.units_version,
        settings.resource_units_version,
    )
}

/// P06 — checked work capacity fraction for paths that must refuse unknown
/// scaling versions instead of interpreting them as percentages.
pub fn resource_capacity_fraction_checked(
    resource: &Resource,
    settings: &ProjectSettings,
) -> Result<f64, ResourceUnitsError> {
    validate_units_version(resource.meta.units_version, settings.resource_units_version)?;
    if resource.resource_type != ResourceType::Work {
        return Ok(0.0);
    }
    Ok(fraction_from_stored(
        resource.max_units,
        resource.meta.units_version,
        settings.resource_units_version,
    ))
}

/// Assignment fraction for a work resource. Explicit zero stays zero and a
/// missing Units value does not silently become 100%.
pub fn assignment_fraction(
    assignment: &ResourceAssignment,
    resource: &Resource,
    settings: &ProjectSettings,
) -> f64 {
    if resource.resource_type != ResourceType::Work
        || assignment.meta.units_present == Some(false)
    {
        return 0.0;
    }
    fraction_from_stored(
        assignment.units,
        assignment.meta.units_version,
        settings.resource_units_version,
    )
}

/// P06 — checked assignment fraction for paths that must refuse unknown
/// scaling versions instead of interpreting them as percentages.
pub fn assignment_fraction_checked(
    assignment: &ResourceAssignment,
    resource: &Resource,
    settings: &ProjectSettings,
) -> Result<f64, ResourceUnitsError> {
    validate_units_version(assignment.meta.units_version, settings.resource_units_version)?;
    if resource.resource_type != ResourceType::Work
        || assignment.meta.units_present == Some(false)
    {
        return Ok(0.0);
    }
    Ok(fraction_from_stored(
        assignment.units,
        assignment.meta.units_version,
        settings.resource_units_version,
    ))
}

fn provenance_is_known(record_version: Option<u8>, project_version: u8) -> bool {
    units_version_is_known(project_version)
        && record_version.map(units_version_is_known).unwrap_or(true)
}

/// Rewrite one resource row into canonical internal provenance. Unknown
/// provenance is left untouched so a later write/export can refuse it rather
/// than silently guessing a scaling.
pub fn normalize_resource_units(resource: &mut Resource, project_version: u8) {
    if !provenance_is_known(resource.meta.units_version, project_version) {
        return;
    }
    if resource.resource_type == ResourceType::Work {
        let percent = percent_from_stored(
            resource.max_units,
            resource.meta.units_version,
            project_version,
        );
        resource.max_units = percent.clamp(0.0, MAX_RESOURCE_UNITS_PERCENT) as f32;
        resource.meta.units_version = Some(RESOURCE_UNITS_PERCENT_VERSION);
    } else {
        resource.meta.units_version = Some(RESOURCE_UNITS_RAW_VERSION);
    }
}

/// Rewrite one assignment row into canonical internal provenance. Unknown
/// provenance is preserved so a later write/export can refuse it.
pub fn normalize_assignment_units(
    assignment: &mut ResourceAssignment,
    resource_type: ResourceType,
    project_version: u8,
) {
    if !provenance_is_known(assignment.meta.units_version, project_version) {
        return;
    }
    if resource_type == ResourceType::Work {
        let percent = percent_from_stored(
            assignment.units,
            assignment.meta.units_version,
            project_version,
        );
        assignment.units = percent.clamp(0.0, MAX_RESOURCE_UNITS_PERCENT) as f32;
        assignment.meta.units_version = Some(RESOURCE_UNITS_PERCENT_VERSION);
    } else {
        assignment.meta.units_version = Some(RESOURCE_UNITS_RAW_VERSION);
    }
}

fn normalize_baseline_assignment_units(
    units: &mut f32,
    resource_type: ResourceType,
    project_version: u8,
) {
    if !units_version_is_known(project_version) {
        return;
    }
    if resource_type == ResourceType::Work {
        *units = percent_from_stored(*units, None, project_version)
            .clamp(0.0, MAX_RESOURCE_UNITS_PERCENT) as f32;
    }
}

/// Hydrate one org snapshot into the canonical percentage-point unit while
/// preserving explicit version provenance from older records.
pub fn normalize_snapshot_units(
    projects: &mut [Project],
    resources: &mut [Resource],
    assignments: &mut [ResourceAssignment],
) {
    let versions: HashMap<Uuid, u8> = projects
        .iter()
        .map(|project| (project.id, project.settings.resource_units_version))
        .collect();
    let mut resource_info: HashMap<Uuid, (ResourceType, Uuid)> = HashMap::new();
    for resource in resources.iter_mut() {
        let version = versions
            .get(&resource.project_id)
            .copied()
            .unwrap_or(RESOURCE_UNITS_LEGACY_VERSION);
        normalize_resource_units(resource, version);
        resource_info.insert(resource.id, (resource.resource_type, resource.project_id));
    }
    for assignment in assignments.iter_mut() {
        let (resource_type, project_version) = resource_info
            .get(&assignment.resource_id)
            .map(|(resource_type, project_id)| {
                (
                    *resource_type,
                    versions
                        .get(project_id)
                        .copied()
                        .unwrap_or(RESOURCE_UNITS_LEGACY_VERSION),
                )
            })
            .unwrap_or((ResourceType::Work, RESOURCE_UNITS_LEGACY_VERSION));
        normalize_assignment_units(assignment, resource_type, project_version);
    }
    for project in projects.iter_mut() {
        let project_version = project.settings.resource_units_version;
        if !units_version_is_known(project_version) {
            continue;
        }
        for slot in &mut project.baselines {
            for revision in &mut slot.revisions {
                for assignment in &mut revision.assignments {
                    let resource_type = resource_info
                        .get(&assignment.resource_id)
                        .map(|(resource_type, _)| *resource_type)
                        .unwrap_or(ResourceType::Work);
                    normalize_baseline_assignment_units(
                        &mut assignment.units,
                        resource_type,
                        project_version,
                    );
                }
            }
        }
        project.settings.resource_units_version = RESOURCE_UNITS_PERCENT_VERSION;
    }
}

#[cfg(test)]
#[path = "resource_units_tests.rs"]
mod resource_units_tests;
#[cfg(test)]
#[path = "resource_units_snapshot_tests.rs"]
mod resource_units_snapshot_tests;
#[cfg(test)]
#[path = "resource_units_export_tests.rs"]
mod resource_units_export_tests;
