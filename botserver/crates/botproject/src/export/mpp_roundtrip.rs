//! #4266 — deterministic native `.mpp` verification seam.
//!
//! A compiled MPP14 reader cannot establish write support. This module holds
//! the executable acceptance contract used before a writer is advertised:
//! an independent OLE/CFB container reader, a unique-ID round-trip comparison
//! covering every field required by the issue, and a save-copy delivery seam
//! that rejects renamed XML, non-project containers and unchanged source
//! bytes. Real Microsoft Project desktop results still have to be recorded for
//! a build; until then every version reports unavailable.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::mpp::{validate_mpp_copy_output, MppWriteError};
use super::mpp_host::{
    MPP_DESKTOP_ROUND_TRIP_CHECKS, MPP_UNVERIFIED_WRITE_VERSIONS, MPP_WRITER_CANDIDATES,
};

#[path = "mpp_roundtrip_reader.rs"]
mod reader;
pub use reader::{read_native_mpp_independently, MppIndependentReadReport, MPP_CFB_HEADER_BYTES};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppLinkSnapshot {
    pub predecessor_unique_id: u32,
    pub dependency_type: String,
    pub signed_lag_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppAssignmentSnapshot {
    pub resource_unique_id: u32,
    pub units_percent: i32,
    pub work_minutes: i64,
    pub start_offset_minutes: i64,
    pub finish_offset_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppBaselineSnapshot {
    pub slot: u8,
    pub start_offset_minutes: i64,
    pub finish_offset_minutes: i64,
    pub duration_minutes: i64,
    pub work_minutes: i64,
    pub cost_cents: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppShiftSnapshot {
    pub start_offset_minutes: i64,
    pub finish_offset_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppTaskSnapshot {
    pub unique_id: u32,
    pub name: String,
    pub duration_minutes: i64,
    pub start_offset_minutes: i64,
    pub finish_offset_minutes: i64,
    pub outline_level: u32,
    pub parent_unique_id: Option<u32>,
    pub shifts: Vec<MppShiftSnapshot>,
    pub links: Vec<MppLinkSnapshot>,
    pub assignments: Vec<MppAssignmentSnapshot>,
    pub actual_start_offset_minutes: Option<i64>,
    pub actual_finish_offset_minutes: Option<i64>,
    pub actual_work_minutes: i64,
    pub baselines: Vec<MppBaselineSnapshot>,
    pub custom_fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppCalculationOptions {
    pub calculation_mode: String,
    pub honor_constraints: bool,
    pub split_in_progress_tasks: bool,
    pub move_actuals_with_edits: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppScheduleSnapshot {
    pub options: MppCalculationOptions,
    pub driving_path_unique_ids: Vec<u32>,
    pub project_finish_offset_minutes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppPlanSnapshot {
    pub tasks: Vec<MppTaskSnapshot>,
    pub schedule: MppScheduleSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppRoundTripMismatch {
    pub category: String,
    pub unique_id: Option<u32>,
    pub detail: String,
}

fn mismatch(
    out: &mut Vec<MppRoundTripMismatch>,
    category: &str,
    unique_id: Option<u32>,
    detail: String,
) {
    out.push(MppRoundTripMismatch {
        category: category.to_string(),
        unique_id,
        detail,
    });
}

fn compare_task(
    expected: &MppTaskSnapshot,
    actual: &MppTaskSnapshot,
    out: &mut Vec<MppRoundTripMismatch>,
) {
    let id = Some(expected.unique_id);
    if expected.name != actual.name {
        mismatch(out, "renamed_task", id, format!("expected {:?}, got {:?}", expected.name, actual.name));
    }
    if expected.duration_minutes != actual.duration_minutes {
        mismatch(out, "duration", id, format!("expected {}, got {}", expected.duration_minutes, actual.duration_minutes));
    }
    if expected.links != actual.links {
        mismatch(out, "signed_lag", id, format!("expected {:?}, got {:?}", expected.links, actual.links));
    }
    if expected.outline_level != actual.outline_level
        || expected.parent_unique_id != actual.parent_unique_id
    {
        mismatch(out, "hierarchy", id, format!("expected level {} parent {:?}, got level {} parent {:?}", expected.outline_level, expected.parent_unique_id, actual.outline_level, actual.parent_unique_id));
    }
    if expected.start_offset_minutes != actual.start_offset_minutes
        || expected.finish_offset_minutes != actual.finish_offset_minutes
        || expected.shifts != actual.shifts
    {
        mismatch(out, "shifts", id, format!("expected start {} finish {} shifts {:?}, got start {} finish {} shifts {:?}", expected.start_offset_minutes, expected.finish_offset_minutes, expected.shifts, actual.start_offset_minutes, actual.finish_offset_minutes, actual.shifts));
    }
    if expected.assignments != actual.assignments {
        mismatch(out, "resource_assignments", id, format!("expected {:?}, got {:?}", expected.assignments, actual.assignments));
    }
    if expected.actual_start_offset_minutes != actual.actual_start_offset_minutes
        || expected.actual_finish_offset_minutes != actual.actual_finish_offset_minutes
        || expected.actual_work_minutes != actual.actual_work_minutes
    {
        mismatch(out, "actuals", id, format!("expected actuals {:?}..{:?} work {}, got {:?}..{:?} work {}", expected.actual_start_offset_minutes, expected.actual_finish_offset_minutes, expected.actual_work_minutes, actual.actual_start_offset_minutes, actual.actual_finish_offset_minutes, actual.actual_work_minutes));
    }
    if expected.baselines != actual.baselines {
        mismatch(out, "baselines", id, format!("expected {:?}, got {:?}", expected.baselines, actual.baselines));
    }
    if expected.custom_fields != actual.custom_fields {
        mismatch(out, "custom_fields", id, format!("expected {:?}, got {:?}", expected.custom_fields, actual.custom_fields));
    }
}

/// Check that a snapshot describes one self-consistent recalculated schedule:
/// unique IDs are unambiguous, the project finish is the latest task finish,
/// and every driving-path entry names a real task.
pub fn validate_mpp_plan_snapshot(snapshot: &MppPlanSnapshot) -> Vec<String> {
    let mut failures = Vec::new();
    let mut seen = BTreeSet::new();
    for task in &snapshot.tasks {
        if !seen.insert(task.unique_id) {
            failures.push(format!("duplicate task unique id {}", task.unique_id));
        }
    }
    if let Some(latest_finish) = snapshot
        .tasks
        .iter()
        .map(|task| task.finish_offset_minutes)
        .max()
    {
        if snapshot.schedule.project_finish_offset_minutes != latest_finish {
            failures.push(format!(
                "project finish {} does not match latest task finish {latest_finish}",
                snapshot.schedule.project_finish_offset_minutes
            ));
        }
    }
    let mut path_seen = BTreeSet::new();
    for id in &snapshot.schedule.driving_path_unique_ids {
        if !seen.contains(id) {
            failures.push(format!("driving path references missing task {id}"));
        }
        if !path_seen.insert(*id) {
            failures.push(format!("driving path repeats task {id}"));
        }
    }
    failures
}

/// Compare the original edited plan with the reopened native result by unique
/// ID, including the driving path and finish under matching calculation options.
pub fn compare_mpp_round_trip(
    expected: &MppPlanSnapshot,
    actual: &MppPlanSnapshot,
) -> Vec<MppRoundTripMismatch> {
    let mut out = Vec::new();
    let mut actual_tasks: BTreeMap<u32, &MppTaskSnapshot> = BTreeMap::new();
    for task in &actual.tasks {
        actual_tasks.insert(task.unique_id, task);
    }
    let mut seen = Vec::new();
    for task in &expected.tasks {
        seen.push(task.unique_id);
        match actual_tasks.get(&task.unique_id) {
            Some(actual_task) => compare_task(task, actual_task, &mut out),
            None => mismatch(&mut out, "task_set", Some(task.unique_id), "task missing after round trip".to_string()),
        }
    }
    for task in &actual.tasks {
        if !seen.contains(&task.unique_id) {
            mismatch(&mut out, "task_set", Some(task.unique_id), "unexpected task after round trip".to_string());
        }
    }
    if expected.schedule.options != actual.schedule.options {
        mismatch(&mut out, "calculation_options", None, format!("expected {:?}, got {:?}", expected.schedule.options, actual.schedule.options));
    }
    if expected.schedule.driving_path_unique_ids != actual.schedule.driving_path_unique_ids {
        mismatch(&mut out, "driving_path", None, format!("expected {:?}, got {:?}", expected.schedule.driving_path_unique_ids, actual.schedule.driving_path_unique_ids));
    }
    if expected.schedule.project_finish_offset_minutes
        != actual.schedule.project_finish_offset_minutes
    {
        mismatch(&mut out, "finish", None, format!("expected {}, got {}", expected.schedule.project_finish_offset_minutes, actual.schedule.project_finish_offset_minutes));
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MppVerifiedRoundTrip {
    pub build: String,
    pub project_version: String,
    pub microsoft_project_version: String,
    pub platform: String,
    pub writer_candidate: String,
    pub checks: BTreeMap<String, bool>,
    pub reopened_in_general_bots: bool,
    pub independent_reader: MppIndependentReadReport,
    pub expected: MppPlanSnapshot,
    pub actual: MppPlanSnapshot,
}

/// Verify a recorded desktop round trip. Any missing check, mismatched field,
/// unmatched calculation option or non-native payload rejects the record.
pub fn verify_mpp_round_trip(
    record: &MppVerifiedRoundTrip,
    generated_bytes: &[u8],
) -> Result<(), Vec<String>> {
    let mut failures = Vec::new();
    if record.build.trim().is_empty() {
        failures.push("missing build".to_string());
    }
    if !record.project_version.starts_with("MPP") {
        failures.push("missing MPP project version".to_string());
    }
    if record.microsoft_project_version.trim().is_empty() {
        failures.push("missing Microsoft Project version".to_string());
    }
    if !matches!(record.platform.as_str(), "windows" | "linux" | "macos") {
        failures.push(format!("unsupported platform {}", record.platform));
    }
    if !MPP_WRITER_CANDIDATES.contains(&record.writer_candidate.as_str()) {
        failures.push(format!("unknown writer candidate {}", record.writer_candidate));
    }
    for check in MPP_DESKTOP_ROUND_TRIP_CHECKS {
        if record.checks.get(*check) != Some(&true) {
            failures.push(format!("round-trip check not passed: {check}"));
        }
    }
    if !record.reopened_in_general_bots {
        failures.push("result was not reopened in General Bots".to_string());
    }
    match read_native_mpp_independently(generated_bytes) {
        Ok(fresh) => {
            if !fresh.native_cfb || !fresh.has_project_stream {
                failures.push("independent reader did not confirm a native project container".to_string());
            }
            if fresh != record.independent_reader {
                failures.push("recorded independent-reader report does not match generated bytes".to_string());
            }
        }
        Err(reason) => failures.push(format!("independent reader rejected output: {reason}")),
    }
    for failure in validate_mpp_plan_snapshot(&record.expected) {
        failures.push(format!("expected plan is not self-consistent: {failure}"));
    }
    for failure in validate_mpp_plan_snapshot(&record.actual) {
        failures.push(format!("reopened plan is not self-consistent: {failure}"));
    }
    if record.expected.schedule.options != record.actual.schedule.options {
        failures.push("calculation options do not match".to_string());
    }
    for mismatch in compare_mpp_round_trip(&record.expected, &record.actual) {
        failures.push(format!("{} mismatch: {}", mismatch.category, mismatch.detail));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures)
    }
}

#[derive(Debug, Clone)]
pub struct MppCopyArtifact {
    pub bytes: Vec<u8>,
    pub independent_reader: MppIndependentReadReport,
}

/// Save-copy delivery seam used once a writer is proven. It validates native
/// container signature, rejects byte-for-byte original output after edits and
/// runs the independent reader before returning bytes. Any failure leaves the
/// caller's source bytes untouched.
pub fn deliver_mpp_copy<F>(
    project_id: Uuid,
    original_bytes: Option<&[u8]>,
    source_modified: bool,
    writer: F,
) -> Result<MppCopyArtifact, MppWriteError>
where
    F: FnOnce() -> Result<Vec<u8>, MppWriteError>,
{
    let bytes = writer()?;
    validate_mpp_copy_output(project_id, original_bytes, &bytes, source_modified)?;
    match read_native_mpp_independently(&bytes) {
        Ok(independent_reader) => Ok(MppCopyArtifact { bytes, independent_reader }),
        Err(_) => Err(MppWriteError::invalid_native_container(project_id)),
    }
}

/// Per-version publication table. The build records no verified desktop round
/// trip, so every known write generation is explicitly unavailable.
pub fn version_results_json() -> Value {
    let mut results = serde_json::Map::new();
    for version in MPP_UNVERIFIED_WRITE_VERSIONS {
        results.insert(
            (*version).to_string(),
            json!({
                "version": version,
                "status": "unavailable",
                "write": false,
                "verified_round_trips": 0,
                "reason": "No recorded Microsoft Project desktop round trip for this build; native .mpp save is not advertised."
            }),
        );
    }
    Value::Object(results)
}

#[cfg(test)]
#[path = "mpp_roundtrip_tests.rs"]
mod tests;
