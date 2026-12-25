//! Full-package X06 derived-data and chart-cache regressions.

use super::xlsx_acceptance_fixture::*;
const AUTO_CALC: &str = r#"<calcPr calcId="124519" fullCalcOnLoad="1"/>"#;
const MANUAL_CALC: &str = r#"<calcPr calcId="124519" calcMode="manual"/>"#;

fn chart_package(chart_formula: &str) -> Vec<u8> {
    chart_package_with_calc(chart_formula, AUTO_CALC)
}

fn chart_package_with_calc(chart_formula: &str, calc_pr: &str) -> Vec<u8> {
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<dimension ref="A1:B3"/><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Month</t></is></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>Sales</t></is></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>Jan</t></is></c><c r="B2"><v>7</v></c></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><is><t>Feb</t></is></c><c r="B3"><v>8</v></c></row>"#,
        r#"</sheetData><conditionalFormatting sqref="B2:B3">"#,
        r#"<cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>5</formula></cfRule>"#,
        r#"</conditionalFormatting><drawing r:id="rId1"/></worksheet>"#
    );
    let sheet_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/>"#,
        r#"</Relationships>"#
    );
    let drawing = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
        r#"<xdr:twoCellAnchor><xdr:from><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff>"#,
        r#"<xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>"#,
        r#"<xdr:to><xdr:col>7</xdr:col><xdr:colOff>0</xdr:colOff>"#,
        r#"<xdr:row>10</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>"#,
        r#"<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr/><xdr:xfrm/><a:graphic>"#,
        r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
        r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId1"/>"#,
        r#"</a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"#
    );
    let drawing_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/>"#,
        r#"</Relationships>"#
    );
    let chart = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>"#,
            r#"<c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Sales</c:v></c:tx>"#,
            r#"<c:cat><c:strRef><c:f>Sheet1!$A$2:$A$3</c:f><c:strCache>"#,
            r#"<c:ptCount val="2"/><c:pt idx="0"><c:v>Jan</c:v></c:pt>"#,
            r#"<c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>"#,
            r#"<c:val><c:numRef><c:f>{formula}</c:f><c:numCache>"#,
            r#"<c:formatCode>General</c:formatCode><c:ptCount val="2"/>"#,
            r#"<c:pt idx="0"><c:v>7</c:v></c:pt><c:pt idx="1"><c:v>8</c:v></c:pt>"#,
            r#"</c:numCache></c:numRef></c:val></c:ser><c:axId val="1"/><c:axId val="2"/>"#,
            r#"</c:barChart><c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/>"#,
            r#"</c:scaling><c:axPos val="b"/><c:tickLblPos val="nextTo"/><c:crossAx val="2"/>"#,
            r#"</c:catAx><c:valAx><c:axId val="2"/><c:scaling>"#,
            r#"<c:orientation val="minMax"/></c:scaling><c:axPos val="l"/>"#,
            r#"<c:tickLblPos val="nextTo"/><c:crossAx val="1"/></c:valAx>"#,
            r#"</c:plotArea></c:chart></c:chartSpace>"#
        ),
        formula = chart_formula
    );
    let pivot = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cacheSource type="worksheet"><worksheetSource ref="A10:B11" sheet="Sheet1"/></cacheSource>"#,
        r#"</pivotCacheDefinition>"#
    );
    let media: &[u8] = b"\x89PNG\r\n\x1a\nacceptance-media";
    package(
        &["Sheet1"],
        &[sheet_xml],
        None,
        "",
        calc_pr,
        &[
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
            ("xl/drawings/drawing1.xml", drawing.as_bytes()),
            (
                "xl/drawings/_rels/drawing1.xml.rels",
                drawing_rels.as_bytes(),
            ),
            ("xl/charts/chart1.xml", chart.as_bytes()),
            ("xl/pivotCache/pivotCacheDefinition1.xml", pivot.as_bytes()),
            ("xl/media/image1.png", media),
        ],
    )
}

#[test]
fn x06_chart_cache_refreshes_changed_point_and_keeps_unrelated_parts() {
    let bytes = chart_package("Sheet1!$B$2:$B$3");
    let mut sheet = import(&bytes);
    assert_eq!(number_at(&sheet, 0, "1,1"), 7.0);
    set_number(&mut sheet, 0, "1,1", 9.0);
    let produced = crate::storage::produce_xlsx(&sheet).expect("chart preserve save");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);

    let chart = part_text(&produced.bytes, "xl/charts/chart1.xml");
    assert!(chart.contains("<c:f>Sheet1!$B$2:$B$3</c:f>"), "{chart}");
    assert!(chart.contains("<c:v>9</c:v>"), "updated chart point: {chart}");
    assert!(!chart.contains("<c:v>7</c:v>"), "stale chart point removed: {chart}");
    assert!(chart.contains("<c:v>8</c:v>"), "unchanged point kept: {chart}");

    for name in [
        "xl/worksheets/_rels/sheet1.xml.rels",
        "xl/drawings/drawing1.xml",
        "xl/drawings/_rels/drawing1.xml.rels",
        "xl/pivotCache/pivotCacheDefinition1.xml",
        "xl/media/image1.png",
    ] {
        assert_eq!(
            part(&produced.bytes, name),
            part(&bytes, name),
            "unrelated part {name} must stay byte-identical"
        );
    }
    let sheet_xml = part_text(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        sheet_xml.contains(r#"<conditionalFormatting sqref="B2:B3"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>5</formula></cfRule></conditionalFormatting>"#),
        "conditional formatting stays byte-identical: {sheet_xml}"
    );
    assert!(sheet_xml.contains(r#"<c r="A2" t="inlineStr"><is><t>Jan</t></is></c>"#), "{sheet_xml}");
    assert!(sheet_xml.contains(r#"<c r="B3"><v>8</v></c>"#), "{sheet_xml}");

    let reopened = import(&produced.bytes);
    let charts = reopened.worksheets[0]
        .charts
        .as_deref()
        .expect("reopened chart model");
    assert_eq!(charts[0].datasets[0].data, vec![9.0, 8.0]);
    assert_eq!(charts[0].labels, vec!["Jan", "Feb"]);
}

#[test]
fn x05_manual_mode_refreshes_chart_cache_and_keeps_unrelated_chart() {
    let bytes = chart_package_with_calc("Sheet1!$B$2:$B$3", MANUAL_CALC);
    let original_chart = part(&bytes, "xl/charts/chart1.xml");
    let original_workbook = part(&bytes, "xl/workbook.xml");

    let mut affected = import(&bytes);
    set_number(&mut affected, 0, "1,1", 9.0);
    let produced = crate::storage::produce_xlsx(&affected)
        .expect("manual mode chart save/export must produce an artifact");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    assert_eq!(
        part(&produced.bytes, "xl/workbook.xml"),
        original_workbook,
        "manual calculation flag stays intact"
    );
    let chart = part_text(&produced.bytes, "xl/charts/chart1.xml");
    assert!(chart.contains("<c:v>9</c:v>"), "updated chart point: {chart}");
    assert!(!chart.contains("<c:v>7</c:v>"), "stale chart point removed: {chart}");
    assert!(chart.contains("<c:v>8</c:v>"), "unchanged point kept: {chart}");
    assert_eq!(
        affected.source_bytes.as_deref(),
        Some(bytes.as_slice()),
        "source package bytes remain untouched"
    );

    let mut safe = import(&bytes);
    set_number(&mut safe, 0, "0,4", 4.0);
    let saved = crate::storage::produce_xlsx(&safe).expect("independent literal in manual workbook");
    assert_eq!(saved.plan, crate::storage::XlsxPlan::Preserve);
    assert_eq!(
        part(&saved.bytes, "xl/charts/chart1.xml"),
        original_chart,
        "unrelated manual edit must not rewrite the chart part"
    );
    assert_eq!(part(&saved.bytes, "xl/workbook.xml"), original_workbook);
    assert!(
        part_text(&saved.bytes, "xl/worksheets/sheet1.xml")
            .contains(r#"<c r="E1"><v>4</v></c>"#),
        "independent literal is written"
    );
}

#[test]
fn x06_missing_or_unparseable_chart_reference_refuses_changed_cells() {
    for (formula, expected) in [
        ("'Gone'!$B$2:$B$3", "missing worksheet 'Gone'"),
        ("not a range", "unparseable chart reference"),
    ] {
        let bytes = chart_package(formula);
        let untouched = import(&bytes);
        let kept = crate::storage::produce_xlsx(&untouched).expect("untouched save skips chart caches");
        assert_eq!(
            part(&kept.bytes, "xl/charts/chart1.xml"),
            part(&bytes, "xl/charts/chart1.xml")
        );

        let mut sheet = import(&bytes);
        set_number(&mut sheet, 0, "1,1", 9.0);
        let error = crate::storage::produce_xlsx(&sheet)
            .expect_err("unsafe chart reference must refuse changed cells");
        assert!(error.contains("xl/charts/chart1.xml"), "{error}");
        assert!(error.contains(expected), "{error}");
        assert!(error.contains("stale chart cache"), "{error}");
        assert_eq!(
            sheet.source_bytes.as_deref(),
            Some(bytes.as_slice()),
            "refused chart save leaves source bytes untouched"
        );
    }
}

fn derived_fixture(sheet_xml: &str, defined: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    package(&["Sheet1"], &[sheet_xml], None, defined, AUTO_CALC, extra)
}

#[test]
fn x06_defined_name_dependency_refuses_but_unrelated_edit_preserves_package() {
    let defined = concat!(
        r#"<definedNames><definedName name="NamedRate">Sheet1!$A$1</definedName></definedNames>"#
    );
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>7</v></c><c r="B1"><f>NamedRate*2</f><v>14</v></c>"#,
        r#"<c r="D1"><v>3</v></c></row></sheetData></worksheet>"#
    );
    let bytes = derived_fixture(sheet_xml, defined, &[]);

    let mut dependent = import(&bytes);
    set_number(&mut dependent, 0, "0,0", 9.0);
    let error = crate::storage::produce_xlsx(&dependent).expect_err("defined name must refuse");
    assert!(error.contains("defined name 'NamedRate'"), "{error}");
    assert!(error.contains("stale cache"), "{error}");
    assert_eq!(dependent.source_bytes.as_deref(), Some(bytes.as_slice()));

    let mut unrelated = import(&bytes);
    set_number(&mut unrelated, 0, "0,3", 4.0);
    let saved = crate::storage::produce_xlsx(&unrelated).expect("unrelated edit preserves");
    assert_eq!(part_text(&saved.bytes, "xl/workbook.xml"), part_text(&bytes, "xl/workbook.xml"));
    let saved_sheet = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        saved_sheet.contains(r#"<c r="B1"><f>NamedRate*2</f><v>14</v></c>"#),
        "unrelated edit keeps dependent cache: {saved_sheet}"
    );
    assert!(saved_sheet.contains(r#"<c r="D1"><v>4</v></c>"#), "{saved_sheet}");
    let reopened = import(&saved.bytes);
    assert_eq!(number_at(&reopened, 0, "0,0"), 7.0);
    assert_eq!(number_at(&reopened, 0, "0,1"), 14.0);
    assert_eq!(number_at(&reopened, 0, "0,3"), 4.0);
}

#[test]
fn x06_structured_table_dependency_refuses_but_unrelated_edit_preserves_parts() {
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c>"#,
        r#"<c r="B1" t="inlineStr"><is><t>Amount</t></is></c>"#,
        r#"<c r="D1"><f>SUM(Sales[Amount])</f><v>12</v></c><c r="E1"><v>3</v></c></row>"#,
        r#"<row r="2"><c r="A2" t="inlineStr"><is><t>Widget</t></is></c><c r="B2"><v>5</v></c></row>"#,
        r#"<row r="3"><c r="A3" t="inlineStr"><is><t>Gadget</t></is></c><c r="B3"><v>7</v></c></row>"#,
        r#"</sheetData><tableParts count="1"><tablePart r:id="rId1"/></tableParts></worksheet>"#
    );
    let table = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Sales" displayName="Sales" ref="A1:B3" totalsRowShown="0">"#,
        r#"<autoFilter ref="A1:B3"/><tableColumns count="2">"#,
        r#"<tableColumn id="1" name="Item"/><tableColumn id="2" name="Amount"/>"#,
        r#"</tableColumns></table>"#
    );
    let sheet_rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/>"#,
        r#"</Relationships>"#
    );
    let bytes = derived_fixture(
        sheet_xml,
        "",
        &[
            ("xl/tables/table1.xml", table.as_bytes()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
        ],
    );

    let mut dependent = import(&bytes);
    set_number(&mut dependent, 0, "1,1", 6.0);
    let error = crate::storage::produce_xlsx(&dependent).expect_err("table reference must refuse");
    assert!(error.contains("structured table reference 'Sales'"), "{error}");
    assert!(error.contains("stale cache"), "{error}");
    assert_eq!(dependent.source_bytes.as_deref(), Some(bytes.as_slice()));

    let mut unrelated = import(&bytes);
    set_number(&mut unrelated, 0, "0,4", 4.0);
    let saved = crate::storage::produce_xlsx(&unrelated).expect("unrelated table save preserves");
    assert_eq!(part(&saved.bytes, "xl/tables/table1.xml"), part(&bytes, "xl/tables/table1.xml"));
    assert_eq!(
        part(&saved.bytes, "xl/worksheets/_rels/sheet1.xml.rels"),
        part(&bytes, "xl/worksheets/_rels/sheet1.xml.rels")
    );
    let saved_sheet = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        saved_sheet.contains(r#"<c r="D1"><f>SUM(Sales[Amount])</f><v>12</v></c>"#),
        "unrelated table edit keeps cache: {saved_sheet}"
    );
    assert!(saved_sheet.contains(r#"<c r="E1"><v>4</v></c>"#), "{saved_sheet}");
    let reopened = import(&saved.bytes);
    assert_eq!(number_at(&reopened, 0, "0,3"), 12.0);
    assert_eq!(number_at(&reopened, 0, "1,1"), 5.0);
    assert_eq!(number_at(&reopened, 0, "0,4"), 4.0);
}

#[test]
fn x06_spill_dependency_refuses_but_unrelated_edit_preserves_formula_bytes() {
    let sheet_xml = concat!(
        r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"##,
        r##"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"##,
        r##"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>SUM(A1#)</f><v>1</v></c>"##,
        r##"<c r="D1"><v>3</v></c></row></sheetData></worksheet>"##
    );
    let bytes = derived_fixture(sheet_xml, "", &[]);

    let mut dependent = import(&bytes);
    set_number(&mut dependent, 0, "0,0", 2.0);
    let error = crate::storage::produce_xlsx(&dependent).expect_err("spill must refuse");
    assert!(error.contains("spill range operator '#'"), "{error}");
    assert!(error.contains("stale cache"), "{error}");
    assert_eq!(dependent.source_bytes.as_deref(), Some(bytes.as_slice()));

    let mut unrelated = import(&bytes);
    set_number(&mut unrelated, 0, "0,3", 4.0);
    let saved = crate::storage::produce_xlsx(&unrelated).expect("unrelated spill save preserves");
    let saved_sheet = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        saved_sheet.contains(r#"<c r="B1"><f>SUM(A1#)</f><v>1</v></c>"#),
        "formula source and cache stay byte-identical: {saved_sheet}"
    );
    assert!(saved_sheet.contains(r#"<c r="D1"><v>4</v></c>"#), "{saved_sheet}");
    let reopened = import(&saved.bytes);
    assert_eq!(number_at(&reopened, 0, "0,0"), 1.0);
    assert_eq!(number_at(&reopened, 0, "0,1"), 1.0);
    assert_eq!(number_at(&reopened, 0, "0,3"), 4.0);
}
