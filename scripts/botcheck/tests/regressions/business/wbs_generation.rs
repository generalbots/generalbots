//! Offline Rust botcheck contract for #4289: editable WBS generation with
//! deliverables, estimates, approval milestones, scoped previews, bounded
//! batches and transactional retry over the last valid draft.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("../.."))
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn wbs_templates_carry_the_required_breakdown_and_gate_labels() {
    let wbs = read("botserver/src/project/planning/wbs.rs");
    let templates = read("botserver/src/project/planning/wbs/templates.rs");
    let types = read("botserver/src/project/planning/types.rs");

    assert!(wbs.contains("pub trait WorkPlanProvider"));
    assert!(wbs.contains("pub struct DeterministicPlanProvider"));
    assert!(wbs.contains("pub const MAX_WBS_TASKS"));
    assert!(wbs.contains("pub const WBS_BATCH_SIZE"));
    assert!(wbs.contains("uncertainty_explanation"));

    for field in [
        "pub wbs: String",
        "pub outline_level: u32",
        "pub parent_id: Option<Uuid>",
        "pub sibling_order: u32",
        "pub deliverable: Option<String>",
        "pub acceptance_criteria: Vec<String>",
        "pub effort: Option<EstimateRange>",
        "pub required_disciplines: Vec<String>",
        "pub resource_demand: Vec<RoleDemand>",
        "pub duration_days: Option<u32>",
        "pub lead_time_days: u32",
        "pub provenance: EstimateProvenance",
        "pub is_approval_gate: bool",
        "pub illustrative_gate: bool",
    ] {
        assert!(types.contains(field), "PlanningTask is missing {field}");
    }
    assert!(types.contains("pub struct PlanningDependency"));
    assert!(types.contains("pub predecessor_id: Uuid"));
    assert!(types.contains("pub dependency_type: DependencyType"));

    for phase in [
        "Program definition",
        "Design reviews",
        "Supplier readiness",
        "Integration",
        "Verification",
        "Certification review",
        "Handover",
    ] {
        assert!(templates.contains(phase), "aircraft template is missing {phase}");
    }
    assert!(templates.contains("Long-lead supplier selection"));
    assert!(templates.contains("lead_time_days: 10"));
    assert!(templates.contains("Illustrative gate - specialist review required"));
    assert!(templates.contains("No regulatory acceptance or completed approval is implied"));
    assert!(templates.contains("EstimateProvenance::Template"));
    assert!(templates.contains("EstimateProvenance::ModelInferred"));
    assert!(templates.contains("EstimateProvenance::Illustrative"));
    assert!(templates.contains("resolve_predecessor"));
    assert!(templates.contains("unique_name_to_wbs"));
    assert!(!templates.contains("by_wbs_name: HashMap<&str, &str>"));

    assert!(!templates.contains("percent_complete: 100"));
    assert!(!wbs.contains("regulatory acceptance is granted"));
}

#[test]
fn wbs_validation_covers_every_required_defect_before_scheduling() {
    let structure = read("botserver/src/project/planning/wbs/structure.rs");
    let ops = read("botserver/src/project/planning/ops.rs");

    for code in [
        "duplicate_id",
        "missing_parent",
        "cyclic_hierarchy",
        "invalid_estimate",
        "self_dependency",
        "missing_predecessor",
        "orphan_gate",
        "cyclic_dependency",
        "oversized_response",
    ] {
        assert!(structure.contains(code), "validate_wbs misses {code}");
    }
    assert!(structure.contains("effort.confidence < 0.0"));
    assert!(structure.contains("!has_children.contains(&t.id)"));
    assert!(structure.contains("task.effort = totals.get(&task.id)"));
    assert!(structure.contains("batch_size: WBS_BATCH_SIZE"));
    assert!(structure.contains("resumable: tasks.len() > WBS_BATCH_SIZE as usize"));
    assert!(structure.contains("validation_summary"));

    let recalc = ops
        .find("pub fn recalculate_draft")
        .and_then(|start| ops.get(start..))
        .unwrap_or_default();
    let guard = recalc
        .find("if !draft.validation.valid")
        .unwrap_or_else(|| panic!("recalculate_draft must guard scheduling on validation"));
    let schedule_call = recalc
        .find("calculate_schedule(")
        .unwrap_or_else(|| panic!("recalculate_draft must schedule valid drafts"));
    assert!(
        guard < schedule_call,
        "WBS validation must run before calculate_schedule"
    );
    assert!(recalc.contains("draft.schedule = None"));
    assert!(!recalc[..guard].contains("return;"));
}

#[test]
fn scoped_refinement_is_transactional_and_preserves_existing_work() {
    let refine = read("botserver/src/project/planning/wbs/refine.rs");
    let ops = read("botserver/src/project/planning/ops.rs");

    assert!(refine.contains("pub fn try_refine_scope"));
    assert!(refine.contains("pub fn refine_scope"));
    assert!(refine.contains("let mut candidate = tasks.clone();"));
    assert!(refine.contains("let validation = validate_wbs(&candidate);"));
    assert!(refine.contains("if !validation.valid"));
    let validate_at = refine
        .find("let validation = validate_wbs(&candidate);")
        .unwrap_or_else(|| panic!("candidate validation missing"));
    let commit_at = refine
        .find("*tasks = candidate;")
        .unwrap_or_else(|| panic!("candidate commit missing"));
    assert!(validate_at < commit_at, "validate before committing refinement");
    assert!(refine.contains("root.locked || root.manual"));
    assert!(refine.contains("default_refinement_tasks"));
    assert!(refine.contains("refinement_expansion"));
    assert!(refine.contains("milestone_owner"));
    assert!(!refine.contains("work package A"));
    assert!(!refine.contains("work package B"));
    assert!(!refine.contains("Generated scoped refinement"));
    assert!(ops.contains("try_refine_scope(&mut draft.tasks"));
    assert!(ops.contains("Err(validation) => Err(validation_summary(&validation))"));
}

#[test]
fn generation_parses_validates_and_preserves_the_last_valid_draft() {
    let parse = read("botserver/src/project/planning/wbs/parse.rs");
    let normalize = read("botserver/src/project/planning/wbs/normalize.rs");
    let generation = read("botserver/src/project/planning/wbs/generation.rs");
    let errors = read("botserver/src/project/planning/wbs/errors.rs");

    for marker in [
        "MAX_JSON_CANDIDATES",
        "fenced_blocks",
        "balanced_blocks",
        "json_candidates",
        "parse_payload",
        "RawWbsTask",
        "RawEffort",
        "RawDependency",
        "malformed_task",
        "no_tasks",
        "oversized_validation",
    ] {
        assert!(parse.contains(marker), "provider parsing misses {marker}");
    }
    for marker in [
        "resolve_stable",
        "ambiguous_predecessor",
        "missing_predecessor",
        "missing_parent",
        "fn parse_link_type",
        "fn parse_kind",
        "fn parse_provenance",
        "parent_id",
        "dependencies",
        "predecessor_ids",
    ] {
        assert!(normalize.contains(marker), "normalization misses {marker}");
    }
    for marker in [
        "apply_generated_tasks",
        "parse_generated_tasks",
        "ResumableWbsDraft",
        "accept_batch",
        "mark_interrupted",
        "retry_batch",
        "last_valid_tasks",
        "BatchWorkPlanProvider",
        "run_provider_batches",
        "BatchOutOfOrder",
        "from_last_valid",
    ] {
        assert!(generation.contains(marker), "generation state misses {marker}");
    }
    for marker in [
        "MalformedResponse",
        "Interrupted",
        "Validation",
        "malformed_response",
        "interrupted",
        "wbs_validation",
        "oversized_response",
    ] {
        assert!(errors.contains(marker), "generation failures miss {marker}");
    }
    let apply_start = generation
        .find("pub fn apply_generated_tasks")
        .unwrap_or_else(|| panic!("apply_generated_tasks missing"));
    let apply = &generation[apply_start
        ..generation
            .find("pub struct ResumableWbsDraft")
            .unwrap_or(generation.len())];
    let validate_at = apply
        .find("let validation = validate_wbs(&candidate);")
        .unwrap_or_else(|| panic!("generation must validate before commit"));
    let commit_at = apply
        .find("*tasks = candidate;")
        .unwrap_or_else(|| panic!("generation commit missing"));
    assert!(validate_at < commit_at, "commit only validated candidates");
    assert!(!apply.contains("unwrap_or_else(|| default"));
    assert!(generation.contains("candidate.extend(parsed);"));
    assert!(generation.contains("self.tasks = candidate;"));
    assert!(generation.contains("candidate.len() > MAX_WBS_TASKS"));
    assert!(generation.contains("clamp(1, (MAX_WBS_TASKS / WBS_BATCH_SIZE as usize).max(1))"));
}

#[test]
fn wbs_production_files_are_panic_free_and_bounded() {
    for rel in [
        "botserver/src/project/planning/wbs.rs",
        "botserver/src/project/planning/wbs/errors.rs",
        "botserver/src/project/planning/wbs/generation.rs",
        "botserver/src/project/planning/wbs/normalize.rs",
        "botserver/src/project/planning/wbs/parse.rs",
        "botserver/src/project/planning/wbs/refine.rs",
        "botserver/src/project/planning/wbs/structure.rs",
        "botserver/src/project/planning/wbs/templates.rs",
    ] {
        let source = read(rel);
        assert!(!source.contains(".unwrap()"), "{rel} uses unwrap");
        assert!(!source.contains(".expect("), "{rel} uses expect");
        assert!(!source.contains("panic!("), "{rel} uses panic");
        assert!(!source.contains("todo!"), "{rel} uses todo");
        assert!(!source.contains("unimplemented!"), "{rel} uses unimplemented");
        assert!(!source.contains("#[allow"), "{rel} uses #[allow]");
        assert!(
            source.lines().count() <= 450,
            "{rel} exceeds the 450-line limit: {}",
            source.lines().count()
        );
    }
}
