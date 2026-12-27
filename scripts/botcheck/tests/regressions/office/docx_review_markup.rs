//! Offline Rust botcheck regression for #4256.
//!
//! DOCX saves must keep tracked revisions and comment ranges attached to the
//! intended text: Final-view import excludes deleted/moved-from ghost text,
//! revision wrappers stay untouched, comment range/reference ids pair
//! semantically (including zero-width anchors), and every comment-related OPC
//! part stays reachable through the document relationships.
#[path = "../../../src/bin/office_support/mod.rs"]
mod support;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{
    sha256_hex, unique_temp_dir, zip_entries, zip_read_entry, zip_stored, ZipBuildEntry,
};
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
    let source = read("botserver/crates/botdocs/src/docx_fidelity/source_parse.rs");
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
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const COMMENTS_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
fn rels(entries: &[(&str, &str, &str)]) -> String {
    let mut body = String::new();
    for (id, kind, target) in entries {
        body.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"/>"#
        ));
    }
    format!(r#"<Relationships xmlns="{REL_NS}">{body}</Relationships>"#)
}
fn package_from(entries: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let built: Vec<ZipBuildEntry> = entries
        .into_iter()
        .map(|(name, data)| ZipBuildEntry { name: name.to_string(), data })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}
fn base_docx(document_xml: &str) -> Vec<u8> {
    package_from(vec![
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#
                .as_bytes()
                .to_vec(),
        ),
        (
            "_rels/.rels",
            rels(&[("rId1", OFFICE_REL, "word/document.xml")]).into_bytes(),
        ),
        ("word/document.xml", document_xml.as_bytes().to_vec()),
    ])
}
fn comment_docx(document_xml: &str) -> Vec<u8> {
    let comments = format!(
        r#"<w:comments xmlns:w="{W_NS}"><w:comment w:id="0" w:author="Synthetic Author" w:date="2026-03-01T00:00:00Z"><w:p><w:r><w:t>Root</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    package_from(vec![
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#
                .as_bytes()
                .to_vec(),
        ),
        (
            "_rels/.rels",
            rels(&[("rId1", OFFICE_REL, "word/document.xml")]).into_bytes(),
        ),
        (
            "word/_rels/document.xml.rels",
            rels(&[("rId1", COMMENTS_REL, "comments.xml")]).into_bytes(),
        ),
        ("word/comments.xml", comments.into_bytes()),
        ("word/document.xml", document_xml.as_bytes().to_vec()),
    ])
}
fn negative_document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}
#[test]
fn negative_review_copies_fail_the_4256_fidelity_comparator() {
    let tmp = unique_temp_dir(Path::new("/tmp"), "vibe1-4256-").expect("temp dir");
    let original = tmp.join("original");
    let roundtrip = tmp.join("roundtrip");
    fs::create_dir_all(&original).expect("mkdir original");
    fs::create_dir_all(&roundtrip).expect("mkdir roundtrip");
    let moved_before = negative_document(concat!(
        r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>same</w:t></w:r><w:commentRangeEnd w:id="0"/>"#,
        r#"<w:r><w:commentReference w:id="0"/></w:r><w:r><w:t xml:space="preserve"> same same</w:t></w:r></w:p>"#
    ));
    let moved_after = negative_document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">same </w:t></w:r>"#,
        r#"<w:commentRangeStart w:id="0"/><w:r><w:t>same</w:t></w:r><w:commentRangeEnd w:id="0"/>"#,
        r#"<w:r><w:commentReference w:id="0"/></w:r><w:r><w:t xml:space="preserve"> same</w:t></w:r></w:p>"#
    ));
    fs::write(
        original.join("comment-moved.docx"),
        comment_docx(&moved_before),
    )
    .expect("write comment original");
    fs::write(
        roundtrip.join("comment-moved.docx"),
        comment_docx(&moved_after),
    )
    .expect("write comment negative");
    let insert_before = negative_document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Clause </w:t></w:r>"#,
        r#"<w:ins w:id="9" w:author="Synthetic Editor" w:date="2026-03-01T00:00:00Z"><w:r><w:t>inserted</w:t></w:r></w:ins>"#,
        r#"<w:r><w:t xml:space="preserve"> tail</w:t></w:r></w:p>"#
    ));
    let insert_after = negative_document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Clause </w:t></w:r>"#,
        r#"<w:r><w:t>inserted</w:t></w:r><w:r><w:t xml:space="preserve"> tail</w:t></w:r></w:p>"#
    ));
    fs::write(
        original.join("insertion-accepted.docx"),
        base_docx(&insert_before),
    )
    .expect("write insertion original");
    fs::write(
        roundtrip.join("insertion-accepted.docx"),
        base_docx(&insert_after),
    )
    .expect("write insertion negative");
    let report_path = tmp.join("report.json");
    let output = Command::new(env!("CARGO_BIN_EXE_office-fidelity"))
        .args([
            "--original",
            original.to_str().expect("original path"),
            "--roundtrip",
            roundtrip.to_str().expect("roundtrip path"),
            "--threshold",
            "1",
            "--json",
            report_path.to_str().expect("report path"),
        ])
        .output()
        .expect("run office-fidelity");
    assert!(
        !output.status.success(),
        "negative review copies must fail comparator: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_str(&fs::read_to_string(&report_path).expect("report"))
        .expect("valid report JSON");
    assert_eq!(report["summary"]["passed"], Value::Bool(false));
    assert_eq!(report["summary"]["semantic_failures"].as_u64(), Some(2));
    let files = report["files"].as_array().expect("files array");
    for name in ["comment-moved.docx", "insertion-accepted.docx"] {
        let entry = files
            .iter()
            .find(|entry| entry["path"] == name)
            .unwrap_or_else(|| panic!("missing report entry for {name}"));
        assert_eq!(entry["semantic_ok"], Value::Bool(false), "{entry}");
        let deltas = entry["deltas"].as_array().expect("deltas array");
        assert!(
            deltas
                .iter()
                .any(|delta| delta["path"] == "word/document.xml"),
            "expected document delta for {name}: {deltas:?}"
        );
    }
}
#[test]
fn synthetic_review_fixtures_and_thread_metadata_are_pinned() {
    let fixture_dir = root().join("botserver/crates/botdocs/tests/fixtures");
    let delins = fs::read(fixture_dir.join("synthetic_delins.docx")).expect("delins fixture");
    let review = fs::read(fixture_dir.join("synthetic_review_markup.docx")).expect("review fixture");
    let artifact_text = fs::read_to_string(fixture_dir.join("review_markup_redacted_diff.json"))
        .expect("redacted diff artifact");
    let artifact: Value = serde_json::from_str(&artifact_text).expect("redacted diff JSON");
    assert_eq!(artifact["redacted"], Value::Bool(true));
    assert_eq!(artifact["contains_document_text"], Value::Bool(false));
    assert_eq!(artifact["contains_author_information"], Value::Bool(false));
    let delins_hash = sha256_hex(&delins);
    let review_hash = sha256_hex(&review);
    assert_eq!(
        artifact["fixtures"]["synthetic_delins.docx"]["sha256"].as_str(),
        Some(delins_hash.as_str())
    );
    assert_eq!(
        artifact["fixtures"]["synthetic_review_markup.docx"]["sha256"].as_str(),
        Some(review_hash.as_str())
    );
    for forbidden in ["Synthetic Reviewer", "Synthetic Editor", "same same", "new term", "old term"] {
        assert!(!artifact_text.contains(forbidden), "redacted artifact leaked {forbidden:?}");
    }
    let entries = zip_entries(&delins).expect("delins zip");
    let doc_entry = entries
        .iter()
        .find(|entry| entry.name == "word/document.xml")
        .expect("document part");
    let doc = String::from_utf8(zip_read_entry(&delins, doc_entry).expect("read document"))
        .expect("utf8 document");
    assert_eq!(doc.matches("<w:ins ").count(), 32);
    assert_eq!(doc.matches("<w:del ").count(), 4);
    assert_eq!(doc.matches("<w:fldChar ").count(), 42);
    assert_eq!(doc.matches("<w:numPr>").count(), 19);
    let paragraphs: Vec<&str> = doc.split("<w:p>").skip(1).collect();
    assert!(paragraphs.get(4).map(|p| p.contains("<w:ins ")).unwrap_or(false));
    assert!(paragraphs
        .get(8)
        .map(|p| p.contains("<w:del ") && p.contains("<w:fldChar "))
        .unwrap_or(false));
    let review_entries = zip_entries(&review).expect("review zip");
    for part in [
        "word/comments.xml",
        "word/commentsExtended.xml",
        "word/commentsIds.xml",
        "word/commentsExtensible.xml",
    ] {
        assert!(
            review_entries.iter().any(|entry| entry.name == part),
            "missing review part {part}"
        );
    }
    let ranges = artifact["review_ranges"].as_array().expect("review ranges");
    assert_eq!(ranges.len(), 3);
    assert_eq!(ranges[0]["comment_id"], "0");
    assert_eq!(
        artifact["fixtures"]["synthetic_review_markup.docx"]["threads"]["resolved"],
        Value::Bool(true)
    );
    assert_eq!(
        artifact["fixtures"]["synthetic_review_markup.docx"]["threads"]["reply_author_count"],
        2
    );
    let views = &artifact["fixtures"]["synthetic_review_markup.docx"]["views"];
    for key in ["final_text_sha256", "original_text_sha256", "all_markup_text_sha256"] {
        assert_eq!(views[key].as_str().map(str::len), Some(64));
    }
    let threads = read("botserver/crates/botdocs/src/docx_fidelity/review_threads.rs");
    for marker in [
        "pub fn comment_threads(",
        "w15:paraIdParent",
        "w16cid:durableId",
        "w16cex:dateUtc",
        "comment thread cycle",
        "commentsExtended done has invalid value",
        "has no commentsIds entry",
    ] {
        contains(&threads, marker, "thread metadata validation marker");
    }
}
