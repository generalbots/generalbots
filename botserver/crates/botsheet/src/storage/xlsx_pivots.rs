//! Pivot tables are not part of umya's worksheet model (#3192).
//!
//! This module walks the raw `.xlsx` package (`xl/workbook.xml`, the workbook
//! and worksheet relationship parts, `xl/pivotTables/*` and
//! `xl/pivotCache/*`) and rebuilds a typed [`PivotTable`] per pivot, attached to
//! the sheet that owns it. The extraction is conservative: a malformed part is
//! skipped with a debug log, a pivot whose source sheet is gone is kept and
//! reported as degraded, and the workbook still opens in every case.

use botsheet_core::types::{
    PivotAxis, PivotField, PivotPart, PivotSource, PivotSourceStatus, PivotTable, Worksheet,
};
use std::collections::HashMap;
use std::io::{Cursor, Read};

use super::xlsx_pivots_xml::{
    normalize_path, parse_cache, parse_definition, parse_relationships, table_sources, CacheInfo,
};

/// A definition is small (a few KB); cap the retained copy so a hostile package
/// cannot inflate the model. Everything above the cap stays in the package.
const MAX_DEFINITION_BYTES: usize = 256 * 1024;

/// A worksheet part and its position/name in `xl/workbook.xml`.
struct SheetRef {
    index: usize,
    name: String,
}

/// Attaches the parsed pivot tables to the worksheets that own them (#3192).
///
/// Best effort by design: a package that cannot be read (or a pivot part that
/// no worksheet claims) is logged and skipped, never an error.
pub fn attach_pivots(bytes: &[u8], worksheets: &mut [Worksheet]) {
    let pivots = match extract_pivots(bytes) {
        Ok(pivots) => pivots,
        Err(error) => {
            log::debug!("pivot extraction skipped: {error}");
            return;
        }
    };
    for mut pivot in pivots {
        let index = pivot
            .worksheet_name
            .as_deref()
            .and_then(|name| {
                worksheets
                    .iter()
                    .position(|worksheet| worksheet.name == name)
            })
            .or_else(|| {
                pivot
                    .worksheet_index
                    .filter(|index| *index < worksheets.len())
            });
        let Some(index) = index else {
            log::debug!(
                "pivot '{}' has no worksheet in the model; leaving it in the package",
                pivot.name
            );
            continue;
        };
        pivot.worksheet_index = Some(index);
        pivot.worksheet_name = Some(worksheets[index].name.clone());
        worksheets[index]
            .pivots
            .get_or_insert_with(Vec::new)
            .push(pivot);
    }
}

/// Parses every pivot table in the package, in zip entry order.
pub fn extract_pivots(bytes: &[u8]) -> Result<Vec<PivotTable>, String> {
    let files = read_entries(bytes)?;
    let workbook = files
        .get("xl/workbook.xml")
        .ok_or_else(|| "missing xl/workbook.xml".to_string())?;
    let rels = files
        .get("xl/_rels/workbook.xml.rels")
        .map(|xml| parse_relationships(xml))
        .unwrap_or_default();
    let rels_by_id: HashMap<String, super::xlsx_pivots_xml::Relationship> = rels
        .into_iter()
        .map(|relationship| (relationship.id.clone(), relationship))
        .collect();

    let sheets = sheet_parts(workbook, &rels_by_id);
    let caches = cache_parts(workbook, &rels_by_id);
    let owners = pivot_owners(&files);
    let table_ranges = table_sources(&files);

    let mut pivots = Vec::new();
    for (path, data) in &files {
        if !(path.starts_with("xl/pivotTables/") && path.ends_with(".xml")) {
            continue;
        }
        let Some(definition) = parse_definition(data) else {
            log::debug!("pivot part {path} is not a pivot table definition; skipped");
            continue;
        };
        let cache_part = definition
            .cache_id
            .and_then(|cache_id| caches.get(&cache_id));
        let cache = cache_part
            .and_then(|part| files.get(part))
            .and_then(|xml| parse_cache(xml));
        let records = cache_part
            .map(|part| cache_has_records(&files, part))
            .unwrap_or(false);

        let owner = owners
            .get(path)
            .and_then(|sheet_part| sheets.get(sheet_part));
        let source = build_source(
            &definition,
            cache.as_ref(),
            cache_part.is_some(),
            records,
            &sheets,
            &table_ranges,
        );
        let fields = build_fields(&definition, cache.as_ref());

        pivots.push(PivotTable {
            name: definition.name.unwrap_or_else(|| {
                path.rsplit('/')
                    .next()
                    .unwrap_or("PivotTable")
                    .trim_end_matches(".xml")
                    .to_string()
            }),
            worksheet_index: owner.map(|sheet| sheet.index),
            worksheet_name: owner.map(|sheet| sheet.name.clone()),
            location: definition.location,
            source,
            fields,
            parts: retained_parts(path, data),
        });
    }
    Ok(pivots)
}

/// Resolves the cache source into the model, flagging lost sources explicitly.
fn build_source(
    definition: &super::xlsx_pivots_xml::PivotDefinition,
    cache: Option<&CacheInfo>,
    cache_present: bool,
    has_records: bool,
    sheets: &HashMap<String, SheetRef>,
    table_ranges: &HashMap<String, (String, String)>,
) -> PivotSource {
    let mut source = PivotSource {
        cache_id: definition.cache_id,
        sheet: None,
        range: None,
        status: PivotSourceStatus::MissingCache,
        cache_definition: cache_present,
        cache_records: has_records && cache_present,
        grouped: false,
    };
    let Some(cache) = cache else {
        return source;
    };
    source.sheet = cache.sheet.clone();
    source.range = cache.range.clone();
    if (source.sheet.is_none() || source.range.is_none()) && cache.table_name.is_some() {
        let table = cache
            .table_name
            .as_deref()
            .map(str::to_ascii_lowercase)
            .and_then(|name| table_ranges.get(&name));
        if let Some((worksheet_part, range)) = table {
            if let Some(known) = sheets.get(worksheet_part) {
                source.sheet.get_or_insert_with(|| known.name.clone());
                source.range.get_or_insert_with(|| range.clone());
            }
        }
    }
    source.grouped = cache.grouped;
    source.status = if cache.external {
        PivotSourceStatus::External
    } else {
        match (&source.sheet, &source.range) {
            (Some(sheet), Some(_)) if sheets.values().any(|known| known.name == *sheet) => {
                PivotSourceStatus::Ok
            }
            (Some(_), Some(_)) => PivotSourceStatus::MissingSheet,
            _ => PivotSourceStatus::MissingRange,
        }
    };
    source
}

/// Flattens field placement + cache names + data aggregations into the model.
fn build_fields(
    definition: &super::xlsx_pivots_xml::PivotDefinition,
    cache: Option<&CacheInfo>,
) -> Vec<PivotField> {
    let names = cache.map(|cache| cache.field_names.as_slice());
    let name_of = |index: u32| -> Option<String> {
        names.and_then(|names| names.get(index as usize)).cloned()
    };
    let mut fields = Vec::new();
    for (axis, indexes) in [
        (PivotAxis::Row, &definition.row_fields),
        (PivotAxis::Column, &definition.column_fields),
        (PivotAxis::Page, &definition.page_fields),
    ] {
        for index in indexes {
            fields.push(PivotField {
                axis,
                index: *index,
                name: name_of(*index),
                aggregation: None,
            });
        }
    }
    for data_field in &definition.data_fields {
        fields.push(PivotField {
            axis: PivotAxis::Data,
            index: data_field.index,
            name: data_field
                .name
                .clone()
                .or_else(|| name_of(data_field.index)),
            aggregation: Some(data_field.aggregation),
        });
    }
    fields
}

/// Keeps the definition XML verbatim when it fits the model budget. An
/// oversized definition still leaves a path-only marker so the preserve save
/// path never mistakes an existing native pivot for a newly created one.
fn retained_parts(path: &str, data: &[u8]) -> Vec<PivotPart> {
    let xml = if data.len() > MAX_DEFINITION_BYTES {
        log::warn!(
            "pivot definition {path} ({} bytes) exceeds the model budget; kept in the package only",
            data.len()
        );
        String::new()
    } else {
        String::from_utf8_lossy(data).into_owned()
    };
    vec![PivotPart {
        path: path.to_string(),
        xml,
    }]
}

/// True when the cache's relationships point at an existing records part.
fn cache_has_records(files: &HashMap<String, Vec<u8>>, cache_part: &str) -> bool {
    let Some(file) = cache_part.rsplit('/').next() else {
        return false;
    };
    let rels_path = format!("xl/pivotCache/_rels/{file}.rels");
    let Some(rels) = files.get(&rels_path) else {
        return false;
    };
    parse_relationships(rels).into_iter().any(|relationship| {
        !relationship.external
            && relationship.kind.ends_with("/pivotCacheRecords")
            && normalize_path("xl/pivotCache", &relationship.target)
                .map(|part| files.contains_key(&part))
                .unwrap_or(false)
    })
}

fn read_entries(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("open xlsx zip: {error}"))?;
    let mut files = HashMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("read zip entry {index}: {error}"))?;
        let name = entry
            .name()
            .map(|name| name.to_string())
            .unwrap_or_default();
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|error| format!("read zip entry {name}: {error}"))?;
        files.insert(name, data);
    }
    Ok(files)
}

/// Maps each worksheet part path to its document position and sheet name.
/// Chart/dialog/macro sheet relationships are not worksheets and are skipped
/// so they are never misclassified as grid sheets (#4254).
fn sheet_parts(
    workbook: &[u8],
    rels: &HashMap<String, super::xlsx_pivots_xml::Relationship>,
) -> HashMap<String, SheetRef> {
    let mut sheets = HashMap::new();
    let mut worksheet_index = 0usize;
    for (name, rid) in sheet_entries(workbook) {
        let Some(relationship) = rels.get(&rid) else {
            continue;
        };
        if relationship.external || !relationship.kind.ends_with("/worksheet") {
            continue;
        }
        let Some(part) = normalize_path("xl", &relationship.target) else {
            continue;
        };
        sheets.insert(
            part,
            SheetRef {
                index: worksheet_index,
                name,
            },
        );
        worksheet_index += 1;
    }
    sheets
}

/// Maps each `cacheId` to its `pivotCacheDefinition` part path.
fn cache_parts(
    workbook: &[u8],
    rels: &HashMap<String, super::xlsx_pivots_xml::Relationship>,
) -> HashMap<u32, String> {
    let mut caches = HashMap::new();
    for (cache_id, rid) in cache_entries(workbook) {
        let Some(relationship) = rels.get(&rid) else {
            continue;
        };
        if relationship.external || !relationship.kind.ends_with("/pivotCacheDefinition") {
            continue;
        }
        if let Some(part) = normalize_path("xl", &relationship.target) {
            caches.insert(cache_id, part);
        }
    }
    caches
}

/// Reverse map: pivot definition part -> worksheet part that anchors it.
fn pivot_owners(files: &HashMap<String, Vec<u8>>) -> HashMap<String, String> {
    let mut owners = HashMap::new();
    for (name, data) in files {
        let Some(stem) = name
            .strip_prefix("xl/worksheets/_rels/")
            .and_then(|rest| rest.strip_suffix(".rels"))
        else {
            continue;
        };
        let sheet_part = format!("xl/worksheets/{stem}");
        for relationship in parse_relationships(data) {
            if !relationship.kind.ends_with("/pivotTable") || relationship.external {
                continue;
            }
            if let Some(target) = normalize_path("xl/worksheets", &relationship.target) {
                owners.insert(target, sheet_part.clone());
            }
        }
    }
    owners
}

/// Collects `(name, r:id)` pairs of `<sheet>` elements in document order.
fn sheet_entries(workbook: &[u8]) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let mut reader = quick_xml::Reader::from_reader(workbook);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(ref element))
            | Ok(quick_xml::events::Event::Empty(ref element)) => {
                if local_name(element.name().as_ref()) != "sheet" {
                    buf.clear();
                    continue;
                }
                let mut name = None;
                let mut rid = None;
                for attribute in element.attributes().flatten() {
                    let key = local_name(attribute.key.as_ref());
                    let value = attribute
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map(|value| value.into_owned())
                        .unwrap_or_else(|_| attribute.value.to_string());
                    match key {
                        "name" => name = Some(value),
                        "id" => rid = Some(value),
                        _ => {}
                    }
                }
                if let (Some(name), Some(rid)) = (name, rid) {
                    entries.push((name, rid));
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    entries
}

/// Collects `(cacheId, r:id)` pairs of `<pivotCache>` elements.
fn cache_entries(workbook: &[u8]) -> Vec<(u32, String)> {
    let mut entries = Vec::new();
    let mut reader = quick_xml::Reader::from_reader(workbook);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(ref element))
            | Ok(quick_xml::events::Event::Empty(ref element)) => {
                if local_name(element.name().as_ref()) != "pivotCache" {
                    buf.clear();
                    continue;
                }
                let mut cache_id = None;
                let mut rid = None;
                for attribute in element.attributes().flatten() {
                    let key = local_name(attribute.key.as_ref());
                    let value = attribute
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map(|value| value.into_owned())
                        .unwrap_or_else(|_| attribute.value.to_string());
                    match key {
                        "cacheId" => cache_id = value.trim().parse::<u32>().ok(),
                        "id" => rid = Some(value),
                        _ => {}
                    }
                }
                if let (Some(cache_id), Some(rid)) = (cache_id, rid) {
                    entries.push((cache_id, rid));
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    entries
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}
