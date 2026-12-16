//! Rust port of scripts/tests/test_artifact_classification_3718.py.

use crate::codec::crc32;
use crate::report::repo_root;
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::process::Command;

fn read(rel: &str) -> Result<String, String> {
    fs::read_to_string(repo_root().join(rel)).map_err(|error| format!("{rel}: {error}"))
}

struct TestZipEntry {
    name: String,
    data: Vec<u8>,
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn package(custom_xml: Option<&str>) -> Vec<u8> {
    let content_types = "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>";
    let rels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    let mut entries = vec![
        TestZipEntry { name: "[Content_Types].xml".to_string(), data: content_types.as_bytes().to_vec() },
        TestZipEntry { name: "_rels/.rels".to_string(), data: rels.as_bytes().to_vec() },
        TestZipEntry { name: "word/document.xml".to_string(), data: b"<w:document/>".to_vec() },
    ];
    if let Some(custom) = custom_xml {
        entries.push(TestZipEntry {
            name: "docProps/custom.xml".to_string(),
            data: custom.as_bytes().to_vec(),
        });
    }
    let mut out = Vec::new();
    let mut central: Vec<(String, u32, u32, u32)> = Vec::new();
    for entry in &entries {
        let offset = out.len() as u32;
        let crc = crc32(&entry.data);
        let size = entry.data.len() as u32;
        push_u32(&mut out, 0x0403_4b50);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 33);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, entry.name.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&entry.data);
        central.push((entry.name.clone(), crc, size, offset));
    }
    let cd_offset = out.len() as u32;
    for (name, crc, size, offset) in &central {
        push_u32(&mut out, 0x0201_4b50);
        out.push(20);
        out.push(3);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 33);
        push_u32(&mut out, *crc);
        push_u32(&mut out, *size);
        push_u32(&mut out, *size);
        push_u16(&mut out, name.len() as u16);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, 0);
        push_u32(&mut out, *offset);
        out.extend_from_slice(name.as_bytes());
    }
    let cd_size = out.len() as u32 - cd_offset;
    push_u32(&mut out, 0x0605_4b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, central.len() as u16);
    push_u16(&mut out, central.len() as u16);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

fn extract_classification(data: &[u8]) -> Option<HashMap<String, String>> {
    if data.len() < 22 {
        return None;
    }
    let eocd = &data[data.len() - 22..];
    let count = u16::from_le_bytes([eocd[10], eocd[11]]) as usize;
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as usize;
    let mut cursor = cd_offset;
    for _ in 0..count {
        if cursor + 46 > data.len() {
            return None;
        }
        let header = &data[cursor..cursor + 46];
        let name_len = u16::from_le_bytes([header[28], header[29]]) as usize;
        let extra_len = u16::from_le_bytes([header[30], header[31]]) as usize;
        let comment_len = u16::from_le_bytes([header[32], header[33]]) as usize;
        let size = u32::from_le_bytes([header[20], header[21], header[22], header[23]]) as usize;
        let local_offset = u32::from_le_bytes([header[42], header[43], header[44], header[45]]) as usize;
        let name_start = cursor + 46;
        let name_end = name_start + name_len;
        if name_end > data.len() {
            return None;
        }
        let name = String::from_utf8_lossy(&data[name_start..name_end]).to_string();
        cursor = name_end + extra_len + comment_len;
        if name == "docProps/custom.xml" && local_offset + 30 <= data.len() {
            let local = &data[local_offset..local_offset + 30];
            let local_name = u16::from_le_bytes([local[26], local[27]]) as usize;
            let local_extra = u16::from_le_bytes([local[28], local[29]]) as usize;
            let start = local_offset + 30 + local_name + local_extra;
            let end = start + size;
            if end > data.len() {
                return None;
            }
            let xml = String::from_utf8_lossy(&data[start..end]).to_string();
            return Some(parse_properties(&xml));
        }
    }
    None
}

fn parse_properties(xml: &str) -> HashMap<String, String> {
    let mut properties = HashMap::new();
    let Ok(pattern) = Regex::new(r#"(?s)<property[^>]*name="([^"]+)"[^>]*>(.*?)</property>"#) else {
        return properties;
    };
    let Ok(tag_pattern) = Regex::new(r"<[^>]+>") else {
        return properties;
    };
    for captures in pattern.captures_iter(xml) {
        let name = captures.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw = captures.get(2).map(|m| m.as_str()).unwrap_or("");
        let text = tag_pattern.replace_all(raw, "").trim().to_string();
        properties.insert(name.to_string(), text);
    }
    properties
}

#[test]
fn test_classified_package_carries_level_label_and_policy() {
    let custom = concat!(
        "<?xml version=\"1.0\"?><Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">",
        "<property fmtid=\"{D5CDD505-2E9C-101B-9397-08002B2CF9AE}\" pid=\"2\" name=\"GBClassification\"><vt:lpwstr>Restricted</vt:lpwstr></property>",
        "<property fmtid=\"{D5CDD505-2E9C-101B-9397-08002B2CF9AE}\" pid=\"3\" name=\"GBClassificationLabel\"><vt:lpwstr>Project X</vt:lpwstr></property>",
        "<property fmtid=\"{D5CDD505-2E9C-101B-9397-08002B2CF9AE}\" pid=\"4\" name=\"GBClassificationWatermark\"><vt:lpwstr>PROJECT X</vt:lpwstr></property>",
        "<property fmtid=\"{D5CDD505-2E9C-101B-9397-08002B2CF9AE}\" pid=\"5\" name=\"GBClassificationExport\"><vt:lpwstr>true</vt:lpwstr></property>",
        "</Properties>"
    );
    let properties = extract_classification(&package(Some(custom)));
    let properties = match properties {
        Some(properties) => properties,
        None => {
            assert!(false, "classification missing");
            return;
        }
    };
    assert_eq!(properties.get("GBClassification").map(String::as_str), Some("Restricted"));
    assert_eq!(properties.get("GBClassificationLabel").map(String::as_str), Some("Project X"));
    assert_eq!(properties.get("GBClassificationWatermark").map(String::as_str), Some("PROJECT X"));
    assert_eq!(properties.get("GBClassificationExport").map(String::as_str), Some("true"));
}

#[test]
fn test_unclassified_package_has_no_classification_part() {
    assert!(extract_classification(&package(None)).is_none());
}

#[test]
fn test_unknown_level_is_not_a_public_fixture() {
    let custom = concat!(
        "<?xml version=\"1.0\"?><Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\">",
        "<property fmtid=\"{D5CDD505-2E9C-101B-9397-08002B2CF9AE}\" pid=\"2\" name=\"GBClassification\"><vt:lpwstr>TS-SCI</vt:lpwstr></property></Properties>"
    );
    let properties = match extract_classification(&package(Some(custom))) {
        Some(properties) => properties,
        None => {
            assert!(false, "classification missing");
            return;
        }
    };
    assert_eq!(properties.get("GBClassification").map(String::as_str), Some("TS-SCI"));
}

fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        Some(Value::Number(number)) => number.as_f64().map(|v| v != 0.0).unwrap_or(false),
    }
}

#[test]
fn test_every_derived_artifact_class_has_a_lineage_row() -> Result<(), String> {
    let inventory: Value = serde_json::from_str(&read("security/assurance/artifact-lineage-3718.json")?)
        .map_err(|error| error.to_string())?;
    let expected: HashSet<&str> = [
        "thumbnail", "preview", "pdf", "presentation_preview", "search_excerpt",
        "attachment", "version", "export", "temporary_export", "reshare",
    ]
    .iter()
    .copied()
    .collect();
    let artifacts = inventory["artifacts"].as_array().ok_or("missing artifacts")?;
    let mut rows: HashMap<String, &Value> = HashMap::new();
    for row in artifacts {
        let name = row["class"].as_str().ok_or("missing class")?;
        rows.insert(name.to_string(), row);
    }
    assert_eq!(rows.keys().map(String::as_str).collect::<HashSet<_>>(), expected);
    let allowed: HashSet<&str> = ["view", "download", "print", "export", "reshare"].iter().copied().collect();
    for (name, row) in rows {
        for field in [
            "producer", "source_revision", "authorized_audience", "expiry_policy",
            "storage_owner", "cleanup_rule", "permissions", "required_controls",
        ] {
            assert!(is_truthy(row.get(field)), "{name} has no {field}");
        }
        let permissions = row["permissions"].as_array().ok_or("permissions")?;
        for permission in permissions {
            assert!(allowed.contains(permission.as_str().unwrap_or("")));
        }
    }
    Ok(())
}

#[test]
fn test_unsupported_formats_have_an_owner() -> Result<(), String> {
    let inventory: Value = serde_json::from_str(&read("security/assurance/artifact-lineage-3718.json")?)
        .map_err(|error| error.to_string())?;
    let unsupported = &inventory["unsupported_formats"];
    assert!(is_truthy(Some(unsupported.get("owner").unwrap_or(&Value::Null))));
    assert!(is_truthy(Some(unsupported.get("formats").unwrap_or(&Value::Null))));
    assert!(unsupported["behavior"].as_str().unwrap_or("").contains("refused"));
    Ok(())
}

#[test]
fn test_inventory_has_no_content_or_credential_slots() -> Result<(), String> {
    let inventory: Value = serde_json::from_str(&read("security/assurance/artifact-lineage-3718.json")?)
        .map_err(|error| error.to_string())?;
    let text = serde_json::to_string(&inventory).map_err(|error| error.to_string())?.to_lowercase();
    for forbidden in ["password", "bearer ", "authorization:", "access_token", "secret"] {
        assert!(!text.contains(forbidden));
    }
    Ok(())
}

fn anchor(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing source anchor: {label}");
}

fn index_of(source: &str, needle: &str) -> usize {
    source.find(needle).unwrap_or(usize::MAX)
}

#[test]
fn test_preview_uses_the_shared_reader_and_denies_before_rendering() -> Result<(), String> {
    let source = read("botserver/crates/botdocs/src/preview/mod.rs")?;
    anchor(&source, "read_ooxml_classification(bytes)", "OOXML classification read");
    anchor(&source, "evaluate(ArtifactKind::Preview", "preview policy evaluation");
    anchor(&source, "ClassificationError::Missing", "missing classification is explicit");
    anchor(&source, "StatusCode::UNPROCESSABLE_ENTITY", "typed refusal");
    anchor(&source, "preview_html_with_classification", "classified renderer");
    assert!(
        index_of(&source, "classification_for(") < index_of(&source, "preview_html_with_classification("),
        "classification must be resolved before rendering"
    );
    Ok(())
}

#[test]
fn test_preview_banner_and_watermark_are_escaped() -> Result<(), String> {
    let source = read("botserver/crates/botdocs/src/preview/shell.rs")?;
    anchor(&source, "gb-classification-banner", "visible classification banner");
    anchor(&source, "gb-classification-watermark", "watermark overlay");
    anchor(&source, "data-classification=", "artifact dataset marker");
    anchor(&source, "html_escape(&metadata.label)", "label escaping");
    anchor(&source, "metadata.ok_or_else", "missing metadata fails closed");
    anchor(&source, "classification missing", "explicit fail-closed error");
    Ok(())
}

#[test]
fn test_sheet_export_and_print_apply_the_same_policy() -> Result<(), String> {
    let export = read("botserver/crates/botsheet/src/handlers/export_import.rs")?;
    anchor(&export, "ArtifactKind::Export", "durable export classification");
    anchor(&export, "insert_artifact_headers", "export classifier headers");
    let print_view = read("botserver/crates/botsheet/src/handlers/export_print.rs")?;
    anchor(&print_view, "ArtifactKind::Pdf", "print preview classification");
    anchor(&print_view, "artifact_banner(&metadata)", "print preview banner");
    let policy = read("botserver/crates/botsheet/src/handlers/policy_artifact.rs")?;
    anchor(&policy, "export_authorized", "source export authorization");
    anchor(&policy, "x-gb-classification-level", "level header");
    anchor(&policy, "x-gb-classification-watermark", "watermark header");
    anchor(&policy, "x-gb-artifact-metadata", "metadata header");
    anchor(&policy, "EXPORT_POLICY_DENIED", "policy refusal is tested");
    Ok(())
}

#[test]
fn test_ooxml_stamper_preserves_the_label_through_export() -> Result<(), String> {
    let source = read("botserver/crates/botsecurity-core/src/artifact_classification_ooxml.rs")?;
    anchor(&source, "stamp_ooxml_classification", "export stamper");
    anchor(&source, "GBClassificationLabel", "label custom property");
    anchor(&source, "ensure_content_type", "custom part content type");
    anchor(&source, "ensure_custom_relationship", "custom part relationship");
    let tests = read("botserver/crates/botsecurity-core/src/artifact_classification_ooxml_tests.rs")?;
    anchor(&tests, "Unrelated", "unrelated custom property fixture");
    anchor(&tests, "stamping_round_trips", "stamp round-trip test");
    Ok(())
}

#[test]
fn test_docs_export_and_sidecar_carry_the_classification() -> Result<(), String> {
    let export = read("botserver/crates/botdocs/src/handlers_api/export.rs")?;
    anchor(&export, "export_classification", "Docs export classification gate");
    anchor(&export, "stamp_ooxml_classification", "DOCX label stamping");
    anchor(&export, "insert_classification_headers", "Docs export headers");
    let helper = read("botserver/crates/botdocs/src/handlers_api/export_artifact.rs")?;
    anchor(&helper, "classification_missing", "missing classification refusal");
    anchor(&helper, "explicitly_denies_export", "explicit export denial");
    let sidecar = read("botserver/crates/botdocs/src/storage_drive.rs")?;
    anchor(&sidecar, "set_document_classification", "classification writer");
    anchor(&sidecar, "DOC_META_EXTRAS", "classification survives autosave");
    anchor(&sidecar, "read_ooxml_classification", "package label fallback");
    let routes = read("botserver/crates/botdocs/src/lib.rs")?;
    anchor(&routes, "/api/docs/classification", "classification route");
    Ok(())
}

#[test]
fn test_slides_thumbnails_and_exports_carry_the_label() -> Result<(), String> {
    let types = read("botserver/crates/botslides/src/types/mod.rs")?;
    anchor(&types, "pub classification: Option<serde_json::Value>", "deck classification field");
    let rail = read("botserver/crates/botslides/src/ui_fragments/get_bridge.rs")?;
    anchor(&rail, "data-classification=", "thumbnail dataset marker");
    anchor(&rail, "classification_attrs", "thumbnail label projection");
    let export = read("botserver/crates/botslides/src/handlers/export.rs")?;
    anchor(&export, "ArtifactKind::Export", "deck export classification");
    anchor(&export, "stamp_ooxml_classification", "PPTX label stamping");
    anchor(&export, "insert_headers", "deck export headers");
    anchor(&export, "classification_missing", "unclassified deck refusal");
    Ok(())
}

#[test]
fn test_no_classification_field_was_inserted_into_a_function_signature() -> Result<(), String> {
    for path in [
        "botserver/crates/botslides/src/handlers/presentations/save_target.rs",
        "botserver/crates/botslides/src/handlers/import.rs",
        "botserver/crates/botslides/src/storage.rs",
    ] {
        let source = read(path)?;
        assert!(!source.contains("source_path: &str,\n    classification: None,"), "{path}");
        assert!(!source.contains("classification: None,\n    owner_id: &str,"), "{path}");
    }
    Ok(())
}

#[test]
fn test_client_module_is_the_same_policy() -> Result<(), String> {
    let source = read("botui/ui/suite/js/artifact-classification.js")?;
    for code in [
        "classification_missing",
        "classification_label_missing",
        "artifact_preview_expired",
        "artifact_export_policy_denied",
        "artifact_print_denied",
        "artifact_reshare_denied",
        "outcome: \"downgrade\"",
        "GBArtifactClassification",
    ] {
        anchor(&source, code, &format!("client rule {code}"));
    }
    Ok(())
}

#[test]
fn test_node_fixture_matrix_passes() -> Result<(), String> {
    let root = repo_root();
    let script = root.join("botui/tests/artifact_classification_3718.test.js");
    assert!(script.is_file(), "the Node fixture matrix is missing");
    let output = Command::new("node")
        .arg(&script)
        .current_dir(&root)
        .output()
        .map_err(|error| error.to_string())?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{combined}");
    let pattern = Regex::new(r"TOTAL: (\d+) \| PASS: (\d+) \| FAIL: (\d+)").map_err(|e| e.to_string())?;
    let captures = match pattern.captures(&combined) {
        Some(captures) => captures,
        None => {
            assert!(false, "{combined}");
            return Ok(());
        }
    };
    let total: usize = captures.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let passed: usize = captures.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let failed: usize = captures.get(3).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    assert!(total >= 40, "the fixture matrix is too small");
    assert_eq!((passed, failed), (total, 0), "{combined}");
    assert!(combined.contains("explicitly shareable"));
    assert!(combined.contains("unclassified"));
    Ok(())
}
