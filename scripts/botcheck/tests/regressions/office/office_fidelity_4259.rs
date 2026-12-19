//! Offline Rust regression checks for #4259: PPTX slide identity, duplicate
//! text ambiguity, and deletion of only slide-owned package parts.
//!
//! These checks read the shipped Rust sources so they stay runnable without a
//! build of the server, a package fixture, or a live browser.

use std::fs;
use std::path::PathBuf;

fn source(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn has(text: &str, needle: &str, reason: &str) {
    assert!(text.contains(needle), "{reason}: expected `{needle}`");
}

fn lacks(text: &str, needle: &str, reason: &str) {
    assert!(!text.contains(needle), "{reason}: found `{needle}`");
}

#[test]
fn stable_slide_identity_survives_import_model_and_alignment() {
    let order = source("botserver/crates/botslides/src/pptx/order.rs");
    has(&order, "pub fn slide_key(", "stable key builder exists");
    has(&order, "format!(\"pptx:{}:{}\"", "key includes persistent id and resolved part");
    has(&order, "format!(\"pptx:part:{}\"", "manifest-less packages keep a part fallback");

    let import = source("botserver/crates/botslides/src/pptx/import.rs");
    has(&import, "slide_ref.key()", "import gives every slide its stable source key");
    let preserving = source("botserver/crates/botslides/src/ooxml/mod.rs");
    has(&preserving, "source_id: slide_ref.key(),", "preserve scan resolves the same key");
    let source_types = source("botserver/crates/botslides/src/pptx/source.rs");
    has(&source_types, "source_id: slide.source_id.clone(),", "source slide carries identity");
    let model = source("botserver/crates/botslides/src/pptx/model.rs");
    has(&model, "source_id: Some(slide.id.clone()),", "editor model carries identity through JSON");

    let alignment = source("botserver/crates/botslides/src/pptx/alignment.rs");
    let stable = alignment
        .find("source_by_id.get(id)")
        .expect("alignment matches stable source ids");
    let fingerprint = alignment
        .find("source_signatures")
        .expect("alignment falls back to unique fingerprints");
    assert!(
        stable < fingerprint,
        "stable identity must be matched before text or fingerprints"
    );
    has(&alignment, "claimed_ids.insert(id)", "duplicate model ids are detected");
    has(&alignment, "alignment.ambiguous = true;", "ambiguous ownership is reported");
    has(
        &alignment,
        "source_count > 0 && (source_count > 1 || model_count > 1)",
        "duplicate text on both sides is ambiguous",
    );
    lacks(
        &alignment,
        "if !text.is_empty()",
        "picture-only slides with empty text must still count as duplicates",
    );

    let fingerprint_source = source("botserver/crates/botslides/src/pptx/fingerprint.rs");
    has(
        &fingerprint_source,
        "pub(super) fn source_signature",
        "source fingerprint exists",
    );
    has(
        &fingerprint_source,
        "pub(super) fn model_signature",
        "model fingerprint exists",
    );
    has(
        &fingerprint_source,
        "shape.format.baseline()",
        "source shape formatting is normalized to the model vocabulary",
    );

    let preserve = source("botserver/crates/botslides/src/pptx/preserve.rs");
    let ambiguity_check = preserve
        .find("if alignment.is_ambiguous()")
        .expect("preserve refuses an ambiguous map");
    let destructive = preserve
        .find("build_changes")
        .expect("structural planning exists");
    assert!(
        ambiguity_check < destructive,
        "ambiguity must be refused before planning slide surgery"
    );
    has(
        &preserve,
        "PptxPatchWarning::SlideIdentityAmbiguous",
        "refusal uses the typed identity warning",
    );
    let warnings = source("botserver/crates/botslides/src/types/patch_report.rs");
    has(&warnings, "\"slide_identity_ambiguous\"", "stable machine warning code");
    has(&warnings, "\"slide_delete_blocked\"", "unsafe delete refusal has a machine code");
}

#[test]
fn ambiguity_refuses_deletes_and_validation_state_keeps_the_slide_key() {
    let alignment = source("botserver/crates/botslides/src/pptx/alignment.rs");
    has(
        &alignment,
        "// Duplicate visible text cannot prove ownership",
        "the duplicate-text rule is documented in the matcher",
    );
    let preserve = source("botserver/crates/botslides/src/pptx/preserve.rs");
    has(
        &preserve,
        "PptxPatchWarning::SlideDeleteBlocked",
        "unsafe slide surgery refuses instead of regenerating",
    );
    has(
        &preserve,
        "return Ok(refused_from(report));",
        "ambiguous alignment refuses without writing the package",
    );
    let sidebars = source("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
    has(
        &sidebars,
        "data-slide-key=\"{slide_key}\"",
        "the rendered editor canvas exposes the stable slide key",
    );
    has(
        &sidebars,
        "let slide_key = slide",
        "thumbnail refresh keeps the slide key",
    );
    let bridge = source("botserver/crates/botslides/src/ui_fragments/get_bridge.rs");
    has(&bridge, "data-thumb-key=\"{key}\"", "the thumbnail rail exposes the slide key");
    has(
        &bridge,
        "slide.id.clone()",
        "the rail key comes from the persisted slide id",
    );
}

#[test]
fn delete_removes_only_parts_owned_by_the_deleted_slide() {
    let modules = source("botserver/crates/botslides/src/pptx/mod.rs");
    has(&modules, "mod surgery_cleanup;", "owned-part cleanup is part of the PPTX module");
    has(&modules, "mod fingerprint;", "content fingerprint module is wired");

    let surgery = source("botserver/crates/botslides/src/pptx/surgery.rs");
    has(
        &surgery,
        "owned_slide_parts(original, &removed_slides, &removed_rids)?",
        "surgery computes the deleted slide's owned parts",
    );
    has(
        &surgery,
        "prune_custom_shows(&rebuilt_presentation, &removed_rids)?",
        "custom-show references to a deleted slide are pruned",
    );
    has(
        &surgery,
        "rebuilt_types = remove_content_type(&rebuilt_types, part);",
        "every dropped owned part loses its content-type override",
    );
    has(
        &surgery,
        "edits.remove(part);",
        "every dropped owned part is removed from the package",
    );
    lacks(
        &surgery,
        "slide_notes_part",
        "deletion no longer assumes the notes part is the only owned dependency",
    );

    let cleanup = source("botserver/crates/botslides/src/pptx/surgery_cleanup.rs");
    for needle in [
        "pub(super) fn owned_slide_parts(",
        "\"slideLayout\"",
        "\"slideMaster\"",
        "\"theme\"",
        "\"notesMaster\"",
        "\"slide\"",
        "let mut needed: HashSet<String> = HashSet::new();",
        "if closure.contains(owner) || removed_slide_set.contains(owner.as_str()) {",
        "still referenced by {owner} relationship",
        "if names.contains(&rels) && !dropped.contains(&rels) {",
    ] {
        has(&cleanup, needle, "owned cleanup contract");
    }
    let dropped_filter = cleanup
        .find(".filter(|part| !needed.contains(*part))")
        .expect("shared dependencies are kept");
    let reference_guard = cleanup
        .find("still referenced by {owner} relationship")
        .expect("surviving references are refused");
    assert!(
        dropped_filter < reference_guard,
        "shared ownership is resolved before the dangling-reference refusal"
    );

    let parts = source("botserver/crates/botslides/src/pptx/surgery_parts.rs");
    has(&parts, "pub fn prune_custom_shows(", "custom-show pruning exists");
    has(&parts, "removed_rids.contains(rid.trim())", "pruning matches removed relationship ids");

    let notes = source("botserver/crates/botslides/src/pptx/notes_create.rs");
    has(
        &notes,
        "Target=\\\"../slides/{}\\\"",
        "a created notes page keeps its backlink to the slide part",
    );
    has(
        &notes,
        "NOTES_SLIDE_REL",
        "a created notes page is linked from its slide",
    );
}
