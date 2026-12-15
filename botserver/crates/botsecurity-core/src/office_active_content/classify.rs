use std::io::{Cursor, Read};

use super::{
    family_for_extension, policy_table, Assessment, ContentFeature, ConversionSurface, OfficeFamily,
    PackageInventory, PartClass, PolicyError, RelationshipDescriptor, TargetClass,
    MAX_INVENTORY_ENTRIES, MAX_RELATIONSHIP_PART_BYTES, MAX_RELATIONSHIP_TOTAL_BYTES,
};

fn normalize_part(name: &str) -> String {
    name.trim_start_matches("./").to_ascii_lowercase()
}

pub(crate) fn contains_tag(list: &[String], name: &str) -> bool {
    list.iter().any(|item| item == name)
}

/// Classifies one zip part by name. No bytes are read and no target is
/// resolved.
#[must_use]
pub fn classify_part(name: &str) -> PartClass {
    let table = policy_table();
    let normalized = normalize_part(name);
    for rule in &table.part_rules {
        if rule.matches(&normalized) {
            return PartClass::Feature(rule.feature);
        }
    }
    let base = normalized.rsplit('/').next().unwrap_or(normalized.as_str());
    if table.passive_names.iter().any(|value| value == base) {
        return PartClass::Passive;
    }
    if table
        .passive_suffixes
        .iter()
        .any(|suffix| normalized.ends_with(suffix.as_str()))
    {
        return PartClass::Passive;
    }
    if table
        .passive_contains
        .iter()
        .any(|value| normalized.contains(value.as_str()))
    {
        return PartClass::Passive;
    }
    PartClass::Unknown
}

/// Classifies a relationship target from its scheme alone. `ms-word:` and
/// other application protocols are deliberately unknown, so they fail closed
/// rather than being treated as a benign hyperlink.
#[must_use]
pub fn classify_target(target: &str) -> TargetClass {
    let decoded = decode_entities(target);
    let trimmed = decoded.trim();
    if trimmed.is_empty() {
        return TargetClass::Internal;
    }
    let normalized = normalized_url(trimmed);
    let lower = normalized.to_ascii_lowercase();
    if lower.starts_with('#') {
        return TargetClass::Internal;
    }
    if lower.starts_with("//") || lower.starts_with("\\\\") {
        return TargetClass::External;
    }
    if lower.starts_with("data:") {
        if lower.starts_with("data:image/svg") || lower.starts_with("data:text/html") {
            return TargetClass::Script;
        }
        return TargetClass::InlineData;
    }
    let table = &policy_table().target_schemes;
    match scheme_of(&lower) {
        Some(scheme) if table.script.iter().any(|value| value == &scheme) => TargetClass::Script,
        Some(scheme) if table.local_file.iter().any(|value| value == &scheme) => {
            TargetClass::LocalFile
        }
        Some(scheme) if table.external.iter().any(|value| value == &scheme) => {
            TargetClass::External
        }
        Some(scheme) if table.inline_data.iter().any(|value| value == &scheme) => {
            TargetClass::InlineData
        }
        Some(_) => TargetClass::Unknown,
        None => TargetClass::Internal,
    }
}

/// Classifies one relationship. Internal hyperlinks and internal images stay
/// passive; an external hyperlink is an external reference, an external image
/// is a remote image, and an embedded/OLE/altChunk relationship is embedded
/// content regardless of where its target lives.
#[must_use]
pub fn classify_relationship(rel_type: &str, target: &str) -> PartClass {
    let table = policy_table();
    let rel_lower = rel_type.to_ascii_lowercase();
    let rel_feature = table
        .relationship_rules
        .iter()
        .find(|rule| rule.matches(&rel_lower))
        .map(|rule| rule.feature);
    match classify_target(target) {
        TargetClass::Script => PartClass::Feature(ContentFeature::Script),
        TargetClass::Unknown => PartClass::Unknown,
        TargetClass::Internal => match rel_feature {
            Some(ContentFeature::ExternalLink) | Some(ContentFeature::RemoteImage) => {
                PartClass::Passive
            }
            Some(feature) => PartClass::Feature(feature),
            None => PartClass::Passive,
        },
        TargetClass::External | TargetClass::LocalFile => match rel_feature {
            Some(feature) => PartClass::Feature(feature),
            None => PartClass::Feature(ContentFeature::ExternalLink),
        },
        TargetClass::InlineData => PartClass::Passive,
    }
}

/// Inspects a zip-based Office package without expanding parts. `.rels` parts
/// are bounded and only their `Type`/`Target` pairs are read.
pub fn inspect_package(bytes: &[u8]) -> Result<PackageInventory, PolicyError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| PolicyError::new("invalid-package"))?;
    if archive.len() > MAX_INVENTORY_ENTRIES {
        return Err(PolicyError::new("too-many-parts"));
    }
    let mut inventory = PackageInventory::default();
    let mut relationship_bytes = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| PolicyError::new("unreadable-part"))?;
        let name = entry
            .name()
            .map_err(|_| PolicyError::new("unsafe-part-name"))?
            .to_ascii_lowercase();
        inventory.parts.push(name.clone());
        if !name.ends_with(".rels") {
            continue;
        }
        let mut body = Vec::new();
        entry
            .take(MAX_RELATIONSHIP_PART_BYTES)
            .read_to_end(&mut body)
            .map_err(|_| PolicyError::new("unreadable-relationships"))?;
        relationship_bytes = relationship_bytes.saturating_add(body.len() as u64);
        if relationship_bytes > MAX_RELATIONSHIP_TOTAL_BYTES {
            return Err(PolicyError::new("relationship-budget-exceeded"));
        }
        inventory
            .relationships
            .extend(parse_relationships(&String::from_utf8_lossy(&body)));
    }
    Ok(inventory)
}

/// Assesses one package inventory against the policy. Unknown parts and
/// unknown relationship targets produce a refused assessment; they are never
/// guessed to be passive.
#[must_use]
pub fn assess_inventory(
    family: OfficeFamily,
    surface: ConversionSurface,
    inventory: &PackageInventory,
) -> Assessment {
    let mut assessment = Assessment::allowed(family);
    for part in &inventory.parts {
        match classify_part(part) {
            PartClass::Passive => {
                assessment.receipt.preserved = assessment.receipt.preserved.saturating_add(1);
            }
            PartClass::Feature(feature) => assessment.note(feature, part, surface),
            PartClass::Unknown => {
                assessment.note(ContentFeature::UnknownType, part, surface);
            }
        }
    }
    for relationship in &inventory.relationships {
        match classify_relationship(&relationship.rel_type, &relationship.target) {
            PartClass::Passive => {
                assessment.receipt.preserved = assessment.receipt.preserved.saturating_add(1);
            }
            PartClass::Feature(feature) => {
                assessment.note(feature, &relationship.rel_type, surface);
            }
            PartClass::Unknown => {
                assessment.note(
                    ContentFeature::UnknownType,
                    &relationship.rel_type,
                    surface,
                );
            }
        }
    }
    assessment
}

/// Reads and assesses a zip-based Office file. A non-zip (legacy `.doc`,
/// `.xls`, `.ppt`) returns a `PolicyError` with code `invalid-package`;
/// callers that can convert legacy binaries must decide from the upload gate
/// instead of pretending this inventory exists.
pub fn assess_office_bytes(
    extension: &str,
    surface: ConversionSurface,
    bytes: &[u8],
) -> Result<Assessment, PolicyError> {
    let family = family_for_extension(extension)
        .ok_or_else(|| PolicyError::new("unsupported-format"))?;
    let inventory = inspect_package(bytes)?;
    Ok(assess_inventory(family, surface, &inventory))
}

fn parse_relationships(text: &str) -> Vec<RelationshipDescriptor> {
    let mut relationships = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<Relationship") {
        let tail = &rest[start..];
        let Some(end) = tail.find('>') else {
            break;
        };
        let element = &tail[..end];
        if let (Some(rel_type), Some(target)) =
            (xml_attribute(element, "Type"), xml_attribute(element, "Target"))
        {
            relationships.push(RelationshipDescriptor { rel_type, target });
        }
        rest = &tail[end + 1..];
    }
    relationships
}

fn xml_attribute(element: &str, name: &str) -> Option<String> {
    let mut rest = element;
    loop {
        let position = rest.find(name)?;
        let after = rest[position + name.len()..].trim_start();
        if let Some(after_equals) = after.strip_prefix('=') {
            let value = after_equals.trim_start();
            let quote = value.chars().next()?;
            if quote == '"' || quote == '\'' {
                let body = &value[1..];
                let end = body.find(quote)?;
                return Some(unescape_xml(&body[..end]));
            }
        }
        rest = &rest[position + name.len()..];
    }
}

fn unescape_xml(value: &str) -> String {
    let replaced = value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    decode_numeric_entities(&replaced)
}

pub(crate) fn decode_entities(value: &str) -> String {
    decode_numeric_entities(
        &value
            .replace("&amp;", "&")
            .replace("&colon;", ":")
            .replace("&sol;", "/")
            .replace("&Tab;", "\t")
            .replace("&NewLine;", "\n"),
    )
}

fn decode_numeric_entities(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(position) = rest.find("&#") {
        output.push_str(&rest[..position]);
        let after = &rest[position + 2..];
        let Some(end) = after.find(';') else {
            output.push_str(&rest[position..]);
            return output;
        };
        let digits = &after[..end];
        let code = if let Some(hex) = digits
            .strip_prefix('x')
            .or_else(|| digits.strip_prefix('X'))
        {
            u32::from_str_radix(hex, 16).ok()
        } else {
            digits.parse::<u32>().ok()
        };
        match code.and_then(char::from_u32) {
            Some(character) => {
                output.push(character);
                rest = &after[end + 1..];
            }
            None => {
                output.push_str(&rest[position..position + 2]);
                rest = &rest[position + 2..];
            }
        }
    }
    output.push_str(rest);
    output
}

pub(crate) fn normalized_url(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_ascii_control() && !character.is_whitespace())
        .collect()
}

fn scheme_of(value: &str) -> Option<String> {
    let cut = value.find(['/', '?', '#']).unwrap_or(value.len());
    let head = &value[..cut];
    let colon = head.find(':')?;
    if colon == 0 {
        return None;
    }
    let scheme = &head[..colon];
    if !scheme.chars().next()?.is_ascii_alphabetic() {
        return None;
    }
    if scheme
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.'))
    {
        Some(scheme.to_ascii_lowercase())
    } else {
        None
    }
}
