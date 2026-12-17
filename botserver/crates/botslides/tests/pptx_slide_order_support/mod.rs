//! Shared offline packaging helpers for the #4250 slide-order regressions.

use std::io::{Cursor, Read, Write};

use botslides::ooxml::load_pptx_preserving;
use botslides::pptx::{
    load_pptx, model_slides, preserve_pptx, PreservedPptx, SourceTexts,
};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .concat()
}

pub fn read_parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("open zip package");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("zip entry");
        let name = match file.name() {
            Ok(name) => name.to_string(),
            Err(error) => panic!("zip entry name: {error}"),
        };
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read zip entry");
        entries.push((name, content));
    }
    entries
}

pub fn write_parts(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(name.as_str(), options).expect("start zip entry");
            zip.write_all(content).expect("write zip entry");
        }
        zip.finish().expect("finish zip package");
    }
    cursor.into_inner()
}

pub fn rewrite_parts(
    bytes: &[u8],
    change: impl FnOnce(&mut Vec<(String, Vec<u8>)>),
) -> Vec<u8> {
    let mut entries = read_parts(bytes);
    change(&mut entries);
    write_parts(&entries)
}

pub fn replace_part(
    bytes: &[u8],
    name: &str,
    mut transform: impl FnMut(&str) -> String,
) -> Vec<u8> {
    let mut found = false;
    let out = rewrite_parts(bytes, |entries| {
        for (entry_name, content) in entries.iter_mut() {
            if entry_name.as_str() != name {
                continue;
            }
            let text = String::from_utf8_lossy(content.as_slice()).into_owned();
            *content = transform(&text).into_bytes();
            found = true;
        }
    });
    assert!(found, "package has no part {name}");
    out
}

pub fn remove_part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut removed = false;
    let out = rewrite_parts(bytes, |entries| {
        let before = entries.len();
        entries.retain(|(entry_name, _)| entry_name.as_str() != name);
        removed = before != entries.len();
    });
    assert!(removed, "package has no part {name}");
    out
}

pub fn part_bytes(bytes: &[u8], name: &str) -> Vec<u8> {
    read_parts(bytes)
        .into_iter()
        .find(|(entry_name, _)| entry_name.as_str() == name)
        .map(|(_, content)| content)
        .unwrap_or_else(|| panic!("package has no part {name}"))
}

pub fn part_text(bytes: &[u8], name: &str) -> String {
    let raw = part_bytes(bytes, name);
    String::from_utf8_lossy(&raw).into_owned()
}

pub fn changed_parts(before: &[u8], after: &[u8]) -> Vec<String> {
    let before = read_parts(before);
    let after = read_parts(after);
    let mut changed = Vec::new();
    for (name, content) in &before {
        let still_same = after
            .iter()
            .find(|(entry_name, _)| entry_name.as_str() == name.as_str())
            .is_some_and(|(_, next)| next == content);
        if !still_same {
            changed.push(name.clone());
        }
    }
    for (name, _) in &after {
        if !before
            .iter()
            .any(|(entry_name, _)| entry_name.as_str() == name.as_str())
        {
            changed.push(name.clone());
        }
    }
    changed.sort();
    changed
}

pub fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn lf_after_sld_id(bytes: &[u8]) -> Vec<u8> {
    replace_part(bytes, "ppt/presentation.xml", |xml| {
        assert!(xml.contains("<p:sldId "), "manifest has p:sldId elements");
        xml.replacen("<p:sldId ", "<p:sldId\n", 1)
    })
}

fn tabs_in_tags(bytes: &[u8]) -> Vec<u8> {
    replace_part(bytes, "ppt/presentation.xml", |xml| {
        xml.replace("<p:sldId ", "<p:sldId\t")
            .replace(" r:id=", "\n\tr:id\t=")
    })
}

fn single_quoted_attributes(bytes: &[u8]) -> Vec<u8> {
    let bytes = replace_part(bytes, "ppt/presentation.xml", |xml| xml.replace('"', "'"));
    replace_part(&bytes, "ppt/_rels/presentation.xml.rels", |xml| {
        xml.replace('"', "'")
    })
}

fn namespace_aliases(bytes: &[u8]) -> Vec<u8> {
    let bytes = replace_part(bytes, "ppt/presentation.xml", |xml| {
        xml.replace("xmlns:p=\"", "xmlns:pml=\"")
            .replace("xmlns:r=\"", "xmlns:rel=\"")
            .replace("<p:", "<pml:")
            .replace("</p:", "</pml:")
            .replace("r:id", "rel:id")
    });
    replace_part(&bytes, "ppt/_rels/presentation.xml.rels", |xml| {
        xml.replace(
            "<Relationships xmlns=\"",
            "<relns:Relationships xmlns:relns=\"",
        )
        .replace("<Relationship ", "<relns:Relationship ")
        .replace("</Relationships>", "</relns:Relationships>")
    })
}

fn multiline_relationships(bytes: &[u8]) -> Vec<u8> {
    replace_part(bytes, "ppt/_rels/presentation.xml.rels", |xml| {
        xml.replace("<Relationship ", "<Relationship\n\t")
            .replace("<relns:Relationship ", "<relns:Relationship\n\t")
            .replace(" Id=", "\n\tId=")
            .replace(" Type=", "\n\tType=")
            .replace(" Target=", "\n\tTarget=")
    })
}

/// Legal OOXML equivalent manifest variants required by #4250.
pub fn manifest_variants(original: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let combined = multiline_relationships(&single_quoted_attributes(&namespace_aliases(
        &tabs_in_tags(original),
    )));
    vec![
        ("baseline", original.to_vec()),
        ("lf_after_sld_id", lf_after_sld_id(original)),
        ("tabs_in_tags", tabs_in_tags(original)),
        ("single_quoted_attributes", single_quoted_attributes(original)),
        ("namespace_aliases", namespace_aliases(original)),
        ("multiline_relationships", multiline_relationships(original)),
        ("combined_manifest_variant", combined),
    ]
}

/// Full runtime open, no-edit save, edit, save, cold reopen and second save.
pub fn exercise_open_edit_save(
    label: &str,
    variant: &[u8],
    expected_ids: &[String],
    expected_parts: &[String],
    baseline_hashes: &[u64],
    edit_index: usize,
    old_token: &str,
    new_token: &str,
) {
    let source = SourceTexts::of(
        &load_pptx_preserving(variant).unwrap_or_else(|error| panic!("{label}: open: {error}")),
    );
    assert_eq!(source.slides.len(), expected_ids.len(), "{label}: slide count");
    let ids: Vec<&str> = source.slides.iter().map(|slide| slide.source_id.as_str()).collect();
    assert_eq!(
        ids,
        expected_ids.iter().map(String::as_str).collect::<Vec<_>>(),
        "{label}: persistent slide ids"
    );
    let parts: Vec<&str> = source.slides.iter().map(|slide| slide.part.as_str()).collect();
    assert_eq!(
        parts,
        expected_parts.iter().map(String::as_str).collect::<Vec<_>>(),
        "{label}: slide target parts"
    );
    let hashes: Vec<u64> = expected_parts
        .iter()
        .map(|part| hash_bytes(&part_bytes(variant, part)))
        .collect();
    assert_eq!(hashes.as_slice(), baseline_hashes, "{label}: slide content hashes");

    let imported = load_pptx(variant).unwrap_or_else(|error| panic!("{label}: import: {error}"));
    let imported_ids: Vec<&str> = imported.slides.iter().map(|slide| slide.id.as_str()).collect();
    assert_eq!(
        imported_ids,
        expected_ids.iter().map(String::as_str).collect::<Vec<_>>(),
        "{label}: imported editor identities"
    );
    let model = model_slides(&imported);
    match preserve_pptx(variant, &source, &model).unwrap_or_else(|error| panic!("{label}: no-edit: {error}")) {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes.as_slice(), variant, "{label}: no-edit save returns source bytes");
            assert!(report.warnings.is_empty(), "{label}: no-edit warnings {:?}", report.warnings);
        }
        other => panic!("{label}: untouched open must save unchanged, got {other:?}"),
    }

    let mut edited = model.clone();
    let paragraph = edited[edit_index]
        .shapes
        .iter_mut()
        .flat_map(|shape| shape.paragraphs.iter_mut())
        .find(|paragraph| paragraph.as_str() == old_token)
        .unwrap_or_else(|| panic!("{label}: slide {edit_index} has no token {old_token:?}"));
    *paragraph = new_token.to_string();
    let patched = match preserve_pptx(variant, &source, &edited)
        .unwrap_or_else(|error| panic!("{label}: edit save: {error}"))
    {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{label}: edit warnings {:?}", report.warnings);
            bytes
        }
        PreservedPptx::Refused(report) => {
            panic!("{label}: edit refused: {}", report.warning_codes())
        }
        other => panic!("{label}: text edit must patch, got {other:?}"),
    };
    assert_eq!(
        changed_parts(variant, &patched),
        vec![expected_parts[edit_index].clone()],
        "{label}: only the intended slide part may change"
    );
    let edited_xml = part_text(&patched, &expected_parts[edit_index]);
    assert!(edited_xml.contains(new_token), "{label}: edit reaches slide XML");
    assert!(!edited_xml.contains(old_token), "{label}: old token is gone");

    let reopened_source = SourceTexts::of(
        &load_pptx_preserving(&patched).unwrap_or_else(|error| panic!("{label}: reopen: {error}")),
    );
    let reopened_ids: Vec<&str> = reopened_source
        .slides
        .iter()
        .map(|slide| slide.source_id.as_str())
        .collect();
    assert_eq!(
        reopened_ids,
        expected_ids.iter().map(String::as_str).collect::<Vec<_>>(),
        "{label}: identities survive save"
    );
    for (index, part) in expected_parts.iter().enumerate() {
        let reopened_hash = hash_bytes(&part_bytes(&patched, part));
        if index == edit_index {
            assert_ne!(reopened_hash, baseline_hashes[index], "{label}: edited slide hash changes");
        } else {
            assert_eq!(reopened_hash, baseline_hashes[index], "{label}: slide {part} stays byte-identical");
        }
    }
    let reopened_import =
        load_pptx(&patched).unwrap_or_else(|error| panic!("{label}: cold reopen import: {error}"));
    let reopened_model = model_slides(&reopened_import);
    assert!(reopened_model[edit_index]
        .shapes
        .iter()
        .any(|shape| shape.paragraphs.iter().any(|text| text.as_str() == new_token)));
    assert!(!reopened_model[edit_index]
        .shapes
        .iter()
        .any(|shape| shape.paragraphs.iter().any(|text| text.as_str() == old_token)));
    match preserve_pptx(&patched, &reopened_source, &reopened_model)
        .unwrap_or_else(|error| panic!("{label}: second save: {error}"))
    {
        PreservedPptx::Unchanged(second, report) => {
            assert_eq!(second, patched, "{label}: second save is byte-stable");
            assert!(report.warnings.is_empty(), "{label}: second save warnings {:?}", report.warnings);
        }
        other => panic!("{label}: second save after reopen must be unchanged, got {other:?}"),
    }
}
