//! XML readers for OOXML pivot parts (#3192).
//!
//! Two parts carry a pivot table:
//! * `xl/pivotTables/pivotTableN.xml` — the definition: location, field
//!   placement, data fields and their aggregations.
//! * `xl/pivotCache/pivotCacheDefinitionN.xml` — the cache: source worksheet
//!   and range, plus the field names the definition indexes into.
//!
//! Both readers are conservative: a malformed part returns `None`, never an
//! error and never a panic, so a workbook with a broken pivot still opens.

use botsheet_core::types::PivotAggregation;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

/// A `<dataField>`: the aggregation shown in the pivot's data area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PivotDataField {
    pub index: u32,
    pub name: Option<String>,
    pub aggregation: PivotAggregation,
}

/// The parts of a pivot definition the model understands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PivotDefinition {
    pub name: Option<String>,
    pub cache_id: Option<u32>,
    pub location: Option<String>,
    /// Cache field indexes placed on the row axis.
    pub row_fields: Vec<u32>,
    pub column_fields: Vec<u32>,
    pub page_fields: Vec<u32>,
    pub data_fields: Vec<PivotDataField>,
}

/// The cache source and header names of a pivot cache definition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CacheInfo {
    /// Worksheet the source range lives on (`worksheetSource/@sheet`).
    pub sheet: Option<String>,
    /// A1 range of the source data (`worksheetSource/@ref`).
    pub range: Option<String>,
    /// Named table or defined-name source (`worksheetSource/@name`).
    pub table_name: Option<String>,
    /// The cache is fed by something outside this package (OLAP, another file).
    pub external: bool,
    /// Header names indexed by `cacheFields` document order.
    pub field_names: Vec<String>,
    /// A cache field is grouped (`<fieldGroup>`); grouping is bytes-only.
    pub grouped: bool,
}

/// Which container element the definition reader is currently inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    RowFields,
    ColumnFields,
    PageFields,
    DataFields,
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn attr(element: &BytesStart<'_>, key: &str) -> Option<String> {
    for attribute in element.attributes().flatten() {
        if local_name(attribute.key.as_ref()) != key {
            continue;
        }
        return attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .ok()
            .map(|value| value.into_owned())
            .or_else(|| Some(attribute.value.to_string()));
    }
    None
}

fn attr_u32(element: &BytesStart<'_>, key: &str) -> Option<u32> {
    attr(element, key).and_then(|value| value.trim().parse::<u32>().ok())
}

/// One `<Relationship>` entry of an OOXML `.rels` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    /// Relationship type URI (e.g. `.../pivotTable`).
    pub kind: String,
    pub target: String,
    pub external: bool,
}

/// Reads the relationships of an `.rels` part. A malformed part yields the
/// entries parsed so far, never an error.
#[must_use]
pub fn parse_relationships(xml: &[u8]) -> Vec<Relationship> {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut relationships = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref element)) | Ok(Event::Empty(ref element))
                if local_name(element.name().as_ref()) == "Relationship" =>
            {
                let id = attr(element, "Id").unwrap_or_default();
                let target = attr(element, "Target").unwrap_or_default();
                if !id.is_empty() && !target.is_empty() {
                    relationships.push(Relationship {
                        id,
                        kind: attr(element, "Type").unwrap_or_default(),
                        target,
                        external: attr(element, "TargetMode")
                            .map(|mode| mode.eq_ignore_ascii_case("External"))
                            .unwrap_or(false),
                    });
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    relationships
}

/// Reads a pivot definition. Returns `None` when the part is not XML or is not
/// a `<pivotTableDefinition>`.
#[must_use]
pub fn parse_definition(xml: &[u8]) -> Option<PivotDefinition> {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut section = Section::None;
    let mut definition = PivotDefinition::default();
    let mut seen_root = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref element)) => {
                read_definition_element(element, false, &mut definition, &mut section);
                seen_root |= local_name(element.name().as_ref()) == "pivotTableDefinition";
            }
            Ok(Event::Empty(ref element)) => {
                read_definition_element(element, true, &mut definition, &mut section);
                seen_root |= local_name(element.name().as_ref()) == "pivotTableDefinition";
            }
            Ok(Event::End(ref element)) => {
                let name = local_name(element.name().as_ref()).to_string();
                if matches!(
                    name.as_str(),
                    "rowFields" | "colFields" | "pageFields" | "dataFields"
                ) {
                    section = Section::None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    if seen_root {
        Some(definition)
    } else {
        None
    }
}

fn read_definition_element(
    element: &BytesStart<'_>,
    is_empty: bool,
    definition: &mut PivotDefinition,
    section: &mut Section,
) {
    let name = local_name(element.name().as_ref()).to_string();
    match name.as_str() {
        "pivotTableDefinition" => {
            definition.name = attr(element, "name");
            definition.cache_id = attr_u32(element, "cacheId");
        }
        "location" => definition.location = attr(element, "ref"),
        "rowFields" if !is_empty => *section = Section::RowFields,
        "colFields" if !is_empty => *section = Section::ColumnFields,
        "pageFields" if !is_empty => *section = Section::PageFields,
        "dataFields" if !is_empty => *section = Section::DataFields,
        "field" => {
            if let Ok(index) = attr(element, "x").unwrap_or_default().trim().parse::<u32>() {
                match section {
                    Section::RowFields => definition.row_fields.push(index),
                    Section::ColumnFields => definition.column_fields.push(index),
                    _ => {}
                }
            }
        }
        "pageField" => {
            if let Some(index) = attr_u32(element, "fld") {
                definition.page_fields.push(index);
            }
        }
        "dataField" => {
            if let Some(index) = attr_u32(element, "fld") {
                definition.data_fields.push(PivotDataField {
                    index,
                    name: attr(element, "name"),
                    aggregation: PivotAggregation::from_subtotal(
                        &attr(element, "subtotal").unwrap_or_default(),
                    ),
                });
            }
        }
        _ => {}
    }
}

/// Reads a pivot cache definition: source sheet/range and cache field names.
#[must_use]
pub fn parse_cache(xml: &[u8]) -> Option<CacheInfo> {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut cache = CacheInfo::default();
    let mut source_type: Option<String> = None;
    let mut seen_root = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref element)) | Ok(Event::Empty(ref element)) => {
                let name = local_name(element.name().as_ref()).to_string();
                match name.as_str() {
                    "pivotCacheDefinition" => seen_root = true,
                    "cacheSource" => source_type = attr(element, "type"),
                    "worksheetSource" => {
                        cache.sheet = attr(element, "sheet");
                        cache.range = attr(element, "ref");
                        cache.table_name = attr(element, "name");
                    }
                    "cacheField" => {
                        if let Some(field) = attr(element, "name") {
                            cache.field_names.push(field);
                        }
                    }
                    "fieldGroup" | "rangePr" => cache.grouped = true,
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    if !seen_root {
        return None;
    }
    cache.external = match source_type.as_deref() {
        Some(kind) => !kind.eq_ignore_ascii_case("worksheet"),
        // A cache with no source element is not fed by a worksheet range.
        None => true,
    };
    Some(cache)
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// Normalizes a package-relative target against a base directory into a zip
/// entry path (shared by pivot extraction and table-source resolution).
pub fn normalize_path(base_dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = if let Some(rest) = target.strip_prefix('/') {
        rest.split('/').filter(|part| !part.is_empty()).collect()
    } else {
        base_dir
            .split('/')
            .filter(|part| !part.is_empty())
            .collect()
    };
    if target.starts_with('/') {
        if parts.is_empty() {
            return None;
        }
        return Some(parts.join("/"));
    }
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Maps each named table (lowercased) to its owning worksheet part and A1 range.
pub fn table_sources(files: &HashMap<String, Vec<u8>>) -> HashMap<String, (String, String)> {
    let mut owners: HashMap<String, String> = HashMap::new();
    for (name, data) in files {
        let Some(stem) = name
            .strip_prefix("xl/worksheets/_rels/")
            .and_then(|rest| rest.strip_suffix(".rels"))
        else {
            continue;
        };
        let worksheet_part = format!("xl/worksheets/{stem}");
        for relationship in parse_relationships(data) {
            if relationship.external || !relationship.kind.ends_with("/table") {
                continue;
            }
            if let Some(target) = normalize_path("xl/worksheets", &relationship.target) {
                owners.insert(target, worksheet_part.clone());
            }
        }
    }
    let mut sources = HashMap::new();
    for (table_part, worksheet_part) in owners {
        let Some(xml) = files.get(&table_part) else {
            continue;
        };
        if let Some((name, range)) = parse_table_source(xml) {
            sources.insert(
                name.to_ascii_lowercase(),
                (worksheet_part.clone(), range),
            );
        }
    }
    sources
}

fn parse_table_source(xml: &[u8]) -> Option<(String, String)> {
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref element)) | Ok(Event::Empty(ref element))
                if local_name(element.name().as_ref()) == "table" =>
            {
                return Some((attr(element, "name")?, attr(element, "ref")?));
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
        buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_definition_yields_fields_and_aggregations() {
        let xml = br#"<?xml version="1.0"?>
<pivotTableDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" name="PivotTable1" cacheId="7">
  <location ref="A3:C10" firstHeaderRow="0"/>
  <pivotFields count="4">
    <pivotField axis="axisRow"/><pivotField axis="axisCol"/><pivotField dataField="1"/><pivotField axis="axisPage"/>
  </pivotFields>
  <rowFields count="1"><field x="0"/></rowFields>
  <colFields count="1"><field x="1"/></colFields>
  <pageFields count="1"><pageField fld="3" hier="-1"/></pageFields>
  <dataFields count="1"><dataField name="Sum of Amount" fld="2" baseField="0" subtotal="sum"/></dataFields>
</pivotTableDefinition>"#;
        let definition = parse_definition(xml).expect("definition");
        assert_eq!(definition.name.as_deref(), Some("PivotTable1"));
        assert_eq!(definition.cache_id, Some(7));
        assert_eq!(definition.location.as_deref(), Some("A3:C10"));
        assert_eq!(definition.row_fields, vec![0]);
        assert_eq!(definition.column_fields, vec![1]);
        assert_eq!(definition.page_fields, vec![3]);
        assert_eq!(definition.data_fields.len(), 1);
        assert_eq!(definition.data_fields[0].index, 2);
        assert_eq!(definition.data_fields[0].aggregation, PivotAggregation::Sum);
        assert_eq!(
            definition.data_fields[0].name.as_deref(),
            Some("Sum of Amount")
        );
    }

    #[test]
    fn a_cache_yields_the_source_range_and_field_names() {
        let xml = br#"<?xml version="1.0"?>
<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" recordCount="9">
  <cacheSource type="worksheet"><worksheetSource ref="A1:D10" sheet="Data"/></cacheSource>
  <cacheFields count="4">
    <cacheField name="Region"/><cacheField name="Quarter"/><cacheField name="Amount"/>
    <cacheField name="Year"><fieldGroup base="3"><rangePr groupBy="years"/></fieldGroup></cacheField>
  </cacheFields>
</pivotCacheDefinition>"#;
        let cache = parse_cache(xml).expect("cache");
        assert_eq!(cache.sheet.as_deref(), Some("Data"));
        assert_eq!(cache.range.as_deref(), Some("A1:D10"));
        assert!(!cache.external);
        assert_eq!(
            cache.field_names,
            vec!["Region", "Quarter", "Amount", "Year"]
        );
        assert!(cache.grouped, "a grouped cache field is bytes-only");
    }

    #[test]
    fn an_olap_cache_is_external() {
        let xml = br#"<pivotCacheDefinition><cacheSource type="external"/></pivotCacheDefinition>"#;
        let cache = parse_cache(xml).expect("cache");
        assert!(cache.external);
        assert!(cache.range.is_none());
    }

    #[test]
    fn malformed_parts_return_none_instead_of_panicking() {
        assert!(parse_definition(b"<not-a-pivot/>").is_none());
        assert!(parse_definition(b"\x00\xff not xml").is_none());
        assert!(parse_cache(b"<something/>").is_none());
    }
}
