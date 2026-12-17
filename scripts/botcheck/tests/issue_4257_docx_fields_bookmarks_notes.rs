//! Offline source contracts for #4257: DOCX field instructions, bookmarks,
//! hyperlink anchors and footnote/endnote links survive body edits.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("DOCX fidelity source file")
}

#[test]
fn field_snapshots_separate_instructions_results_switches_and_locks() {
    let fields = read("botserver/crates/botdocs/src/docx_fidelity/fields.rs");
    for marker in [
        "pub struct FieldStructure",
        "pub struct FieldSnapshot",
        "pub instruction: String",
        "pub instruction_runs: Vec<String>",
        "pub result_text: String",
        "pub switches: Vec<String>",
        "pub locked: bool",
        "pub dirty: bool",
        "pub has_separate: bool",
        "pub nesting_depth: usize",
        "pub fn snapshot_fields",
        "\"w:fldChar\"",
        "\"w:fldSimple\"",
        "\"w:instrText\"",
        "\"w:delInstrText\"",
        "\"begin\"",
        "\"separate\"",
        "\"end\"",
        "w:fldLock",
        "field result text appears before the separator",
        "field separator without a matching begin",
        "unclosed complex field",
    ] {
        assert!(fields.contains(marker), "field contract missing: {marker}");
    }
}

#[test]
fn bookmark_snapshots_pair_both_ends_and_record_exact_spans() {
    let anchors = read("botserver/crates/botdocs/src/docx_fidelity/anchors.rs");
    for marker in [
        "pub struct StoryLocation",
        "pub struct BookmarkSnapshot",
        "pub struct BookmarkOwnership",
        "pub span_text: String",
        "pub start_paragraph: Option<usize>",
        "pub end_paragraph: Option<usize>",
        "pub fn snapshot_bookmarks",
        "bookmark start without an id",
        "duplicate bookmark start id",
        "bookmark end id {id} has no start",
        "bookmark start id {id} has no end",
        "bookmark start appears after its end",
    ] {
        assert!(anchors.contains(marker), "bookmark contract missing: {marker}");
    }
}

#[test]
fn protected_runs_keep_field_and_hidden_boundaries() {
    let anchors = read("botserver/crates/botdocs/src/docx_fidelity/anchors.rs");
    let fields = read("botserver/crates/botdocs/src/docx_fidelity/fields.rs");
    let source = read("botserver/crates/botdocs/src/docx_fidelity/source.rs");
    let runs = read("botserver/crates/botdocs/src/docx_patch/runs.rs");
    let format = read("botserver/crates/botdocs/src/docx_fidelity/format.rs");
    for marker in [
        "pub(crate) fn protected_runs",
        "w:instrText",
        "w:delInstrText",
        "w:fldSimple",
        "parse_rpr_properties",
    ] {
        assert!(anchors.contains(marker), "protected-run contract missing: {marker}");
    }
    for marker in ["w:vanish", "w:webHidden", "parse_rpr_properties"] {
        assert!(fields.contains(marker), "hidden-run contract missing: {marker}");
    }
    for marker in ["pub hidden: bool", "parse_rpr_properties"] {
        assert!(source.contains(marker), "source hidden-run contract missing: {marker}");
    }
    for marker in [
        "writeable: bool",
        "complex_field_depth_before",
        "toggle_on",
        "w:instrText",
        "w:delInstrText",
        "w:fldChar",
        "w:fldSimple",
        "w:vanish",
        "writeable run",
    ] {
        assert!(runs.contains(marker), "run patcher contract missing: {marker}");
    }
    for marker in ["enclosing_run_bounds", "BeforeMarker", "AfterMarker"] {
        assert!(format.contains(marker), "marker insertion contract missing: {marker}");
    }
}

#[test]
fn note_links_resolve_owning_parts_and_distinguish_separators() {
    let notes = read("botserver/crates/botdocs/src/docx_fidelity/notes.rs");
    let package = read("botserver/crates/botdocs/src/docx_fidelity/package.rs");
    for marker in [
        "pub enum NoteKind",
        "Footnote",
        "Endnote",
        "pub struct NoteReference",
        "pub struct NoteLink",
        "pub struct NotePartSnapshot",
        "pub real_ids: Vec<String>",
        "pub separator_ids: Vec<String>",
        "pub continuation_separator_ids: Vec<String>",
        "pub fn parse_note_part",
        "pub fn note_references_in_part",
        "pub fn resolve_note_links",
        "pub fn validate_note_parts",
        "footnoteReference",
        "endnoteReference",
        "has no real note",
        "targets a separator note",
        "continuationSeparator",
    ] {
        assert!(notes.contains(marker), "note contract missing: {marker}");
    }
    assert!(
        package.contains("validate_note_parts"),
        "package validation must check note targets and separators"
    );
}

#[test]
fn structural_fingerprint_locks_instructions_bookmarks_hyperlinks_and_notes() {
    let fingerprint = read("botserver/crates/botdocs/src/docx_fidelity/fingerprint.rs");
    let validate = read("botserver/crates/botdocs/src/docx_fidelity/validate.rs");
    for marker in [
        "pub field_structures: Vec<FieldStructure>",
        "pub field_instructions: Vec<String>",
        "pub simple_fields: Vec<String>",
        "pub bookmarks: Vec<BookmarkOwnership>",
        "pub hyperlink_anchors: Vec<String>",
        "pub note_references: Vec<String>",
        "pub protected_runs: Vec<String>",
        "&[\"instrText\", \"delInstrText\"]",
        "&[\"fldSimple\"]",
        "&[\"fldChar\"]",
        "&[\"bookmarkStart\", \"bookmarkEnd\"]",
        "&[\"footnoteReference\", \"endnoteReference\"]",
    ] {
        assert!(fingerprint.contains(marker), "fingerprint contract missing: {marker}");
    }
    for marker in [
        "field structure changed across body patch",
        "bookmark ownership changed across body patch",
        "\"field instruction\"",
        "\"simple field\"",
        "\"note reference\"",
        "\"hyperlink anchor\"",
        "\"protected field/hidden run\"",
        "changed across body patch",
        "edit crosses {} anchor",
        "insertion touches a tracked revision or field result",
        "validate_field_structure",
        "crate::docx_fidelity::review::validate_review_pairing",
    ] {
        assert!(validate.contains(marker), "validation contract missing: {marker}");
    }
}

#[test]
fn ooxml_loader_and_patcher_keep_story_coordinates_and_editor_boundaries() {
    let ooxml = read("botserver/crates/botdocs/src/ooxml.rs");
    for marker in [
        "pub fn main_document_xml",
        "pub fn load_docx_preserving",
        "scan_paragraphs",
        "own_content",
    ] {
        assert!(ooxml.contains(marker), "OOXML loader contract missing: {marker}");
    }
    let storage = read("botserver/crates/botdocs/src/storage_core.rs");
    for marker in ["pub fn html_to_paragraphs", "pub async fn load_docx_from_bytes"] {
        assert!(storage.contains(marker), "storage contract missing: {marker}");
    }
    let patch = read("botserver/crates/botdocs/src/docx_patch/mod.rs");
    for marker in [
        "validate_document_preservation",
        "validate_text_edit_allowed",
        "patch_rich_paragraph",
    ] {
        assert!(patch.contains(marker), "patch contract missing: {marker}");
    }
    let fidelity = read("botserver/crates/botdocs/src/docx_fidelity/mod.rs");
    for marker in [
        "pub mod fields",
        "pub mod anchors",
        "pub mod notes",
        "snapshot_fields",
        "snapshot_bookmarks",
        "validate_note_parts",
    ] {
        assert!(fidelity.contains(marker), "fidelity export missing: {marker}");
    }
}
