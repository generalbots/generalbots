//! OOXML classification metadata (#3718).
//!
//! Office packages carry document labels in `docProps/custom.xml` (the custom
//! properties part) and, for Microsoft Information Protection, in
//! `MSIP_Label_*` properties. Older files may put a category in
//! `docProps/core.xml`. Reading is pure and bounded; no document body is
//! returned.
//!
//! Only a small, fixed set of field names is inspected. The extractor never
//! returns arbitrary custom properties, so a job can record the classification
//! without copying unrelated document metadata into an audit detail.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{Classification, ClassificationError, ClassificationLevel};

const CUSTOM_PART: &str = "docProps/custom.xml";
const CORE_PART: &str = "docProps/core.xml";
const CONTENT_TYPES: &str = "[Content_Types].xml";
const ROOT_RELS: &str = "_rels/.rels";
const CUSTOM_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.custom-properties+xml";
const CUSTOM_RELATIONSHIP: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties";
const CUSTOM_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/custom-properties";
const VT_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes";

/// Read the source classification from an OOXML package.
///
/// Missing metadata is a typed [`ClassificationError::Missing`]; a value that
/// cannot be mapped to a known level is `UnknownLevel`. Neither is silently
/// treated as public.
pub fn read_ooxml_classification(bytes: &[u8]) -> Result<Classification, ClassificationError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| ClassificationError::Invalid("the package is not a readable ZIP archive"))?;
    let custom = read_part(&mut archive, CUSTOM_PART);
    let core = read_part(&mut archive, CORE_PART);

    let mut label: Option<String> = None;
    let mut level: Option<ClassificationLevel> = None;
    let mut watermark: Option<String> = None;
    let mut export_authorized: Option<bool> = None;
    let mut shareable: Option<bool> = None;
    let mut audience: Vec<String> = Vec::new();
    let mut expires_at: Option<chrono::DateTime<chrono::Utc>> = None;
    let mut storage_owner: Option<String> = None;
    let mut cleanup_rule: Option<String> = None;
    let mut source_revision: Option<String> = None;

    for (name, value) in parse_custom_properties(&custom) {
        let key = name.trim().to_ascii_lowercase();
        match key.as_str() {
            "gbclassification"
            | "gb_classification"
            | "classification"
            | "sensitivity"
            | "sensitivitylabel" => {
                if let Some(parsed) = ClassificationLevel::parse(&value) {
                    level = Some(parsed);
                    // The value itself is the authored label when no separate
                    // `GBClassificationLabel` property exists.
                    if label.is_none() {
                        label = Some(value.clone());
                    }
                } else if label.is_none() {
                    label = Some(value.clone());
                }
            }
            "gbclassificationlabel" | "gb_classification_label" | "classificationlabel" => {
                label = non_empty(value);
            }
            "gbclassificationwatermark" | "gb_classification_watermark" => {
                watermark = non_empty(value);
            }
            "gbclassificationexport" | "gb_classification_export" | "exportauthorized" => {
                export_authorized = parse_bool(&value);
            }
            "gbclassificationshareable" | "gb_classification_shareable" => {
                shareable = parse_bool(&value);
            }
            "gbclassificationaudience" | "gb_classification_audience" => {
                audience = split_audience(&value);
            }
            "gbclassificationexpiry" | "gb_classification_expiry" => {
                expires_at = chrono::DateTime::parse_from_rfc3339(value.trim())
                    .ok()
                    .map(|value| value.with_timezone(&chrono::Utc));
            }
            "gbclassificationowner" | "gb_classification_owner" => {
                storage_owner = non_empty(value);
            }
            "gbclassificationcleanup" | "gb_classification_cleanup" => {
                cleanup_rule = non_empty(value);
            }
            "gbclassificationrevision" | "gb_classification_revision" => {
                source_revision = non_empty(value);
            }
            _ => {
                // Microsoft Information Protection writes
                // `MSIP_Label_<guid>_Enabled` and `_Name`.
                if key.starts_with("msip_label_") && key.ends_with("_name") {
                    label = non_empty(value);
                }
            }
        }
    }

    // A core `category` is the only legacy field read; arbitrary core metadata
    // (author, company, last-modified-by) is deliberately ignored.
    if level.is_none() {
        if let Some(category) = parse_core_field(&core, "category") {
            level = ClassificationLevel::parse(&category);
            if label.is_none() {
                label = Some(category);
            }
        }
    }

    let level = match (level, label.as_deref()) {
        (Some(level), _) => level,
        (None, Some(label)) => ClassificationLevel::parse(label)
            .ok_or_else(|| ClassificationError::UnknownLevel(label.trim().to_string()))?,
        (None, None) => return Err(ClassificationError::Missing),
    };

    Ok(Classification {
        level,
        label: label.map(|value| value.trim().to_string()).filter(|value| !value.is_empty()),
        watermark,
        export_authorized: export_authorized.unwrap_or(false),
        shareable: shareable.unwrap_or(false),
        audience,
        expires_at,
        source_revision,
        storage_owner,
        cleanup_rule,
    })
}

/// Upsert the classification custom properties into an OOXML package.
///
/// The package is rewritten entry-for-entry so unrelated parts keep their
/// bytes. `docProps/custom.xml`, `[Content_Types].xml` and `_rels/.rels` are the
/// only parts modified. The caller decides *whether* the export may happen;
/// this function only carries the label it was given.
pub fn stamp_ooxml_classification(
    bytes: &[u8],
    classification: &Classification,
) -> Result<Vec<u8>, ClassificationError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| ClassificationError::Invalid("the package is not a readable ZIP archive"))?;

    let existing_custom = read_part(&mut archive, CUSTOM_PART);
    let existing_types = read_part(&mut archive, CONTENT_TYPES);
    let existing_rels = read_part(&mut archive, ROOT_RELS);
    let custom = upsert_custom_properties(&existing_custom, classification);
    let content_types = ensure_content_type(&existing_types);
    let rels = ensure_custom_relationship(&existing_rels);

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut wrote_custom = false;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| ClassificationError::Invalid("the package has an unreadable entry"))?;
        let name = entry
            .name()
            .map_err(|_| ClassificationError::Invalid("the package has an unreadable entry name"))?
            .to_string();
        let (payload, replace) = match name.as_str() {
            CUSTOM_PART => (custom.clone().into_bytes(), true),
            CONTENT_TYPES => (content_types.clone().into_bytes(), true),
            ROOT_RELS => (rels.clone().into_bytes(), true),
            _ => {
                let mut data = Vec::new();
                entry
                    .read_to_end(&mut data)
                    .map_err(|_| ClassificationError::Invalid("the package entry could not be read"))?;
                (data, false)
            }
        };
        if replace {
            wrote_custom |= name == CUSTOM_PART;
        }
        writer
            .start_file(&name, options.clone())
            .map_err(|_| ClassificationError::Invalid("the package entry could not be written"))?;
        writer
            .write_all(&payload)
            .map_err(|_| ClassificationError::Invalid("the package entry could not be written"))?;
    }

    if !wrote_custom {
        writer
            .start_file(CUSTOM_PART, options)
            .map_err(|_| ClassificationError::Invalid("custom properties could not be added"))?;
        writer
            .write_all(custom.as_bytes())
            .map_err(|_| ClassificationError::Invalid("custom properties could not be added"))?;
    }
    if existing_types.is_empty() || existing_rels.is_empty() {
        // A non-OOXML ZIP is not an Office file; do not fabricate the required
        // package plumbing. The caller should have read the classification
        // before reaching this point.
        return Err(ClassificationError::Invalid(
            "the package is missing Office content-type or relationship parts",
        ));
    }

    writer
        .finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|_| ClassificationError::Invalid("the package could not be finalized"))
}

fn read_part(archive: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> String {
    let Ok(mut entry) = archive.by_name(name) else {
        return String::new();
    };
    let mut data = Vec::new();
    if entry.read_to_end(&mut data).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&data).into_owned()
}

/// Parse `<property name="..." ...>value</property>` nodes. Values are the
/// concatenated character data of the node (Office writes `vt:lpwstr`,
/// `vt:bool`, `vt:filetime`, ...).
fn parse_custom_properties(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    while let Some(start) = xml[offset..].find("<property") {
        let start = offset + start;
        let Some(open_end) = xml[start..].find('>').map(|index| start + index + 1) else {
            break;
        };
        let Some(close_start) = xml[open_end..]
            .find("</property>")
            .map(|index| open_end + index)
        else {
            break;
        };
        let attributes = &xml[start..open_end];
        let inner = &xml[open_end..close_start];
        if let Some(name) = attribute(attributes, "name") {
            out.push((name, decode_entities(strip_tags(inner))));
        }
        offset = close_start + "</property>".len();
    }
    out
}

/// Read a core property (`<cp:category>...</cp:category>`) by local name.
fn parse_core_field(xml: &str, field: &str) -> Option<String> {
    let open = format!("<cp:{field}");
    let close = format!("</cp:{field}>");
    let start = xml.find(&open)?;
    let content_start = xml[start..].find('>').map(|index| start + index + 1)?;
    let content_end = xml[content_start..]
        .find(&close)
        .map(|index| content_start + index)?;
    non_empty(decode_entities(xml[content_start..content_end].trim().to_string()))
}

fn attribute(input: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=");
    let start = input.find(&needle)? + needle.len();
    let rest = &input[start..];
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let value = &rest[1..];
    let end = value.find(quote)?;
    non_empty(decode_entities(value[..end].trim().to_string()))
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for character in input.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(character),
            _ => {}
        }
    }
    out
}

fn decode_entities(input: String) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn escape_entities(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn non_empty(value: String) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn split_audience(value: &str) -> Vec<String> {
    value
        .split([',', ';'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn upsert_custom_properties(existing: &str, classification: &Classification) -> String {
    let mut entries: Vec<(&str, String)> = vec![("GBClassification", classification.level.as_str().to_string())];
    entries.push(("GBClassificationLabel", classification.visible_label().to_string()));
    if let Some(watermark) = classification.required_watermark() {
        entries.push(("GBClassificationWatermark", watermark.to_string()));
    }
    entries.push((
        "GBClassificationExport",
        classification.export_authorized.to_string(),
    ));
    entries.push((
        "GBClassificationShareable",
        classification.shareable.to_string(),
    ));
    if !classification.audience.is_empty() {
        entries.push((
            "GBClassificationAudience",
            classification.audience.join(","),
        ));
    }
    if let Some(expires_at) = classification.expires_at {
        entries.push(("GBClassificationExpiry", expires_at.to_rfc3339()));
    }
    if let Some(owner) = classification.storage_owner.as_deref() {
        entries.push(("GBClassificationOwner", owner.to_string()));
    }
    if let Some(rule) = classification.cleanup_rule.as_deref() {
        entries.push(("GBClassificationCleanup", rule.to_string()));
    }
    if let Some(revision) = classification.source_revision.as_deref() {
        entries.push(("GBClassificationRevision", revision.to_string()));
    }

    if existing.contains("<Properties") && existing.contains("</Properties>") {
        let mut xml = existing.to_string();
        for (index, (name, value)) in entries.iter().enumerate() {
            xml = upsert_property(&xml, name, value, index + 2);
        }
        return xml;
    }

    let mut body = String::new();
    for (index, (name, value)) in entries.iter().enumerate() {
        body.push_str(&property_xml(name, value, index + 2));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"{CUSTOM_NS}\" xmlns:vt=\"{VT_NS}\">{body}</Properties>"
    )
}

fn property_xml(name: &str, value: &str, pid: usize) -> String {
    format!(
        "<property fmtid=\"{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}\" pid=\"{pid}\" name=\"{}\"><vt:lpwstr>{}</vt:lpwstr></property>",
        escape_entities(name),
        escape_entities(value)
    )
}

fn upsert_property(xml: &str, name: &str, value: &str, pid: usize) -> String {
    let escaped_name = escape_entities(name);
    let needle = format!("name=\"{escaped_name}\"");
    let Some(name_at) = xml.find(&needle) else {
        let property = property_xml(name, value, pid);
        return xml.replacen("</Properties>", &format!("{property}</Properties>"), 1);
    };
    let Some(tag_start) = xml[..name_at].rfind("<property") else {
        return xml.to_string();
    };
    let Some(open_end) = xml[tag_start..].find('>').map(|index| tag_start + index + 1) else {
        return xml.to_string();
    };
    let Some(close_start) = xml[open_end..]
        .find("</property>")
        .map(|index| open_end + index)
    else {
        return xml.to_string();
    };
    format!(
        "{}{}<vt:lpwstr>{}</vt:lpwstr>{}",
        &xml[..open_end],
        "",
        escape_entities(value),
        &xml[close_start..]
    )
}

fn ensure_content_type(existing: &str) -> String {
    if existing.is_empty() || existing.contains("docProps/custom.xml") {
        return existing.to_string();
    }
    let override_tag = format!(
        "<Override PartName=\"/docProps/custom.xml\" ContentType=\"{CUSTOM_CONTENT_TYPE}\"/>"
    );
    existing.replacen("</Types>", &format!("{override_tag}</Types>"), 1)
}

fn ensure_custom_relationship(existing: &str) -> String {
    if existing.is_empty() || existing.contains("docProps/custom.xml") {
        return existing.to_string();
    }
    let relationship = format!(
        "<Relationship Id=\"rIdGbClassification\" Type=\"{CUSTOM_RELATIONSHIP}\" Target=\"docProps/custom.xml\"/>"
    );
    existing.replacen("</Relationships>", &format!("{relationship}</Relationships>"), 1)
}

#[cfg(test)]
#[path = "artifact_classification_ooxml_tests.rs"]
mod tests;
