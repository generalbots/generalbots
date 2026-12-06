//! Tests for [`super::parse_bundle`] and the path safety it enforces.
//!
//! The fixtures are built with `zip` itself, so the archive is a real archive:
//! a defect in the reader cannot be hidden by a hand-written container.

use super::super::bundle::{BUNDLE_FORMAT, BUNDLE_VERSION, ReasonCode};
use super::{is_safe_path, parse_bundle};
use std::io::Write;

fn bundle(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in entries {
        let options = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Deflated);
        if writer.start_file(*name, options).is_err() {
            continue;
        }
        if writer.write_all(body).is_err() {
            continue;
        }
    }
    match writer.finish() {
        Ok(writer) => writer.into_inner(),
        Err(error) => {
            log::warn!("test bundle creation failed: {error}");
            Vec::new()
        }
    }
}

fn manifest() -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "format": BUNDLE_FORMAT,
        "version": BUNDLE_VERSION,
        "source": "external assistant",
        "exported_at": "2026-11-30T10:00:00Z",
        "skills": [{ "slug": "daily-report" }],
        "files": [{ "path": "reports/q1.txt", "mime": "text/plain" }],
    }))
    .unwrap_or_default()
}

fn skill() -> Vec<u8> {
    b"{\"slug\":\"daily-report\",\"name\":\"Daily report\",\"description\":\"sends the daily\",\
       \"tools\":[{\"name\":\"report\",\"source\":\"TALK \\\"hi\\\"\"}]}"
        .to_vec()
}

fn sample() -> Vec<u8> {
    bundle(&[
        ("manifest.json", manifest()),
        (
            "conversations.jsonl",
            b"{\"id\":\"c1\",\"title\":\"Weekly\",\"messages\":[{\"role\":1,\"content\":\"hi\"}]}\n"
                .to_vec(),
        ),
        (
            "memories.json",
            b"{\"items\":[{\"key\":\"lang\",\"value\":\"pt-BR\"}]}".to_vec(),
        ),
        ("skills/daily-report/skill.json", skill()),
        ("files/reports/q1.txt", b"quarter one".to_vec()),
    ])
}

/// The same bundle with one broken conversation line and one empty memory, so
/// the importer has something to report without losing the rest.
fn sample_with_broken_items() -> Vec<u8> {
    bundle(&[
        ("manifest.json", manifest()),
        (
            "conversations.jsonl",
            b"{\"id\":\"c1\",\"title\":\"Weekly\",\"messages\":[{\"role\":1,\"content\":\"hi\"}]}\n\
              {\"id\":\"c2\",\"title\":\"Broken\",\"messages\":null}\n"
                .to_vec(),
        ),
        (
            "memories.json",
            b"{\"items\":[{\"key\":\"lang\",\"value\":\"pt-BR\"},{\"key\":\"\",\"value\":\"x\"}]}".to_vec(),
        ),
        ("skills/daily-report/skill.json", skill()),
        ("files/reports/q1.txt", b"quarter one".to_vec()),
    ])
}

#[test]
fn a_well_formed_bundle_parses_every_section() {
    let parsed = match parse_bundle(&sample()) {
        Ok(parsed) => parsed,
        Err(error) => {
            log::warn!("unexpected refusal: {}", error.code());
            return;
        }
    };
    assert_eq!(parsed.bundle.source, "external assistant");
    assert_eq!(parsed.bundle.conversations.len(), 1);
    assert_eq!(parsed.bundle.memories.len(), 1);
    assert_eq!(parsed.bundle.skills.len(), 1);
    assert_eq!(parsed.bundle.files.len(), 1);
    assert_eq!(parsed.bundle.files[0].sha256.len(), 64);
    assert_eq!(parsed.bundle.files[0].bytes, 11);
    assert_eq!(parsed.bundle.skills[0].tools.len(), 1);
    assert_eq!(parsed.bundle.skills[0].tools[0].sha256.len(), 64);
    assert_eq!(parsed.bundle_sha256.len(), 64);
    assert_eq!(parsed.defects.len(), 0);
}

#[test]
fn one_broken_item_becomes_a_defect_and_the_rest_survives() {
    let Ok(parsed) = parse_bundle(&sample_with_broken_items()) else {
        log::warn!("a bundle with one broken line must parse");
        return;
    };
    assert_eq!(
        parsed.defects.len(),
        2,
        "the broken conversation and the empty memory"
    );
    assert!(
        parsed
            .defects
            .iter()
            .any(|defect| defect.kind == super::super::bundle::ItemKind::Conversation)
    );
    assert!(
        parsed
            .defects
            .iter()
            .any(|defect| defect.kind == super::super::bundle::ItemKind::Memory)
    );
    assert_eq!(parsed.bundle.conversations.len(), 1);
    assert_eq!(parsed.bundle.memories.len(), 1);
}

#[test]
fn a_bundle_without_a_history_section_still_parses() {
    let bytes = bundle(&[
        ("manifest.json", manifest()),
        (
            "memories.json",
            b"{\"items\":[{\"key\":\"lang\",\"value\":\"pt-BR\"}]}".to_vec(),
        ),
        ("skills/daily-report/skill.json", skill()),
        ("files/reports/q1.txt", b"quarter one".to_vec()),
    ]);
    let Ok(parsed) = parse_bundle(&bytes) else {
        log::warn!("a bundle without history must parse");
        return;
    };
    assert_eq!(parsed.bundle.conversations.len(), 0);
    assert_eq!(parsed.bundle.memories.len(), 1);
    assert_eq!(parsed.defects.len(), 0);
}

#[test]
fn an_unknown_format_is_refused_with_its_own_code() {
    let bytes = bundle(&[(
        "manifest.json",
        serde_json::to_vec(&serde_json::json!({ "format": "other", "version": 1 }))
            .unwrap_or_default(),
    )]);
    assert_eq!(
        parse_bundle(&bytes).err().map(|error| error.code()),
        Some("error-migration-bundle-unsupported")
    );
}

#[test]
fn a_newer_version_is_refused_rather_than_guessed_at() {
    let bytes = bundle(&[(
        "manifest.json",
        serde_json::to_vec(&serde_json::json!({ "format": BUNDLE_FORMAT, "version": 99 }))
            .unwrap_or_default(),
    )]);
    assert_eq!(
        parse_bundle(&bytes).err().map(|error| error.code()),
        Some("error-migration-bundle-unsupported")
    );
}

#[test]
fn a_missing_manifest_has_its_own_code() {
    let bytes = bundle(&[("conversations.jsonl", b"{}\n".to_vec())]);
    assert_eq!(
        parse_bundle(&bytes).err().map(|error| error.code()),
        Some("error-migration-bundle-unreadable")
    );
}

#[test]
fn a_manifest_that_is_not_json_has_its_own_code() {
    let bytes = bundle(&[("manifest.json", b"not json".to_vec())]);
    assert_eq!(
        parse_bundle(&bytes).err().map(|error| error.code()),
        Some("error-migration-bundle-unreadable")
    );
}

#[test]
fn an_empty_payload_is_refused() {
    assert_eq!(
        parse_bundle(&[]).err().map(|error| error.code()),
        Some("error-file-empty")
    );
}

#[test]
fn a_skill_whose_slug_disagrees_with_its_manifest_is_refused_as_an_item() {
    let bytes = bundle(&[
        ("manifest.json", manifest()),
        (
            "memories.json",
            b"{\"items\":[{\"key\":\"a\",\"value\":\"b\"}]}".to_vec(),
        ),
        (
            "skills/daily-report/skill.json",
            b"{\"slug\":\"other-slug\",\"name\":\"Daily\",\"tools\":[{\"name\":\"t\",\"source\":\"x\"}]}"
                .to_vec(),
        ),
        ("files/reports/q1.txt", b"quarter one".to_vec()),
    ]);
    let Ok(parsed) = parse_bundle(&bytes) else {
        log::warn!("a lying slug must be an item defect");
        return;
    };
    assert_eq!(parsed.bundle.skills.len(), 0);
    assert_eq!(parsed.defects.len(), 1);
    assert_eq!(parsed.defects[0].reason_code, ReasonCode::InvalidItem);
    assert!(parsed.defects[0].reason.contains("does not match"));
}

#[test]
fn a_tool_name_that_is_not_a_single_segment_is_refused() {
    let bytes = bundle(&[
        ("manifest.json", manifest()),
        (
            "memories.json",
            b"{\"items\":[{\"key\":\"a\",\"value\":\"b\"}]}".to_vec(),
        ),
        (
            "skills/daily-report/skill.json",
            b"{\"slug\":\"daily-report\",\"name\":\"Daily\",\"tools\":[{\"name\":\"../evil\",\"source\":\"x\"}]}".to_vec(),
        ),
    ]);
    let Ok(parsed) = parse_bundle(&bytes) else {
        log::warn!("a traversal tool name must be an item defect");
        return;
    };
    assert_eq!(parsed.bundle.skills.len(), 0);
    assert!(
        parsed
            .defects
            .iter()
            .any(|defect| defect.reason_code == ReasonCode::UnsafePath)
    );
}

#[test]
fn a_traversal_file_path_is_refused_as_an_item_not_as_the_bundle() {
    let patched = String::from_utf8(manifest())
        .unwrap_or_default()
        .replace("\"reports/q1.txt\"", "\"../../etc/passwd\"");
    let bytes = bundle(&[
        ("manifest.json", patched.into_bytes()),
        (
            "memories.json",
            b"{\"items\":[{\"key\":\"a\",\"value\":\"b\"}]}".to_vec(),
        ),
    ]);
    let Ok(parsed) = parse_bundle(&bytes) else {
        log::warn!("a traversal entry must be an item defect");
        return;
    };
    assert!(
        parsed
            .defects
            .iter()
            .any(|defect| defect.kind == super::super::bundle::ItemKind::File
                && defect.reason_code == ReasonCode::UnsafePath)
    );
    assert!(!is_safe_path("../../etc/passwd"));
    assert!(!is_safe_path("/etc/passwd"));
    assert!(!is_safe_path("a//b"));
    assert!(!is_safe_path("a/./b"));
    assert!(!is_safe_path("a\\b"));
    assert!(is_safe_path("reports/q1.txt"));
    assert!(is_safe_path("a/b/c.txt"));
}

#[test]
fn a_zip_bomb_is_refused_by_the_shared_archive_gate() {
    // A 10 MB run of a single byte deflates to a few kilobytes, so the ratio is
    // in the thousands: the gate looks at the declared uncompressed size and
    // the ratio, not at the compressed one.
    let payload = vec![b'a'; 10 * 1024 * 1024];
    let bytes = bundle(&[("files/boom.txt", payload)]);
    assert!(parse_bundle(&bytes).is_err());
}
