//! Regression coverage for #4260: slide-scoped shape/timing index,
//! preservation of animation targets/grouped ids during ordinary edits,
//! refusal of destructive dependency changes, and rejection of retargeted
//! effects by the fidelity certifier even when counts are unchanged.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{unique_temp_dir, zip_stored, ZipBuildEntry};

const BIN: &str = env!("CARGO_BIN_EXE_office-fidelity");

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|error| {
        panic!("cannot read {path}: {error}")
    })
}

fn has(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn lacks(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: found `{needle}`");
}

#[test]
fn slide_timing_scan_indexes_ids_groups_builds_connectors_triggers_and_transitions() {
    let timing = read("botserver/crates/botslides/src/ooxml/timing.rs");
    let model = read("botserver/crates/botslides/src/ooxml/timing_model.rs");
    let index = read("botserver/crates/botslides/src/ooxml/timing_index.rs");

    for contract in [
        "pub shape_index: BTreeMap<u32, ShapeIndexEntry>",
        "pub parent_groups: Vec<u32>",
        "pub content_signature: String",
        "pub stacking_order: usize",
        "pub effect_targets: Vec<EffectTarget>",
        "pub paragraph_ranges: BTreeMap<u32, Vec<(u32, u32)>>",
        "pub build_order: Vec<BuildEntry>",
        "pub connectors: Vec<ConnectorLink>",
        "pub triggers: Vec<TriggerInfo>",
        "pub timing_nodes: BTreeSet<u32>",
        "pub timing_node_targets: BTreeMap<u32, BTreeSet<u32>>",
        "pub timing_node_refs: BTreeMap<u32, BTreeSet<u32>>",
        "pub transitions: Vec<TransitionInfo>",
        "pub duration_ms: Option<u64>",
    ] {
        has(&model, contract, "timing dependency model");
    }
    for contract in [
        "pub(crate) fn build_shape_index(",
        "owning_shape(document, index)",
        "first_cnvpr_id(document, parent_index)",
        "\"cNvPr\"",
    ] {
        has(&index, contract, "per-slide nonvisual shape index");
    }
    for contract in [
        "\"cTn\" => scan_timing_node",
        "\"spTgt\" => scan_shape_target",
        "\"bldP\" | \"bldGraphic\" | \"bldDgm\" | \"bldChart\" | \"bldOleChart\"",
        "\"stCxn\" | \"endCxn\" => scan_connector",
        "\"cond\" => scan_condition",
        "\"tn\" =>",
        "\"transition\" => scan_transition",
        "\"pRg\"",
        "paragraph_edit_forbidden",
        "referenced_shape_ids",
        "highest_shape_id",
    ] {
        has(&timing, contract, "timing dependency scan");
    }
    let ooxml = read("botserver/crates/botslides/src/ooxml/mod.rs");
    has(&ooxml, "timing: timing::scan_timing(&xml),", "scan is run per slide part");
}

#[test]
fn ordinary_edits_splice_only_and_destructive_dependency_edits_refuse() {
    let planning = read("botserver/crates/botslides/src/pptx/planning.rs");
    let patch = read("botserver/crates/botslides/src/ooxml/patch.rs");
    let structure = [
        read("botserver/crates/botslides/src/ooxml/structure.rs"),
        read("botserver/crates/botslides/src/ooxml/shape_structure.rs"),
    ]
    .join("\n");
    let shape_plan = read("botserver/crates/botslides/src/pptx/shape_plan.rs");
    let preserve = read("botserver/crates/botslides/src/pptx/preserve.rs");

    has(
        &planning,
        "source.timing.dependency_summary(id).referenced",
        "planning refuses removal of dependency targets",
    );
    has(
        &planning,
        "source.timing.paragraph_edit_forbidden(id)",
        "planning refuses splitting an animated paragraph range",
    );
    has(
        &planning,
        "PptxPatchWarning::AnimationDependencyUnsupported",
        "typed dependency refusal",
    );
    has(
        &patch,
        "timing.paragraph_edit_forbidden(id)",
        "patch pass re-checks paragraph range dependency",
    );
    has(
        &structure,
        "timing.dependency_summary(id)",
        "structure pass re-checks removal dependency",
    );
    has(
        &structure,
        "next_shape_id(xml, timing)?",
        "fresh id allocation checks the slide index",
    );
    has(
        &structure,
        "timing.highest_shape_id()",
        "fresh id includes shape/group/timing/connector references",
    );
    has(
        &structure,
        "first_id.checked_add(offset)",
        "fresh ids never wrap onto an existing id",
    );
    has(
        &structure,
        "assign_id(&clone, id)",
        "cloned shape receives its fresh nonvisual id",
    );
    has(
        &shape_plan,
        "fn align_shapes(source: &[Shape], model: &[ModelShape])",
        "shape alignment is not positional-only",
    );
    has(
        &shape_plan,
        "fn shape_match_score(",
        "duplicate labels disambiguate by content/geometry",
    );
    has(
        &shape_plan,
        "anchor: anchor.as_ref().map(|anchor| anchor.index).unwrap_or(usize::MAX)",
        "ungrouped-only anchor falls back to a fresh top-level text box",
    );
    has(
        &shape_plan,
        "!shape.grouped && shape.geometry.is_some()",
        "grouped children are never cloned in group coordinates",
    );
    has(
        &preserve,
        "let Some(edits) = plan_slide(*model_index, source_slide, model_slide, &mut report) else {",
        "planning runs before any package write",
    );
    has(
        &preserve,
        "return Ok(refused_from(report));",
        "refusal writes nothing",
    );
    has(
        &preserve,
        "PreservedPptx::Unchanged(original.to_vec(), report)",
        "untouched package keeps its bytes",
    );
    has(
        &preserve,
        "update_pptx_parts_and_structure(original, &patches, &structures)?",
        "edits are byte splices into original slide parts",
    );
    lacks(
        &patch,
        "serialize",
        "slide patch must not re-serialize untouched timing/extension XML",
    );
}

fn pptx_with_effect_target(target: &str) -> Vec<u8> {
    let slide = format!(
        concat!(
            "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" ",
            "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">",
            "<p:cSld><p:spTree>",
            "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>",
            "<p:grpSpPr/>",
            "<p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"Label\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>",
            "<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>",
            "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Alpha</a:t></a:r></a:p></p:txBody></p:sp>",
            "<p:sp><p:nvSpPr><p:cNvPr id=\"6\" name=\"Other\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>",
            "<p:spPr><a:xfrm><a:off x=\"127000\" y=\"0\"/><a:ext cx=\"127000\" cy=\"127000\"/></a:xfrm></p:spPr>",
            "<p:txBody><a:bodyPr/><a:p><a:r><a:t>Beta</a:t></a:r></a:p></p:txBody></p:sp>",
            "</p:spTree></p:cSld><p:transition spd=\"slow\" advTm=\"5000\"><p:fade/></p:transition>",
            "<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\"><p:childTnLst>",
            "<p:animEffect transition=\"in\" filter=\"fade\"><p:cBhvr><p:cTn id=\"2\" dur=\"500\"/>",
            "<p:tgtEl><p:spTgt spid=\"{target}\"/></p:tgtEl></p:cBhvr></p:animEffect>",
            "</p:childTnLst></p:cTn></p:par></p:tnLst>",
            "<p:bldLst><p:bldP spid=\"{target}\" grpId=\"0\" build=\"p\"/></p:bldLst></p:timing></p:sld>"
        ),
        target = target
    );
    let entries = vec![
        ZipBuildEntry {
            name: "[Content_Types].xml".to_string(),
            data: b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>".to_vec(),
        },
        ZipBuildEntry {
            name: "ppt/slides/slide1.xml".to_string(),
            data: slide.into_bytes(),
        },
    ];
    zip_stored(&entries, 0o644u32 << 16)
}

#[test]
fn retargeted_effect_fails_fidelity_comparison_with_unchanged_counts() {
    let tmp = unique_temp_dir(Path::new("/tmp/opencode"), "slides-4260-").expect("temp dir");
    let original = tmp.join("original");
    let roundtrip = tmp.join("roundtrip");
    fs::create_dir_all(&original).expect("mkdir original");
    fs::create_dir_all(&roundtrip).expect("mkdir roundtrip");
    fs::write(original.join("timing.pptx"), pptx_with_effect_target("5")).expect("write original");
    fs::write(roundtrip.join("timing.pptx"), pptx_with_effect_target("6")).expect("write roundtrip");
    let report_path = tmp.join("report.json");
    let output = Command::new(BIN)
        .args([
            "--original",
            original.to_str().unwrap_or(""),
            "--roundtrip",
            roundtrip.to_str().unwrap_or(""),
            "--threshold",
            "1",
            "--json",
            report_path.to_str().unwrap_or(""),
        ])
        .output()
        .unwrap_or_else(|error| panic!("cannot run {BIN}: {error}"));
    assert!(
        !output.status.success(),
        "retargeting spid 5 -> 6 must not score 1.0: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report = fs::read_to_string(&report_path).expect("report json");
    assert!(report.contains("\"semantic_failures\": 1") || report.contains("\"semantic_failures\":1"),
        "one semantic failure expected: {report}");
    assert!(report.contains("semantic XML changed in ppt/slides/slide1.xml"),
        "timing retarget must be reported as slide XML delta: {report}");
    assert!(report.contains("\"xml_part\""),
        "diagnostic must use the semantic XML delta category: {report}");
}
