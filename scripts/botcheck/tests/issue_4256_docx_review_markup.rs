//! Offline Rust botcheck regression for #4256.
//!
//! DOCX saves must keep tracked revisions and comment ranges attached to the
//! intended text: Final-view import excludes deleted/moved-from ghost text,
//! revision wrappers stay untouched, comment range/reference ids pair
//! semantically (including zero-width anchors), and every comment-related OPC
//! part stays reachable through the document relationships.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn final_view_import_keeps_insertions_and_excludes_deleted_ghost_text() {
    let storage = read("botserver/crates/botdocs/src/storage_docx.rs");
    contains(
        &storage,
        "fn paragraph_children_inner_html(",
        "recursive paragraph child rendering",
    );
    contains(
        &storage,
        "ParagraphChild::Insert(insert) =>",
        "tracked insertion rendered in Final view",
    );
    contains(
        &storage,
        "ParagraphChild::MoveTo(moved) =>",
        "moved-to content rendered in Final view",
    );
    contains(
        &storage,
        "ParagraphChild::Delete(_) | ParagraphChild::MoveFrom(_) => {}",
        "deleted/moved-from ghost text excluded",
    );

    let omml = read("botserver/crates/botdocs/src/math_omml_scan.rs");
    contains(&omml, "let mut deleted_depth = 0usize;", "deleted revision depth");
    contains(
        &omml,
        "if name == \"w:del\" || name == \"w:moveFrom\" {",
        "deleted revision wrapper tracking",
    );
    contains(
        &omml,
        "if deleted_depth > 0 {",
        "ghost text skipped while computing visible text",
    );

    let runs = read("botserver/crates/botdocs/src/docx_patch/runs.rs");
    contains(&runs, "let mut deleted_depth = 0usize;", "runs deleted depth");
    contains(
        &runs,
        "if name == \"w:ins\" || name == \"w:del\" || name == \"w:moveFrom\" || name == \"w:moveTo\" {",
        "runs track revision wrappers",
    );
    contains(
        &runs,
        "let deleted = name == \"w:del\" || name == \"w:moveFrom\";",
        "runs classify deleted revisions",
    );
    contains(
        &runs,
        "if deleted_depth > 0 {",
        "runs skip deleted revisions",
    );
}

#[test]
fn revision_wrappers_and_deleted_text_stay_untouched() {
    let source = read("botserver/crates/botdocs/src/docx_fidelity/source.rs");
    contains(&source, "let mut deleted_depth = 0usize;", "source deleted depth");
    contains(
        &source,
        "let deleted = name == \"w:del\" || name == \"w:moveFrom\";",
        "deleted revision classification",
    );
    contains(
        &source,
        "markers.push(Marker {",
        "revision boundary markers recorded",
    );
    contains(
        &source,
        "if deleted_depth > 0 {",
        "deleted text excluded from editor display text",
    );

    let validate = read("botserver/crates/botdocs/src/docx_fidelity/validate.rs");
    contains(
        &validate,
        "(\"tracked revision\", &before.revisions, &after.revisions)",
        "raw revision wrapper comparison",
    );
    contains(
        &validate,
        "validate_review_pairing(xml)?;",
        "plain text edits re-check review pairing",
    );
    excludes(
        &validate,
        "if source.has_special_tokens {\n        validate_review_pairing(xml)?;\n        return Ok(());",
        "special tokens must not bypass protection checks",
    );
    contains(
        &validate,
        "start <= changed_start && changed_start <= cursor",
        "insertion on a protected run boundary is refused",
    );
    contains(
        &validate,
        "crate::docx_fidelity::review::validate_comment_range_semantics",
        "comment range offsets checked semantically",
    );

    let format = read("botserver/crates/botdocs/src/docx_fidelity/format.rs");
    contains(
        &format,
        "if changed_start < marker.offset && marker.offset < changed_end {",
        "rich patch refuses edits crossing anchors",
    );
}

#[test]
fn comment_ranges_references_and_comment_parts_are_semantically_checked() {
    let review = read("botserver/crates/botdocs/src/docx_fidelity/review.rs");
    contains(
        &review,
        "pub fn validate_review_pairing(",
        "semantic review pairing entry point",
    );
    contains(&review, "orphan comment range start id", "orphan start diagnostic");
    contains(&review, "orphan comment range end id", "orphan end diagnostic");
    contains(&review, "orphan comment reference id", "orphan reference diagnostic");
    contains(&review, "comment range id {id} has no reference", "missing reference diagnostic");
    contains(
        &review,
        "comment reference id {id} precedes its range end",
        "reference order diagnostic",
    );
    contains(&review, "duplicate {local} id {id}", "duplicate marker diagnostic");
    contains(&review, "zero-width anchor changed width", "zero-width anchor check");
    contains(
        &review,
        "if new_start.paragraph == new_end.paragraph && new_start.offset > new_end.offset {",
        "range offset order check",
    );
    contains(
        &review,
        "pub(crate) fn validate_comment_parts(",
        "comment OPC part validation",
    );
    contains(&review, "word/comments.xml", "comments part check");
    contains(&review, "commentsExtended", "extended comment metadata preserved");
    contains(&review, "commentsIds", "comment id metadata preserved");
    contains(&review, "commentsExtensible", "extensible comment metadata preserved");
    contains(
        &review,
        "targets missing part {resolved}",
        "dangling comment relationship rejected",
    );
    contains(
        &review,
        "document comment ranges have no comments relationship",
        "unlinked comment part rejected",
    );
}

#[test]
fn patch_finish_refuses_detached_review_parts_and_preserves_package() {
    let finish = read("botserver/crates/botdocs/src/docx_patch/finish.rs");
    contains(
        &finish,
        "crate::docx_fidelity::package::validate_review_parts(original, &patched)",
        "finish validates review parts before rewrite",
    );
    contains(
        &finish,
        "refusing DOCX patch with detached review parts",
        "detached review part refusal",
    );

    let package = read("botserver/crates/botdocs/src/docx_fidelity/package.rs");
    contains(
        &package,
        "pub(crate) fn validate_review_parts(",
        "package review-part entry point",
    );
    contains(
        &package,
        "validate_comment_parts(&before_parts, old_doc)",
        "package fidelity checks comment parts before",
    );
    contains(
        &package,
        "validate_comment_parts(&after_parts, new_doc)",
        "package fidelity checks comment parts after",
    );
    contains(
        &package,
        "(Some(_), Some(_)) => errors.push(format!(\"part modified: {name}\")),",
        "unknown extension parts cannot drift",
    );
}
