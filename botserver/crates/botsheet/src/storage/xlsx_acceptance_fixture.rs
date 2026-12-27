//! Small synthetic OOXML packages for the Sheets acceptance-gap regressions.

use crate::types::{CellData, Spreadsheet};
use botsheet_core::engine::value::CellValue;
use std::io::{Cursor, Read, Write};

pub(super) const PACKAGE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"</Relationships>"#
);

const STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="5">"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#,
    r#"</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>"#,
    r#"<dxfs count="1"><dxf/></dxfs></styleSheet>"#
);

pub(super) fn zip_parts(parts: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in parts {
            writer.start_file(name.as_str(), options).expect("entry");
            writer.write_all(&data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

pub(super) fn workbook_xml(names: &[&str], defined: &str, calc_pr: &str) -> String {
    let mut sheets = String::new();
    for (index, name) in names.iter().enumerate() {
        sheets.push_str(&format!(
            r#"<sheet name="{name}" sheetId="{}" r:id="rId{}"/>"#,
            index + 1,
            index + 1
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<sheets>{sheets}</sheets>{defined}{calc_pr}</workbook>"#
        ),
        sheets = sheets,
        defined = defined,
        calc_pr = calc_pr
    )
}

pub(super) fn package(
    sheet_names: &[&str],
    sheet_xmls: &[&str],
    shared: Option<&str>,
    defined: &str,
    calc_pr: &str,
    extra: &[(&str, &[u8])],
) -> Vec<u8> {
    assert_eq!(sheet_names.len(), sheet_xmls.len());
    let workbook = workbook_xml(sheet_names, defined, calc_pr);
    let mut rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for index in 0..sheet_names.len() {
        rels.push_str(&format!(
            r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{}.xml"/>"#,
            index + 1,
            index + 1
        ));
    }
    let mut next = sheet_names.len() + 1;
    rels.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        next
    ));
    next += 1;
    if shared.is_some() {
        rels.push_str(&format!(
            r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
            next
        ));
    }
    rels.push_str("</Relationships>");

    let mut overrides = String::new();
    for index in 1..=sheet_names.len() {
        overrides.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            index
        ));
    }
    overrides.push_str(r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#);
    if shared.is_some() {
        overrides.push_str(r#"<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#);
    }
    let content_types = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="png" ContentType="image/png"/>"#,
            r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
            r#"{overrides}</Types>"#
        ),
        overrides = overrides
    );

    let mut parts: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_string(), content_types.into_bytes()),
        ("_rels/.rels".to_string(), PACKAGE_RELS.as_bytes().to_vec()),
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        ("xl/_rels/workbook.xml.rels".to_string(), rels.into_bytes()),
        ("xl/styles.xml".to_string(), STYLES.as_bytes().to_vec()),
    ];
    for (index, xml) in sheet_xmls.iter().enumerate() {
        parts.push((
            format!("xl/worksheets/sheet{}.xml", index + 1),
            xml.as_bytes().to_vec(),
        ));
    }
    if let Some(xml) = shared {
        parts.push((
            "xl/sharedStrings.xml".to_string(),
            xml.as_bytes().to_vec(),
        ));
    }
    for (name, data) in extra {
        parts.push(((*name).to_string(), data.to_vec()));
    }
    zip_parts(parts)
}

pub(super) fn import(bytes: &[u8]) -> Spreadsheet {
    crate::storage::import_spreadsheet_bytes(bytes, "acceptance.xlsx", "owner").expect("import")
}

pub(super) fn number(value: f64) -> CellData {
    let mut cell = CellData::default();
    cell.typed = Some(CellValue::Number(value));
    cell.value = Some(value.to_string());
    cell
}

pub(super) fn text(value: &str) -> CellData {
    let mut cell = CellData::default();
    cell.typed = Some(CellValue::Text(value.to_string()));
    cell.value = Some(value.to_string());
    cell
}

pub(super) fn set_number(sheet: &mut Spreadsheet, ws: usize, key: &str, value: f64) {
    sheet.worksheets[ws]
        .data
        .insert(key.to_string(), number(value));
}

pub(super) fn set_text(sheet: &mut Spreadsheet, ws: usize, key: &str, value: &str) {
    sheet.worksheets[ws]
        .data
        .insert(key.to_string(), text(value));
}

pub(super) fn number_at(sheet: &Spreadsheet, ws: usize, key: &str) -> f64 {
    match sheet.worksheets[ws]
        .data
        .get(key)
        .and_then(|cell| cell.typed.as_ref())
    {
        Some(CellValue::Number(value)) => *value,
        other => panic!("cell {ws}:{key} is not numeric: {other:?}"),
    }
}

pub(super) fn text_at(sheet: &Spreadsheet, ws: usize, key: &str) -> String {
    match sheet.worksheets[ws]
        .data
        .get(key)
        .and_then(|cell| cell.typed.as_ref())
    {
        Some(CellValue::Text(value)) => value.clone(),
        other => panic!("cell {ws}:{key} is not text: {other:?}"),
    }
}

pub(super) fn part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut file = archive.by_name(name).unwrap_or_else(|_| panic!("part {name}"));
    let mut content = Vec::new();
    file.read_to_end(&mut content).expect("read");
    content
}

pub(super) fn part_text(bytes: &[u8], name: &str) -> String {
    String::from_utf8_lossy(&part(bytes, name)).into_owned()
}
