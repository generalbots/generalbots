//! Pivot fixture round-trip tests (#3192).
//!
//! The fixture is a hand-built OOXML package with a real pivot table part, a
//! pivot cache definition and the workbook/worksheet relationships that link
//! them — the same shape Excel writes, reduced to the parts the model reads.

use super::xlsx_pivots::extract_pivots;
use crate::storage::import::import_spreadsheet_bytes_with_report;
use crate::storage::{import_spreadsheet_bytes, produce_xlsx, XlsxPlan};
use botsheet_core::types::{
    PivotAggregation, PivotAxis, PivotFeature, PivotFidelity, PivotSourceStatus,
};
use std::io::{Cursor, Read, Write};

fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(|name| name.to_string()).unwrap_or_default();
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read");
        out.push((name, content));
    }
    out
}

fn entry<'a>(parts: &'a [(String, Vec<u8>)], name: &str) -> &'a [u8] {
    parts
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    r#"<Override PartName="/xl/pivotTables/pivotTable1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml"/>"#,
    r#"<Override PartName="/xl/pivotCache/pivotCacheDefinition7.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml"/>"#,
    r#"</Types>"#
);

const PACKAGE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"</Relationships>"#
);

const WORKBOOK: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<sheets>"#,
    r#"<sheet name="Data" sheetId="1" r:id="rId1"/>"#,
    r#"<sheet name="Summary" sheetId="2" r:id="rId2"/>"#,
    r#"</sheets>"#,
    r#"<pivotCaches><pivotCache cacheId="7" r:id="rId3"/></pivotCaches>"#,
    r#"</workbook>"#
);

const WORKBOOK_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition" Target="pivotCache/pivotCacheDefinition7.xml"/>"#,
    r#"</Relationships>"#
);

const DATA_SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c></row>"#,
    r#"<row r="2"><c r="A2"><v>3</v></c><c r="B2"><v>4</v></c></row></sheetData>"#,
    r#"</worksheet>"#
);

const SUMMARY_SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<sheetData><row r="3"><c r="A3"><v>1</v></c><c r="B3"><v>9</v></c></row></sheetData>"#,
    r#"</worksheet>"#
);

const SUMMARY_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotTable" Target="../pivotTables/pivotTable1.xml"/>"#,
    r#"</Relationships>"#
);

const PIVOT_TABLE: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<pivotTableDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"name="PivotTable1" cacheId="7" dataCaption="Values">"#,
    r#"<location ref="A3:C10" firstHeaderRow="0" firstDataRow="1"/>"#,
    r#"<pivotFields count="4">"#,
    r#"<pivotField axis="axisRow"/><pivotField axis="axisCol"/>"#,
    r#"<pivotField dataField="1"/><pivotField axis="axisPage"/>"#,
    r#"</pivotFields>"#,
    r#"<rowFields count="1"><field x="0"/></rowFields>"#,
    r#"<colFields count="1"><field x="1"/></colFields>"#,
    r#"<pageFields count="1"><pageField fld="3" hier="-1"/></pageFields>"#,
    r#"<dataFields count="1">"#,
    r#"<dataField name="Sum of Amount" fld="2" baseField="0" subtotal="sum"/>"#,
    r#"</dataFields>"#,
    r#"<pivotTableStyleInfo name="PivotStyleLight16" showRowHeaders="1"/>"#,
    r#"</pivotTableDefinition>"#
);

fn cache_definition(source_sheet: &str) -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" recordCount="9">"#,
            r#"<cacheSource type="worksheet">"#,
            r#"<worksheetSource ref="A1:D10" sheet="{}"/>"#,
            r#"</cacheSource>"#,
            r#"<cacheFields count="4">"#,
            r#"<cacheField name="Region"/><cacheField name="Quarter"/>"#,
            r#"<cacheField name="Amount"/><cacheField name="Year"/>"#,
            r#"</cacheFields>"#,
            r#"</pivotCacheDefinition>"#
        ),
        source_sheet
    )
}

/// A package with a pivot table whose cache points at `source_sheet`.
fn pivot_package(source_sheet: &str) -> Vec<u8> {
    pivot_package_with_cache(cache_definition(source_sheet))
}

fn pivot_package_with_cache(cache: String) -> Vec<u8> {
    zip_with(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", PACKAGE_RELS.as_bytes()),
        ("xl/workbook.xml", WORKBOOK.as_bytes()),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
        ("xl/worksheets/sheet1.xml", DATA_SHEET.as_bytes()),
        ("xl/worksheets/sheet2.xml", SUMMARY_SHEET.as_bytes()),
        ("xl/worksheets/_rels/sheet2.xml.rels", SUMMARY_RELS.as_bytes()),
        ("xl/pivotTables/pivotTable1.xml", PIVOT_TABLE.as_bytes()),
        ("xl/pivotCache/pivotCacheDefinition7.xml", cache.as_bytes()),
        (
            "xl/pivotCache/_rels/pivotCacheDefinition7.xml.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheRecords" Target="pivotCacheRecords7.xml"/></Relationships>"#,
        ),
        (
            "xl/pivotCache/pivotCacheRecords7.xml",
            br#"<pivotCacheRecords count="0"/>"#,
        ),
        ("xl/styles.xml", br#"<styleSheet/>"#),
    ])
}

/// The pivot definition parses into the model: fields, aggregation and source.
#[test]
fn a_pivot_definition_round_trips_into_the_model() {
    let package = pivot_package("Data");
    let (sheet, report) =
        import_spreadsheet_bytes_with_report(&package, "pivot.xlsx", "owner").expect("import");

    assert_eq!(sheet.worksheets.len(), 2, "the workbook still opens");
    assert!(
        sheet.worksheets[0].pivots.is_none(),
        "the pivot belongs to Summary, not Data"
    );
    let pivots = sheet.worksheets[1].pivots.as_ref().expect("pivots");
    assert_eq!(pivots.len(), 1);
    let pivot = &pivots[0];
    assert_eq!(pivot.name, "PivotTable1");
    assert_eq!(pivot.worksheet_index, Some(1));
    assert_eq!(pivot.worksheet_name.as_deref(), Some("Summary"));
    assert_eq!(pivot.location.as_deref(), Some("A3:C10"));
    assert_eq!(pivot.source.sheet.as_deref(), Some("Data"));
    assert_eq!(pivot.source.range.as_deref(), Some("A1:D10"));
    assert_eq!(pivot.source.cache_id, Some(7));
    assert_eq!(pivot.source.status, PivotSourceStatus::Ok);

    let names = |axis| {
        pivot
            .fields_on(axis)
            .map(|field| field.name.clone().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(PivotAxis::Row), vec!["Region"]);
    assert_eq!(names(PivotAxis::Column), vec!["Quarter"]);
    assert_eq!(names(PivotAxis::Page), vec!["Year"]);
    let data: Vec<_> = pivot.fields_on(PivotAxis::Data).collect();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].index, 2);
    assert_eq!(data[0].name.as_deref(), Some("Sum of Amount"));
    assert_eq!(data[0].aggregation, Some(PivotAggregation::Sum));

    let report = report.expect("the import report names the pivot");
    assert_eq!(report.format, "xlsx");
    let pivots_report = report.pivots.as_ref().expect("pivot report");
    assert_eq!(pivots_report.pivots, 1);
    assert_eq!(
        pivots_report.fidelity(PivotFeature::DataFields),
        Some(PivotFidelity::Modelled)
    );
    assert_eq!(
        pivots_report.fidelity(PivotFeature::CacheDefinition),
        Some(PivotFidelity::Passthrough)
    );
    assert_eq!(pivots_report.badge(), "pivots:partial");
    assert!(report.summary().contains("pivots=1"));
}

/// The raw pivot parts survive a save byte-identical after an unrelated edit
/// outside the cache's source range (#4254).
#[test]
fn passthrough_parts_survive_a_save_byte_identical() {
    let package = pivot_package("Data");
    let mut sheet = import_spreadsheet_bytes(&package, "pivot.xlsx", "owner").expect("import");
    sheet.worksheets[0].data.insert(
        "1,4".to_string(),
        crate::types::CellData {
            value: Some("42".to_string()),
            typed: Some(botsheet_core::engine::value::CellValue::Number(42.0)),
            formula: None,
            style: None,
            format: None,
            note: None,
            locked: None,
            has_comment: None,
            array_formula_id: None,
        },
    );

    let produced = produce_xlsx(&sheet).expect("save");
    assert_eq!(produced.plan, XlsxPlan::Preserve);

    let source = parts(&package);
    let saved = parts(&produced.bytes);
    assert_eq!(
        entry(&saved, "xl/pivotTables/pivotTable1.xml"),
        entry(&source, "xl/pivotTables/pivotTable1.xml"),
        "the pivot definition must be copied byte-for-byte"
    );
    assert_eq!(
        entry(&saved, "xl/pivotCache/pivotCacheDefinition7.xml"),
        entry(&source, "xl/pivotCache/pivotCacheDefinition7.xml"),
        "the pivot cache must be copied byte-for-byte"
    );
    assert_eq!(
        entry(&saved, "xl/pivotCache/pivotCacheRecords7.xml"),
        entry(&source, "xl/pivotCache/pivotCacheRecords7.xml")
    );
}

/// A pivot whose source sheet is gone is reported, and the workbook still opens.
#[test]
fn a_dangling_source_is_reported_and_the_sheet_still_opens() {
    let package = pivot_package("Gone");
    let (sheet, report) =
        import_spreadsheet_bytes_with_report(&package, "dangling.xlsx", "owner").expect("import");

    assert_eq!(sheet.worksheets.len(), 2, "the sheet still opens");
    let pivot = &sheet.worksheets[1].pivots.as_ref().expect("pivots")[0];
    assert_eq!(pivot.source.sheet.as_deref(), Some("Gone"));
    assert_eq!(pivot.source.status, PivotSourceStatus::MissingSheet);
    assert!(pivot.is_degraded());

    let pivots_report = report.expect("report").pivots.expect("pivot report");
    assert!(pivots_report.is_degraded());
    assert_eq!(pivots_report.badge(), "pivots:degraded");
    assert_eq!(
        pivots_report.fidelity(PivotFeature::SourceRange),
        Some(PivotFidelity::Missing)
    );
    assert_eq!(pivots_report.warnings.len(), 1);
    assert!(pivots_report.warnings[0].contains("PivotTable1"));
    assert!(pivots_report.warnings[0].contains("Gone"));
}

/// #4838 — an imported cache whose source range changed cannot be refreshed
/// by the offline preserve path, so export refuses instead of writing stale
/// records; an external/OLAP imported cache is refused for the same reason.
#[test]
fn imported_unrefreshable_pivot_cache_edits_are_refused_on_preserve_export() {
    let package = pivot_package("Data");
    let mut sheet =
        import_spreadsheet_bytes(&package, "pivot.xlsx", "owner").expect("import");
    sheet.worksheets[0].data.insert(
        "1,0".to_string(),
        crate::types::CellData {
            value: Some("99".to_string()),
            typed: Some(botsheet_core::engine::value::CellValue::Number(99.0)),
            ..crate::types::CellData::default()
        },
    );
    let error = produce_xlsx(&sheet).expect_err("imported cache source edit must refuse");
    assert!(error.contains("pivot cache"), "{error}");
    assert!(error.contains("offline"), "{error}");
    assert!(error.contains("stale"), "{error}");

    let external = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" recordCount="9"><cacheSource type="external"><worksheetSource ref="A1:D10" sheet="Data"/></cacheSource><cacheFields count="1"><cacheField name="Region"/></cacheFields></pivotCacheDefinition>"#.to_string();
    let package = pivot_package_with_cache(external);
    let mut sheet =
        import_spreadsheet_bytes(&package, "external.xlsx", "owner").expect("import");
    assert_eq!(
        sheet.worksheets[1].pivots.as_ref().expect("pivots")[0]
            .source
            .status,
        PivotSourceStatus::External
    );
    sheet.worksheets[0].data.insert(
        "1,0".to_string(),
        crate::types::CellData {
            value: Some("99".to_string()),
            typed: Some(botsheet_core::engine::value::CellValue::Number(99.0)),
            ..crate::types::CellData::default()
        },
    );
    let error = produce_xlsx(&sheet).expect_err("external imported cache must refuse");
    assert!(error.contains("cannot be verified offline"), "{error}");
}

/// A workbook without pivots returns no pivot report at all.
#[test]
fn a_workbook_without_pivots_carries_no_pivot_report() {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    workbook
        .add_worksheet()
        .write_string(0, 0, "Item")
        .expect("write");
    let bytes = workbook.save_to_buffer().expect("save");
    let (sheet, report) =
        import_spreadsheet_bytes_with_report(&bytes, "plain.xlsx", "owner").expect("import");
    assert!(sheet.worksheets[0].pivots.is_none());
    assert!(report.is_none(), "nothing to report without pivots");
}

/// Extraction is tolerant: a package without pivot parts yields none, and an
/// unreadable package is an error the caller downgrades to a debug log.
#[test]
fn extraction_is_tolerant_of_missing_and_broken_parts() {
    let plain = zip_with(&[("xl/workbook.xml", br#"<workbook><sheets/></workbook>"#)]);
    assert!(extract_pivots(&plain).expect("extract").is_empty());

    let broken = zip_with(&[(
        "xl/workbook.xml",
        br#"<workbook><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
    )]);
    assert!(extract_pivots(&broken).expect("extract").is_empty());
    assert!(extract_pivots(b"not a zip").is_err());
}
