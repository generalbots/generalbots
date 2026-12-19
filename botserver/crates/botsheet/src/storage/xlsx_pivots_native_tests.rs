//! Native five-pivot / three-cache / chart-sheet preservation tests (#4254).
//!
//! The fixture mirrors the shape of Apache POI's WithChartSheet.xlsx: six grid
//! worksheets plus Chart2, five PivotTable parts, three shared cache
//! definition/record pairs (cache IDs 0, 1 and 2) and a chart-sheet drawing.

use super::xlsx_pivots::extract_pivots;
use super::xlsx_pivots_native_fixture::{entry, named_table_fixture, native_fixture, parts, text};
use super::xlsx_pivots_xml::{normalize_path, parse_definition, parse_relationships};
use crate::storage::import::import_spreadsheet_bytes_with_report;
use crate::storage::{import_spreadsheet_bytes, produce_xlsx, XlsxPlan};
use botsheet_core::types::{
    PivotAggregation, PivotAxis, PivotSourceStatus, PivotTable, Spreadsheet,
};
use std::collections::{HashMap, HashSet};

fn pivot<'a>(sheet: &'a Spreadsheet, name: &str) -> &'a PivotTable {
    sheet
        .worksheets
        .iter()
        .flat_map(|worksheet| worksheet.pivots.iter().flatten())
        .find(|pivot| pivot.name == name)
        .unwrap_or_else(|| panic!("missing pivot {name}"))
}

fn names(pivot: &PivotTable, axis: PivotAxis) -> Vec<Option<String>> {
    pivot
        .fields_on(axis)
        .map(|field| field.name.clone())
        .collect()
}

fn owner_base(owner: &str) -> &str {
    owner.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

fn r_ids(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("r:id=\"") {
        rest = &rest[start + 6..];
        if let Some(end) = rest.find('"') {
            out.push(rest[..end].to_string());
            rest = &rest[end + 1..];
        }
    }
    out
}

fn validate_links(parts: &[(String, Vec<u8>)]) -> Result<(), String> {
    let names: HashSet<String> = parts.iter().map(|(name, _)| name.clone()).collect();
    let mut incoming: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for (path, data) in parts {
        let Some(owner) = rel_owner(path) else {
            continue;
        };
        let base = owner_base(&owner);
        for relationship in parse_relationships(data) {
            if relationship.external {
                continue;
            }
            let target = normalize_path(base, &relationship.target)
                .ok_or_else(|| format!("unresolvable {path} target {}", relationship.target))?;
            if !names.contains(&target) {
                return Err(format!("dangling relationship {owner} -> {target}"));
            }
            incoming
                .entry(target)
                .or_default()
                .push((owner.clone(), relationship.kind));
        }
    }
    let from_owner = |target: &str, owner_prefix: &str, suffix: &str| {
        incoming.get(target).is_some_and(|links| {
            links
                .iter()
                .any(|(owner, kind)| owner == owner_prefix && kind.ends_with(suffix))
        })
    };
    let anywhere = |target: &str, prefix: &str, suffix: &str| {
        incoming.get(target).is_some_and(|links| {
            links
                .iter()
                .any(|(owner, kind)| owner.starts_with(prefix) && kind.ends_with(suffix))
        })
    };
    for (name, _) in parts {
        if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
            if !from_owner(name, "xl/workbook.xml", "/worksheet") {
                return Err(format!("worksheet {name} is not linked from workbook.xml"));
            }
        }
        if name.starts_with("xl/chartsheets/") && name.ends_with(".xml") && !name.contains("/_rels/") {
            if !from_owner(name, "xl/workbook.xml", "/chartsheet") {
                return Err(format!("chartsheet {name} is not linked by /chartsheet relationship"));
            }
            if incoming
                .get(name)
                .is_some_and(|links| links.iter().any(|(_, kind)| kind.ends_with("/worksheet")))
            {
                return Err(format!("chartsheet {name} is misclassified as a worksheet"));
            }
        }
        if name.starts_with("xl/pivotTables/") && name.ends_with(".xml") {
            if !anywhere(name, "xl/worksheets/", "/pivotTable") {
                return Err(format!("pivot part {name} has no worksheet owner"));
            }
            let definition = parse_definition(entry(parts, name))
                .ok_or_else(|| format!("pivot part {name} is not parseable"))?;
            let cache_id = definition
                .cache_id
                .ok_or_else(|| format!("pivot part {name} lacks cacheId"))?;
            let workbook = text(parts, "xl/workbook.xml");
            if !workbook.contains(&format!(r#"<pivotCache cacheId="{cache_id}""#)) {
                return Err(format!("pivot {name} cacheId={cache_id} has no workbook cache"));
            }
        }
        if name.starts_with("xl/pivotCache/pivotCacheDefinition") && name.ends_with(".xml") {
            if !from_owner(name, "xl/workbook.xml", "/pivotCacheDefinition") {
                return Err(format!("cache definition {name} is not linked from workbook.xml"));
            }
        }
        if name.starts_with("xl/pivotCache/pivotCacheRecords") && name.ends_with(".xml") {
            if !anywhere(name, "xl/pivotCache/", "/pivotCacheRecords") {
                return Err(format!("cache records {name} have no cache relationship"));
            }
        }
        if name.starts_with("xl/charts/chart") && name.ends_with(".xml") {
            if !anywhere(name, "xl/drawings/", "/chart") {
                return Err(format!("chart part {name} has no drawing relationship"));
            }
        }
    }
    let workbook = text(parts, "xl/workbook.xml");
    let referenced: HashSet<String> = r_ids(&workbook).into_iter().collect();
    let workbook_rels = parse_relationships(entry(parts, "xl/_rels/workbook.xml.rels"));
    for relationship in &workbook_rels {
        if relationship.kind.ends_with("/worksheet")
            || relationship.kind.ends_with("/chartsheet")
            || relationship.kind.ends_with("/pivotCacheDefinition")
        {
            if !referenced.contains(&relationship.id) {
                return Err(format!(
                    "workbook relationship {} is not referenced from workbook.xml",
                    relationship.id
                ));
            }
        }
    }
    for rid in &referenced {
        if !workbook_rels.iter().any(|relationship| relationship.id == *rid) {
            return Err(format!("workbook.xml references missing relationship {rid}"));
        }
    }
    Ok(())
}

fn rel_owner(rels: &str) -> Option<String> {
    let (dir, file) = rels.rsplit_once('/')?;
    let file = file.strip_suffix(".rels")?;
    if dir == "_rels" {
        return Some(file.to_string());
    }
    let parent = dir.strip_suffix("/_rels")?;
    Some(format!("{parent}/{file}"))
}

fn protected_parts(parts: &[(String, Vec<u8>)]) -> Vec<String> {
    parts
        .iter()
        .map(|(name, _)| name.clone())
        .filter(|name| {
            name.starts_with("xl/pivotTables/")
                || name.starts_with("xl/pivotCache/")
                || name.starts_with("xl/chartsheets/")
                || name.starts_with("xl/charts/")
                || name.starts_with("xl/drawings/")
                || name == "xl/workbook.xml"
                || name == "xl/_rels/workbook.xml.rels"
                || name == "[Content_Types].xml"
        })
        .collect()
}

#[test]
fn skipped_extraction_still_preserves_the_malformed_pivot_part() {
    let package = super::xlsx_pivots_native_fixture::broken_pivot_fixture();
    let source = parts(&package);
    let (sheet, _) =
        import_spreadsheet_bytes_with_report(&package, "broken.xlsx", "owner").expect("import");
    assert_eq!(
        sheet
            .worksheets
            .iter()
            .flat_map(|worksheet| worksheet.pivots.iter().flatten())
            .count(),
        4,
        "the malformed fifth pivot is skipped by extraction"
    );
    let mut edited = import_spreadsheet_bytes(&package, "broken.xlsx", "owner").expect("import");
    let mut cell = crate::types::CellData::default();
    cell.value = Some("audit-01".to_string());
    cell.typed = Some(botsheet_core::engine::value::CellValue::Text(
        "audit-01".to_string(),
    ));
    edited.worksheets[0].data.insert("19,9".to_string(), cell);
    let produced = produce_xlsx(&edited).expect("save");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    let saved = parts(&produced.bytes);
    assert_eq!(
        entry(&saved, "xl/pivotTables/pivotTable5.xml"),
        entry(&source, "xl/pivotTables/pivotTable5.xml"),
        "a skipped pivot part must stay in the package byte-identical"
    );
    for name in protected_parts(&source) {
        assert_eq!(entry(&saved, &name), entry(&source, &name), "{name}");
    }
}

#[test]
fn five_native_pivots_three_shared_caches_and_chart_sheet_are_extracted() {
    let package = native_fixture();
    let (sheet, report) =
        import_spreadsheet_bytes_with_report(&package, "native.xlsx", "owner").expect("import");
    let sheet_names: Vec<&str> = sheet.worksheets.iter().map(|ws| ws.name.as_str()).collect();
    assert_eq!(
        sheet_names,
        vec!["Sheet1", "Sheet2", "Sheet3", "Sheet4", "Sheet5", "Sheet6"],
        "Chart2 must stay a chart sheet, never a blank worksheet"
    );
    let pivots = extract_pivots(&package).expect("extract");
    assert_eq!(pivots.len(), 5);
    let expected = [
        ("PivotTable1", "Sheet2", 1usize, 0u32, false),
        ("PivotTable2", "Sheet3", 2, 0, false),
        ("PivotTable3", "Sheet4", 3, 0, false),
        ("PivotTable4", "Sheet5", 4, 2, false),
        ("PivotTable5", "Sheet6", 5, 1, true),
    ];
    for (name, worksheet, index, cache_id, grouped) in expected {
        let pivot = pivot(&sheet, name);
        assert_eq!(pivot.worksheet_name.as_deref(), Some(worksheet), "{name}");
        assert_eq!(pivot.worksheet_index, Some(index), "{name}");
        assert_eq!(pivot.source.cache_id, Some(cache_id), "{name}");
        assert_eq!(pivot.source.sheet.as_deref(), Some("Sheet1"), "{name}");
        assert_eq!(pivot.source.range.as_deref(), Some("A1:D13"), "{name}");
        assert_eq!(pivot.source.status, PivotSourceStatus::Ok, "{name}");
        assert!(pivot.source.cache_definition, "{name}");
        assert!(pivot.source.cache_records, "{name}");
        assert_eq!(pivot.source.grouped, grouped, "{name}");
        let extracted = pivots
            .iter()
            .find(|candidate| candidate.name == name)
            .unwrap_or_else(|| panic!("missing extracted {name}"));
        assert_eq!(extracted.worksheet_index, Some(index), "{name}");
    }
    let p1 = pivot(&sheet, "PivotTable1");
    assert_eq!(names(p1, PivotAxis::Row), vec![Some("Category".to_string())]);
    assert_eq!(names(p1, PivotAxis::Page), vec![Some("Region".to_string())]);
    assert_eq!(
        names(p1, PivotAxis::Data),
        vec![
            Some("Sum of Cost".to_string()),
            Some("Sum of Revenue".to_string())
        ]
    );
    let data: Vec<_> = p1.fields_on(PivotAxis::Data).collect();
    assert_eq!(data[0].aggregation, Some(PivotAggregation::Sum));
    assert_eq!(data[1].index, 2);
    assert!(p1.parts[0].xml.contains(r#"<item x="1"/>"#));
    assert!(p1.parts[0].xml.contains(r#"item="0""#));
    let p2 = pivot(&sheet, "PivotTable2");
    assert_eq!(names(p2, PivotAxis::Row), vec![Some("Region".to_string())]);
    assert_eq!(names(p2, PivotAxis::Column), vec![Some("Category".to_string())]);
    assert_eq!(names(p2, PivotAxis::Page), vec![Some("Revenue".to_string())]);
    let p5 = pivot(&sheet, "PivotTable5");
    assert_eq!(
        names(p5, PivotAxis::Column),
        vec![Some("Cost".to_string())]
    );
    assert_eq!(
        names(p5, PivotAxis::Data),
        vec![Some("Sum of Revenue".to_string())]
    );
    assert_eq!(p5.fields_on(PivotAxis::Data).next().map(|f| f.index), Some(2));
    let report = report.expect("report").pivots.expect("pivot report");
    assert_eq!(report.pivots, 5);
}

#[test]
fn unrelated_edit_keeps_every_pivot_cache_and_chart_sheet_part_identical() {
    let package = native_fixture();
    let source = parts(&package);
    validate_links(&source).expect("source links");
    let mut sheet = import_spreadsheet_bytes(&package, "native.xlsx", "owner").expect("import");
    let mut cell = crate::types::CellData::default();
    cell.value = Some("audit-01".to_string());
    cell.typed = Some(botsheet_core::engine::value::CellValue::Text(
        "audit-01".to_string(),
    ));
    sheet.worksheets[0].data.insert("19,9".to_string(), cell);
    let produced = produce_xlsx(&sheet).expect("save");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    let saved = parts(&produced.bytes);
    let protected = protected_parts(&source);
    assert_eq!(
        protected
            .iter()
            .filter(|name| name.starts_with("xl/pivotTables/"))
            .count(),
        5
    );
    assert_eq!(
        protected
            .iter()
            .filter(|name| name.starts_with("xl/pivotCache/pivotCacheDefinition"))
            .count(),
        3
    );
    assert_eq!(
        protected
            .iter()
            .filter(|name| name.starts_with("xl/pivotCache/pivotCacheRecords"))
            .count(),
        3
    );
    for name in &protected {
        assert_eq!(
            entry(&saved, name),
            entry(&source, name),
            "{name} must survive an unrelated edit byte-identical"
        );
    }
    validate_links(&saved).expect("saved links");
    assert!(text(&saved, "xl/worksheets/sheet1.xml").contains("audit-01"));
}

#[test]
fn source_edit_marks_all_three_local_caches_pending_without_touching_pivots() {
    let package = native_fixture();
    let source = parts(&package);
    let mut sheet = import_spreadsheet_bytes(&package, "native.xlsx", "owner").expect("import");
    let cell = sheet.worksheets[0]
        .data
        .get_mut("1,2")
        .expect("Sheet1!C2 exists");
    cell.value = Some("889018".to_string());
    cell.typed = Some(botsheet_core::engine::value::CellValue::Number(889018.0));
    let produced = produce_xlsx(&sheet).expect("save");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    let saved = parts(&produced.bytes);
    for index in 1..=3 {
        let name = format!("xl/pivotCache/pivotCacheDefinition{index}.xml");
        let xml = text(&saved, &name);
        assert!(xml.contains(r#"refreshOnLoad="1""#), "{name}: {xml}");
        assert!(xml.contains(r#"<worksheetSource ref="A1:D13" sheet="Sheet1"/>"#));
        assert_eq!(
            xml.matches(r#"refreshOnLoad="1""#).count(),
            1,
            "{name} must carry one pending marker"
        );
        if index == 2 {
            assert!(xml.contains(r#"<cacheField name="Date">"#));
        }
        assert_ne!(entry(&saved, &name), entry(&source, &name));
    }
    for name in protected_parts(&source) {
        if name.starts_with("xl/pivotCache/pivotCacheDefinition") {
            continue;
        }
        assert_eq!(
            entry(&saved, &name),
            entry(&source, &name),
            "{name} must stay untouched on a source edit"
        );
    }
    assert!(text(&saved, "xl/worksheets/sheet1.xml").contains("889018"));
    validate_links(&saved).expect("saved links");

    let reloaded = import_spreadsheet_bytes(&produced.bytes, "native.xlsx", "owner")
        .expect("reopen saved");
    let second = produce_xlsx(&reloaded).expect("second save");
    assert_eq!(second.plan, XlsxPlan::Preserve);
    let saved_again = parts(&second.bytes);
    for index in 1..=3 {
        let name = format!("xl/pivotCache/pivotCacheDefinition{index}.xml");
        assert_eq!(
            text(&saved_again, &name).matches(r#"refreshOnLoad="1""#).count(),
            1,
            "second save must not duplicate the pending marker"
        );
        assert_eq!(entry(&saved_again, &name), entry(&saved, &name));
    }
    for name in protected_parts(&source) {
        assert_eq!(entry(&saved_again, &name), entry(&saved, &name));
    }
}

#[test]
fn named_table_source_stays_a_table_while_range_source_stays_a_range() {
    let package = named_table_fixture();
    let source = parts(&package);
    validate_links(&source).expect("named links");
    let (sheet, _) =
        import_spreadsheet_bytes_with_report(&package, "sample.xlsx", "owner").expect("import");
    let table_pivot = pivot(&sheet, "PivotTableTable");
    assert_eq!(table_pivot.source.sheet.as_deref(), Some("Sheet1"));
    assert_eq!(table_pivot.source.range.as_deref(), Some("A1:D13"));
    assert_eq!(table_pivot.source.status, PivotSourceStatus::Ok);
    let range_pivot = pivot(&sheet, "PivotTableRange");
    assert_eq!(range_pivot.source.range.as_deref(), Some("A1:D13"));

    let mut edited = import_spreadsheet_bytes(&package, "sample.xlsx", "owner").expect("import");
    let cell = edited.worksheets[0]
        .data
        .get_mut("1,2")
        .expect("Sheet1!C2 exists");
    cell.value = Some("889018".to_string());
    cell.typed = Some(botsheet_core::engine::value::CellValue::Number(889018.0));
    let produced = produce_xlsx(&edited).expect("save");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    let saved = parts(&produced.bytes);
    assert!(
        text(&saved, "xl/pivotCache/pivotCacheDefinition1.xml")
            .contains(r#"<worksheetSource name="ExpenseTable"/>"#),
        "named table source must stay a table"
    );
    assert!(
        text(&saved, "xl/pivotCache/pivotCacheDefinition2.xml")
            .contains(r#"<worksheetSource ref="A1:D13" sheet="Sheet1"/>"#),
        "range source must stay a range"
    );
    for index in 1..=2 {
        let xml = text(&saved, &format!("xl/pivotCache/pivotCacheDefinition{index}.xml"));
        assert!(xml.contains(r#"refreshOnLoad="1""#), "{xml}");
    }
    assert_eq!(
        entry(&saved, "xl/tables/table1.xml"),
        entry(&source, "xl/tables/table1.xml")
    );
    validate_links(&saved).expect("saved named links");
}
