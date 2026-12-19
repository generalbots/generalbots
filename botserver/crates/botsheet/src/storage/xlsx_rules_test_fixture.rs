//! Synthetic County Ranking workbook fixture and assertions for #4262 tests.

use crate::types::{CellData, ConditionalFormatRule, Worksheet};
use std::io::{Cursor, Read, Write};

pub(super) fn zip_with(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(data).expect("write entry");
        }
        writer.finish().expect("finish zip");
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
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub(super) fn part<'a>(entries: &'a [(String, Vec<u8>)], name: &str) -> &'a [u8] {
    entries
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

pub(super) fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("utf-8 part")
}

pub(super) fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..Default::default()
    }
}

pub(super) fn worksheet(name: &str, cells: &[(&str, &str)]) -> Worksheet {
    let mut ws = Worksheet {
        name: name.to_string(),
        ..Default::default()
    };
    for (key, value) in cells {
        ws.data.insert((*key).to_string(), cell(value));
    }
    ws
}

pub(super) fn county_ranking_xlsx() -> Vec<u8> {
    county_ranking_xlsx_with_states(false)
}

pub(super) fn county_ranking_xlsx_with_states(extra_state: bool) -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#;
    let package_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let workbook = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="County Ranking" sheetId="1" r:id="rId1"/><sheet name="xdropdown" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="states">Table_Query_from_RDS310[STATE]</definedName><definedName name="years">Table_Query_from_RDS_6[data_year]</definedName><definedName name="Measures">xdropdown!$J$3:$J$16</definedName><definedName name="highlight">xdropdown!$Y$2:$Y$3</definedName><definedName name="highlight_list">IF($G$5="StateCol",Table_Query_from_RDS310[STATE],Table_Query_from_RDS_6[data_year])</definedName><definedName name="pick">xdropdown!$J$3:$J$4</definedName><definedName name="pick" localSheetId="0">xdropdown!$A$2:$A$3</definedName><definedName name="broken_name">#REF!</definedName></definedNames></workbook>"#;
    let workbook_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let sheet1 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="4"><c r="H4" t="inlineStr"><is><t>DEC</t></is></c></row><row r="5"><c r="B5" t="inlineStr"><is><t>CA</t></is></c><c r="C5" t="inlineStr"><is><t>Measure01</t></is></c><c r="E5"><v>2024</v></c><c r="G5" t="inlineStr"><is><t>StateCol</t></is></c></row><row r="9"><c r="C9"><v>10</v></c><c r="E9"><v>1</v></c><c r="H9" t="inlineStr"><is><t>x</t></is></c></row><row r="10"><c r="C10"><v>20</v></c><c r="E10"><v>2</v></c></row><row r="11"><c r="C11"><v>30</v></c><c r="E11"><v>3</v></c></row></sheetData><dataValidations count="8"><dataValidation type="list" allowBlank="1" showInputMessage="1" showErrorMessage="1" errorTitle="Pick a state" error="Choose from the list" promptTitle="States" prompt="Select a state" sqref="B5"><formula1>states</formula1></dataValidation><dataValidation type="list" allowBlank="1" sqref="C5"><formula1>Measures</formula1></dataValidation><dataValidation type="list" allowBlank="1" sqref="E5"><formula1>years</formula1></dataValidation><dataValidation type="list" allowBlank="1" sqref="G5"><formula1>highlight</formula1></dataValidation><dataValidation type="list" allowBlank="1" sqref="G9"><formula1>highlight_list</formula1></dataValidation><dataValidation type="list" allowBlank="1" sqref="B6"><formula1>pick</formula1></dataValidation><dataValidation type="list" allowBlank="0" sqref="C6"><formula1>"Alpha,Beta"</formula1></dataValidation><dataValidation type="list" allowBlank="1" sqref="D6"><formula1>broken_name</formula1></dataValidation></dataValidations><conditionalFormatting sqref="H9 C9:C46 E9:E46 L8:L10"><cfRule type="expression" dxfId="9" priority="2" stopIfTrue="1"><formula>AND($E9&lt;&gt;"",$H$4="DEC")</formula></cfRule><cfRule type="expression" dxfId="8" priority="3"><formula>AND($E9&lt;&gt;"",$H$4="PERC")</formula></cfRule></conditionalFormatting><conditionalFormatting sqref="B9:E46"><cfRule type="expression" dxfId="7" priority="18"><formula>AND($E9&lt;&gt;"",$H$4="MONEY")</formula></cfRule></conditionalFormatting></worksheet>"#;
    let mut xd_rows = String::from(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>STATE</t></is></c><c r="B1" t="inlineStr"><is><t>Note</t></is></c><c r="C1" t="inlineStr"><is><t>data_year</t></is></c><c r="D1" t="inlineStr"><is><t>Note</t></is></c></row>"#);
    for row in 2..=16u32 {
        let mut cells = String::new();
        match row {
            2 => cells.push_str(r#"<c r="A2" t="inlineStr"><is><t>CA</t></is></c><c r="B2" t="inlineStr"><is><t>x</t></is></c><c r="C2"><v>2024</v></c><c r="D2" t="inlineStr"><is><t>y</t></is></c>"#),
            3 => cells.push_str(r#"<c r="A3" t="inlineStr"><is><t>NY</t></is></c><c r="B3" t="inlineStr"><is><t>x</t></is></c><c r="C3"><v>2025</v></c><c r="D3" t="inlineStr"><is><t>y</t></is></c>"#),
            4 => cells.push_str(r#"<c r="A4" t="inlineStr"><is><t>TX</t></is></c><c r="B4" t="inlineStr"><is><t>x</t></is></c><c r="C4"><v>2026</v></c><c r="D4" t="inlineStr"><is><t>y</t></is></c>"#),
            5 if extra_state => cells.push_str(r#"<c r="A5" t="inlineStr"><is><t>FL</t></is></c><c r="B5" t="inlineStr"><is><t>x</t></is></c>"#),
            _ => {}
        }
        if row >= 3 {
            cells.push_str(&format!(
                r#"<c r="J{row}" t="inlineStr"><is><t>Measure{:02}</t></is></c>"#,
                row - 2
            ));
        }
        if row == 2 {
            cells.push_str(r#"<c r="Y2" t="inlineStr"><is><t>StateCol</t></is></c>"#);
        } else if row == 3 {
            cells.push_str(r#"<c r="Y3" t="inlineStr"><is><t>YearCol</t></is></c>"#);
        }
        xd_rows.push_str(&format!(r#"<row r="{row}">{cells}</row>"#));
    }
    let sheet2 = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData>{xd_rows}</sheetData><tableParts count="2"><tablePart r:id="rId1"/><tablePart r:id="rId2"/></tableParts></worksheet>"#
    );
    let sheet2_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/table" Target="../tables/table2.xml"/></Relationships>"#;
    let table1_ref = if extra_state { "A1:B5" } else { "A1:B4" };
    let table1 = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="1" name="Table_Query_from_RDS310" displayName="Table_Query_from_RDS310" ref="{table1_ref}" totalsRowShown="0"><autoFilter ref="{table1_ref}"/><tableColumns count="2"><tableColumn id="1" name="STATE"/><tableColumn id="2" name="Note"/></tableColumns></table>"#
    );
    let table2 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="2" name="Table_Query_from_RDS_6" displayName="Table_Query_from_RDS_6" ref="C1:D4" totalsRowShown="0"><autoFilter ref="C1:D4"/><tableColumns count="2"><tableColumn id="1" name="data_year"/><tableColumn id="2" name="Note"/></tableColumns></table>"#;
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles><dxfs count="10"><dxf></dxf><dxf></dxf><dxf></dxf><dxf></dxf><dxf></dxf><dxf></dxf><dxf></dxf><dxf><font><b/><color rgb="FF9C6500"/><name val="Aptos"/><sz val="11"/></font><fill><patternFill patternType="solid"><fgColor rgb="FFFFEB9C"/></patternFill></fill></dxf><dxf><font><color rgb="FF006100"/></font><fill><patternFill patternType="solid"><fgColor rgb="FFC6EFCE"/><bgColor rgb="FFC6EFCE"/></patternFill></fill></dxf><dxf><font><color rgb="FF9C0006"/></font><fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf></dxfs></styleSheet>"#;
    let query = r#"<query xmlns="http://schemas.microsoft.com/office/spreadsheetml/2010/11/query" name="Dormant"><connectionId>1</connectionId></query>"#;
    let connections = r#"<connections xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><connection id="1" name="Dormant" type="5" refreshedVersion="8"/></connections>"#;
    zip_with(&[
        ("[Content_Types].xml", content_types.as_bytes().to_vec()),
        ("_rels/.rels", package_rels.as_bytes().to_vec()),
        ("xl/workbook.xml", workbook.as_bytes().to_vec()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes().to_vec()),
        ("xl/worksheets/sheet1.xml", sheet1.as_bytes().to_vec()),
        ("xl/worksheets/sheet2.xml", sheet2.into_bytes()),
        ("xl/worksheets/_rels/sheet2.xml.rels", sheet2_rels.as_bytes().to_vec()),
        ("xl/tables/table1.xml", table1.as_bytes().to_vec()),
        ("xl/tables/table2.xml", table2.as_bytes().to_vec()),
        ("xl/styles.xml", styles.as_bytes().to_vec()),
        ("xl/queries/query1.xml", query.as_bytes().to_vec()),
        ("xl/connections.xml", connections.as_bytes().to_vec()),
    ])
}

pub(super) fn assert_county_rules(rules: &[ConditionalFormatRule]) {
    assert_eq!(rules.len(), 9, "two expression rules over 4 ranges plus one over B9:E46");
    let mut priority_two: Vec<(u32, u32, u32, u32)> = rules
        .iter()
        .filter(|rule| rule.priority == 2)
        .map(|rule| (rule.start_row, rule.start_col, rule.end_row, rule.end_col))
        .collect();
    priority_two.sort_unstable();
    assert_eq!(
        priority_two,
        vec![(7, 11, 9, 11), (8, 2, 45, 2), (8, 4, 45, 4), (8, 7, 8, 7)]
    );
    let mut priority_three: Vec<(u32, u32, u32, u32)> = rules
        .iter()
        .filter(|rule| rule.priority == 3)
        .map(|rule| (rule.start_row, rule.start_col, rule.end_row, rule.end_col))
        .collect();
    priority_three.sort_unstable();
    assert_eq!(priority_three, priority_two);
    let priority_eighteen: Vec<&ConditionalFormatRule> =
        rules.iter().filter(|rule| rule.priority == 18).collect();
    assert_eq!(priority_eighteen.len(), 1);
    assert_eq!(
        (
            priority_eighteen[0].start_row,
            priority_eighteen[0].start_col,
            priority_eighteen[0].end_row,
            priority_eighteen[0].end_col
        ),
        (8, 1, 45, 4)
    );
    for rule in rules {
        match rule.priority {
            2 => {
                assert_eq!(rule.condition, r#"AND($E9<>"",$H$4="DEC")"#);
                assert!(rule.stop_if_true);
                assert_eq!(rule.style.background.as_deref(), Some("#FFC7CE"));
                assert_eq!(rule.style.color.as_deref(), Some("#9C0006"));
                assert_eq!(rule.style.font_family, None);
                assert_eq!(rule.style.font_size, None);
                assert_eq!(rule.style.font_weight, None);
            }
            3 => {
                assert_eq!(rule.condition, r#"AND($E9<>"",$H$4="PERC")"#);
                assert!(!rule.stop_if_true);
                assert_eq!(rule.style.background.as_deref(), Some("#C6EFCE"));
                assert_eq!(rule.style.color.as_deref(), Some("#006100"));
            }
            18 => {
                assert_eq!(rule.condition, r#"AND($E9<>"",$H$4="MONEY")"#);
                assert!(!rule.stop_if_true);
                assert_eq!(rule.style.background.as_deref(), Some("#FFEB9C"));
                assert_eq!(rule.style.color.as_deref(), Some("#9C6500"));
                assert_eq!(rule.style.font_weight.as_deref(), Some("bold"));
                assert_eq!(rule.style.font_family.as_deref(), Some("Aptos"));
                assert_eq!(rule.style.font_size, Some(11));
            }
            other => panic!("unexpected priority {other}"),
        }
    }
}

