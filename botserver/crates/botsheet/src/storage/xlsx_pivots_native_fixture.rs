//! Synthetic WithChartSheet-shaped package for native pivot tests (#4254).
//!
//! Six grid worksheets plus Chart2, five PivotTable parts, three shared cache
//! definition/record pairs (cache IDs 0, 1 and 2) and a chart-sheet drawing.

use std::io::{Cursor, Read, Write};

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rel(id: &str, kind: &str, target: &str) -> String {
    format!(r#"<Relationship Id="{id}" Type="{REL}{kind}" Target="{target}"/>"#)
}

fn rels(entries: &[String]) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
        entries.concat()
    )
}

fn zip_with(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(name.as_str(), options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

pub(super) fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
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

pub(super) fn entry<'a>(parts: &'a [(String, Vec<u8>)], name: &str) -> &'a [u8] {
    parts
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

pub(super) fn text(parts: &[(String, Vec<u8>)], name: &str) -> String {
    String::from_utf8_lossy(entry(parts, name)).into_owned()
}

fn sheet_xml(cells: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{cells}</sheetData></worksheet>"#
    )
    .into_bytes()
}

fn axis_fields(container: &str, values: &[u32]) -> String {
    if values.is_empty() {
        return String::new();
    }
    let body = values
        .iter()
        .map(|value| format!(r#"<field x="{value}"/>"#))
        .collect::<String>();
    format!(r#"<{container} count="{}">{body}</{container}>"#, values.len())
}

fn pivot_xml(
    name: &str,
    cache_id: u32,
    rows: &[u32],
    cols: &[u32],
    pages: &[u32],
    data: &[(u32, &str)],
) -> String {
    let page_fields = if pages.is_empty() {
        String::new()
    } else {
        let body = pages
            .iter()
            .map(|value| format!(r#"<pageField fld="{value}" item="0" hier="-1"/>"#))
            .collect::<String>();
        format!(r#"<pageFields count="{}">{body}</pageFields>"#, pages.len())
    };
    let data_fields = data
        .iter()
        .map(|(index, caption)| {
            format!(
                r#"<dataField name="{caption}" fld="{index}" baseField="0" subtotal="sum"/>"#
            )
        })
        .collect::<String>();
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<pivotTableDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"name="{name}" cacheId="{cache_id}" dataCaption="Values">"#,
            r#"<location ref="A3:D10" firstHeaderRow="0" firstDataRow="1"/>"#,
            r#"<pivotFields count="5">"#,
            r#"<pivotField axis="axisPage" showAll="0"><items count="2"><item x="1"/><item x="2"/></items></pivotField>"#,
            r#"<pivotField showAll="0"/><pivotField showAll="0"/><pivotField showAll="0"/><pivotField showAll="0"/>"#,
            r#"</pivotFields>{rows}{cols}{pages}"#,
            r#"<dataFields count="{data_count}">{data}</dataFields>"#,
            r#"<pivotTableStyleInfo name="PivotStyleLight16" showRowHeaders="1"/>"#,
            r#"</pivotTableDefinition>"#
        ),
        name = name,
        cache_id = cache_id,
        rows = axis_fields("rowFields", rows),
        cols = axis_fields("colFields", cols),
        pages = page_fields,
        data_count = data.len(),
        data = data_fields
    )
}

fn cache_xml(fields: &[(&str, bool)]) -> Vec<u8> {
    let body = fields
        .iter()
        .map(|(name, grouped)| {
            if *grouped {
                format!(
                    r#"<cacheField name="{name}"><fieldGroup base="0"><rangePr groupBy="months"/></fieldGroup><sharedItems count="2"><s v="East"/><s v="West"/></sharedItems></cacheField>"#
                )
            } else {
                format!(
                    r#"<cacheField name="{name}"><sharedItems count="2"><s v="East"/><s v="West"/></sharedItems></cacheField>"#
                )
            }
        })
        .collect::<String>();
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" recordCount="12">"#,
            r#"<cacheSource type="worksheet"><worksheetSource ref="A1:D13" sheet="Sheet1"/></cacheSource>"#,
            r#"<cacheFields count="{}">{body}</cacheFields>"#,
            r#"</pivotCacheDefinition>"#
        ),
        fields.len(),
        body = body
    )
    .into_bytes()
}

fn records_xml() -> Vec<u8> {
    br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><pivotCacheRecords xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="12"><r><n v="889017"/><n v="1"/></r></pivotCacheRecords>"#.to_vec()
}

pub(super) fn native_fixture() -> Vec<u8> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    );
    for index in 1..=6 {
        types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
    }
    types.push_str(r#"<Override PartName="/xl/chartsheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml"/>"#);
    types.push_str(r#"<Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#);
    types.push_str(r#"<Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#);
    for index in 1..=5 {
        types.push_str(&format!(
            r#"<Override PartName="/xl/pivotTables/pivotTable{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml"/>"#
        ));
    }
    for index in 1..=3 {
        types.push_str(&format!(
            r#"<Override PartName="/xl/pivotCache/pivotCacheDefinition{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml"/><Override PartName="/xl/pivotCache/pivotCacheRecords{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml"/>"#
        ));
    }
    types.push_str("</Types>");
    entries.push(("[Content_Types].xml".into(), types.into_bytes()));
    entries.push((
        "_rels/.rels".into(),
        rels(&[rel("rId1", "/officeDocument", "xl/workbook.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/workbook.xml".into(),
        format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{REL}">"#,
                r#"<sheets>"#,
                r#"<sheet name="Sheet1" sheetId="1" r:id="rId1"/>"#,
                r#"<sheet name="Sheet2" sheetId="2" r:id="rId2"/>"#,
                r#"<sheet name="Sheet3" sheetId="3" r:id="rId3"/>"#,
                r#"<sheet name="Chart2" sheetId="7" r:id="rId4"/>"#,
                r#"<sheet name="Sheet4" sheetId="4" r:id="rId5"/>"#,
                r#"<sheet name="Sheet5" sheetId="5" r:id="rId6"/>"#,
                r#"<sheet name="Sheet6" sheetId="6" r:id="rId7"/>"#,
                r#"</sheets><pivotCaches>"#,
                r#"<pivotCache cacheId="0" r:id="rId8"/>"#,
                r#"<pivotCache cacheId="1" r:id="rId9"/>"#,
                r#"<pivotCache cacheId="2" r:id="rId10"/>"#,
                r#"</pivotCaches></workbook>"#
            ),
            REL = REL
        )
        .into_bytes(),
    ));
    entries.push((
        "xl/_rels/workbook.xml.rels".into(),
        rels(&[
            rel("rId1", "/worksheet", "worksheets/sheet1.xml"),
            rel("rId2", "/worksheet", "worksheets/sheet2.xml"),
            rel("rId3", "/worksheet", "worksheets/sheet3.xml"),
            rel("rId4", "/chartsheet", "chartsheets/sheet1.xml"),
            rel("rId5", "/worksheet", "worksheets/sheet4.xml"),
            rel("rId6", "/worksheet", "worksheets/sheet5.xml"),
            rel("rId7", "/worksheet", "worksheets/sheet6.xml"),
            rel("rId8", "/pivotCacheDefinition", "pivotCache/pivotCacheDefinition1.xml"),
            rel("rId9", "/pivotCacheDefinition", "pivotCache/pivotCacheDefinition2.xml"),
            rel("rId10", "/pivotCacheDefinition", "pivotCache/pivotCacheDefinition3.xml"),
        ])
        .into_bytes(),
    ));
    entries.push((
        "xl/worksheets/sheet1.xml".into(),
        sheet_xml(concat!(
            r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c><c r="C1"><v>3</v></c><c r="D1"><v>4</v></c></row>"#,
            r#"<row r="2"><c r="A2"><v>10</v></c><c r="B2"><v>20</v></c><c r="C2"><v>889017</v></c><c r="D2"><v>40</v></c></row>"#
        )),
    ));
    for index in 2..=6 {
        entries.push((format!("xl/worksheets/sheet{index}.xml"), sheet_xml("")));
    }
    // Pivot ownership: PivotTable3 sits on Sheet4 after Chart2 in tab order.
    for (sheet, pivot) in [(2, 1), (3, 2), (4, 3), (5, 4), (6, 5)] {
        entries.push((
            format!("xl/worksheets/_rels/sheet{sheet}.xml.rels"),
            rels(&[rel("rId1", "/pivotTable", &format!("../pivotTables/pivotTable{pivot}.xml"))])
                .into_bytes(),
        ));
    }
    let cache0 = [("Category", false), ("Cost", false), ("Revenue", false), ("Region", false)];
    let cache1 = [
        ("Category", false),
        ("Cost", false),
        ("Revenue", false),
        ("Region", false),
        ("Date", true),
    ];
    let pivots = [
        ("PivotTable1", 0, vec![0], vec![], vec![3], vec![(1, "Sum of Cost"), (2, "Sum of Revenue")]),
        ("PivotTable2", 0, vec![3], vec![0], vec![2], vec![(1, "Sum of Cost")]),
        ("PivotTable3", 0, vec![0], vec![3], vec![1], vec![(2, "Sum of Revenue")]),
        ("PivotTable4", 2, vec![0], vec![], vec![3], vec![(1, "Sum of Cost")]),
        ("PivotTable5", 1, vec![0], vec![1], vec![3], vec![(2, "Sum of Revenue")]),
    ];
    for (index, (name, cache_id, rows, cols, pages, data)) in pivots.into_iter().enumerate() {
        entries.push((
            format!("xl/pivotTables/pivotTable{}.xml", index + 1),
            pivot_xml(name, cache_id, &rows, &cols, &pages, &data).into_bytes(),
        ));
    }
    for (index, fields) in [(1, &cache0[..]), (2, &cache1[..]), (3, &cache0[..])] {
        entries.push((
            format!("xl/pivotCache/pivotCacheDefinition{index}.xml"),
            cache_xml(fields),
        ));
        entries.push((
            format!("xl/pivotCache/pivotCacheRecords{index}.xml"),
            records_xml(),
        ));
        entries.push((
            format!("xl/pivotCache/_rels/pivotCacheDefinition{index}.xml.rels"),
            rels(&[rel(
                "rId1",
                "/pivotCacheRecords",
                &format!("pivotCacheRecords{index}.xml"),
            )])
            .into_bytes(),
        ));
    }
    entries.push((
        "xl/chartsheets/sheet1.xml".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><chartsheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{REL}"><sheetViews><sheetView workbookViewId="0"/></sheetViews><drawing r:id="rId1"/></chartsheet>"#
        )
        .into_bytes(),
    ));
    entries.push((
        "xl/chartsheets/_rels/sheet1.xml.rels".into(),
        rels(&[rel("rId1", "/drawing", "../drawings/drawing1.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/drawings/drawing1.xml".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="{REL}"><xdr:absoluteAnchor><xdr:pos x="0" y="0"/><xdr:ext cx="0" cy="0"/><c:chart r:id="rId1"/><xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"#
        )
        .into_bytes(),
    ));
    entries.push((
        "xl/drawings/_rels/drawing1.xml.rels".into(),
        rels(&[rel("rId1", "/chart", "../charts/chart1.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/charts/chart1.xml".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"/>"#.to_vec(),
    ));
    entries.push(("xl/styles.xml".into(), br#"<styleSheet/>"#.to_vec()));
    zip_with(&entries)
}

/// Same native package with pivotTable5 malformed so extraction skips it.
pub(super) fn broken_pivot_fixture() -> Vec<u8> {
    let mut entries = parts(&native_fixture());
    if let Some(entry) = entries
        .iter_mut()
        .find(|(name, _)| name == "xl/pivotTables/pivotTable5.xml")
    {
        entry.1 = b"<not-a-pivot/>".to_vec();
    }
    zip_with(&entries)
}

/// Second synthetic workbook: one range-sourced pivot and one pivot sourced
/// from a named Excel table (`ExpenseTable`) on Sheet1 (#4254).
pub(super) fn named_table_fixture() -> Vec<u8> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/tables/table1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml"/>"#,
    );
    for index in 1..=3 {
        types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
    }
    for index in 1..=2 {
        types.push_str(&format!(
            r#"<Override PartName="/xl/pivotTables/pivotTable{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml"/><Override PartName="/xl/pivotCache/pivotCacheDefinition{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml"/><Override PartName="/xl/pivotCache/pivotCacheRecords{index}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml"/>"#
        ));
    }
    types.push_str("</Types>");
    entries.push(("[Content_Types].xml".into(), types.into_bytes()));
    entries.push((
        "_rels/.rels".into(),
        rels(&[rel("rId1", "/officeDocument", "xl/workbook.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/workbook.xml".into(),
        format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{REL}"><sheets>"#,
                r#"<sheet name="Sheet1" sheetId="1" r:id="rId1"/>"#,
                r#"<sheet name="Sheet2" sheetId="2" r:id="rId2"/>"#,
                r#"<sheet name="Sheet3" sheetId="3" r:id="rId3"/>"#,
                r#"</sheets><pivotCaches>"#,
                r#"<pivotCache cacheId="0" r:id="rId4"/>"#,
                r#"<pivotCache cacheId="1" r:id="rId5"/>"#,
                r#"</pivotCaches></workbook>"#
            ),
            REL = REL
        )
        .into_bytes(),
    ));
    entries.push((
        "xl/_rels/workbook.xml.rels".into(),
        rels(&[
            rel("rId1", "/worksheet", "worksheets/sheet1.xml"),
            rel("rId2", "/worksheet", "worksheets/sheet2.xml"),
            rel("rId3", "/worksheet", "worksheets/sheet3.xml"),
            rel("rId4", "/pivotCacheDefinition", "pivotCache/pivotCacheDefinition1.xml"),
            rel("rId5", "/pivotCacheDefinition", "pivotCache/pivotCacheDefinition2.xml"),
        ])
        .into_bytes(),
    ));
    entries.push((
        "xl/worksheets/sheet1.xml".into(),
        sheet_xml(concat!(
            r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c><c r="C1"><v>3</v></c><c r="D1"><v>4</v></c></row>"#,
            r#"<row r="2"><c r="A2"><v>10</v></c><c r="B2"><v>20</v></c><c r="C2"><v>889017</v></c><c r="D2"><v>40</v></c></row>"#
        )),
    ));
    entries.push(("xl/worksheets/sheet2.xml".into(), sheet_xml("")));
    entries.push(("xl/worksheets/sheet3.xml".into(), sheet_xml("")));
    entries.push((
        "xl/worksheets/_rels/sheet1.xml.rels".into(),
        rels(&[rel("rId1", "/table", "../tables/table1.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/worksheets/_rels/sheet2.xml.rels".into(),
        rels(&[rel("rId1", "/pivotTable", "../pivotTables/pivotTable1.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/worksheets/_rels/sheet3.xml.rels".into(),
        rels(&[rel("rId1", "/pivotTable", "../pivotTables/pivotTable2.xml")]).into_bytes(),
    ));
    entries.push((
        "xl/tables/table1.xml".into(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="ExpenseTable" displayName="ExpenseTable" ref="A1:D13" totalsRowShown="0"><tableColumns count="4"><tableColumn id="1" name="Category"/><tableColumn id="2" name="Cost"/><tableColumn id="3" name="Revenue"/><tableColumn id="4" name="Region"/></tableColumns></table>"#.to_vec(),
    ));
    let fields = [("Category", false), ("Cost", false), ("Revenue", false), ("Region", false)];
    entries.push((
        "xl/pivotTables/pivotTable1.xml".into(),
        pivot_xml("PivotTableRange", 0, &[0], &[], &[3], &[(1, "Sum of Cost")]).into_bytes(),
    ));
    entries.push((
        "xl/pivotTables/pivotTable2.xml".into(),
        pivot_xml("PivotTableTable", 1, &[0], &[], &[3], &[(2, "Sum of Revenue")]).into_bytes(),
    ));
    entries.push((
        "xl/pivotCache/pivotCacheDefinition1.xml".into(),
        cache_xml(&fields),
    ));
    entries.push((
        "xl/pivotCache/pivotCacheDefinition2.xml".into(),
        format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" recordCount="12">"#,
                r#"<cacheSource type="worksheet"><worksheetSource name="ExpenseTable"/></cacheSource>"#,
                r#"<cacheFields count="4"><cacheField name="Category"/><cacheField name="Cost"/><cacheField name="Revenue"/><cacheField name="Region"/></cacheFields>"#,
                r#"</pivotCacheDefinition>"#
            )
        )
        .into_bytes(),
    ));
    for index in 1..=2 {
        entries.push((
            format!("xl/pivotCache/pivotCacheRecords{index}.xml"),
            records_xml(),
        ));
        entries.push((
            format!("xl/pivotCache/_rels/pivotCacheDefinition{index}.xml.rels"),
            rels(&[rel(
                "rId1",
                "/pivotCacheRecords",
                &format!("pivotCacheRecords{index}.xml"),
            )])
            .into_bytes(),
        ));
    }
    entries.push(("xl/styles.xml".into(), br#"<styleSheet/>"#.to_vec()));
    zip_with(&entries)
}
