//! #4843 — package pieces for an inserted column chart's embedded workbook.
//!
//! The chart cache/formulas built by [`super::column_chart`] point at a fresh
//! `ppt/embeddings/workbookN.xlsx`. This module writes that minimal valid
//! workbook with the same ordered categories, series names and numeric cells,
//! and verifies the cells reparse to the plan before publication.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::chart_workbook::parse_embedded_workbook;
use super::column_chart::{ColumnChartPlan, SHEET_NAME};
use super::export::xml_escape;

pub(super) const WORKBOOK_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_REL_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SPREADSHEET_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

fn format_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

fn text_cell(reference: &str, text: &str) -> String {
    format!(
        "<c r=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        xml_escape(reference),
        xml_escape(text)
    )
}

fn number_cell(reference: &str, value: f64) -> String {
    format!(
        "<c r=\"{}\"><v>{}</v></c>",
        xml_escape(reference),
        format_number(value)
    )
}

fn sheet_xml(plan: &ColumnChartPlan) -> String {
    let mut rows = String::new();
    let mut header = text_cell("A1", "Category");
    for series in &plan.series {
        header.push_str(&text_cell(&series.name_cell, &series.name));
    }
    rows.push_str(&format!("<row r=\"1\">{header}</row>"));
    for (index, category) in plan.categories.iter().enumerate() {
        let row = index + 2;
        let mut cells = text_cell(&category.cell, &category.label);
        for series in &plan.series {
            let Some(cell) = series.value_cells.get(index) else {
                continue;
            };
            let Some(value) = series.values.get(index) else {
                continue;
            };
            cells.push_str(&number_cell(cell, *value));
        }
        rows.push_str(&format!("<row r=\"{row}\">{cells}</row>"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <worksheet xmlns=\"{SPREADSHEET_NS}\"><dimension ref=\"{}\"/>\
         <sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>\
         <sheetFormatPr defaultRowHeight=\"15\"/><sheetData>{rows}</sheetData></worksheet>",
        xml_escape(&plan.used_range)
    )
}

fn workbook_xml(plan: &ColumnChartPlan) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <workbook xmlns=\"{SPREADSHEET_NS}\" xmlns:r=\"{OFFICE_REL_NS}\">\
         <sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        xml_escape(&plan.sheet_name)
    )
}

fn workbook_rels_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{OFFICE_REL_NS}/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"{OFFICE_REL_NS}/styles\" Target=\"styles.xml\"/>\
         </Relationships>"
    )
}

fn root_rels_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{OFFICE_REL_NS}/officeDocument\" Target=\"xl/workbook.xml\"/>\
         </Relationships>"
    )
}

fn workbook_content_types_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
         </Types>"
    )
}

fn styles_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <styleSheet xmlns=\"{SPREADSHEET_NS}\">\
         <fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
         <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
         <fill><patternFill patternType=\"gray125\"/></fill></fills>\
         <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
         <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
         <cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs>\
         <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
         </styleSheet>"
    )
}

/// Builds the embedded `.xlsx` package for one inserted column chart.
pub(super) fn workbook_xlsx(plan: &ColumnChartPlan) -> Result<Vec<u8>, String> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buffer);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let entries = [
            ("[Content_Types].xml", workbook_content_types_xml()),
            ("_rels/.rels", root_rels_xml()),
            ("xl/workbook.xml", workbook_xml(plan)),
            ("xl/_rels/workbook.xml.rels", workbook_rels_xml()),
            ("xl/styles.xml", styles_xml()),
            ("xl/worksheets/sheet1.xml", sheet_xml(plan)),
        ];
        for (name, content) in entries {
            zip.start_file(name, options)
                .map_err(|error| format!("workbook zip start {name}: {error}"))?;
            zip.write_all(content.as_bytes())
                .map_err(|error| format!("workbook zip write {name}: {error}"))?;
        }
        zip.finish()
            .map_err(|error| format!("workbook zip finish: {error}"))?;
    }
    Ok(buffer.into_inner())
}

/// Relationships from `ppt/charts/chartN.xml` to its embedded workbook.
pub(super) fn chart_rels_xml(workbook_part: &str) -> String {
    let file = workbook_part
        .strip_prefix("ppt/embeddings/")
        .unwrap_or(workbook_part);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rIdWorkbook\" Type=\"{OFFICE_REL_NS}/package\" Target=\"../embeddings/{}\"/>\
         </Relationships>",
        xml_escape(file)
    )
}

/// Reparses the embedded workbook and proves every planned category label,
/// series name and numeric cell landed with the cached value.
pub(super) fn verify_workbook_values(
    package: &[u8],
    workbook_part: &str,
    plan: &ColumnChartPlan,
) -> Result<(), String> {
    let bytes = crate::ooxml::package::read_part_bytes(package, workbook_part)
        .map_err(|error| format!("could not read embedded workbook {workbook_part}: {error}"))?
        .ok_or_else(|| format!("embedded workbook part {workbook_part} is missing"))?;
    let parsed = parse_embedded_workbook(workbook_part.to_string(), bytes)?;
    let Some(sheet) = parsed.parsed.get(SHEET_NAME) else {
        return Err(format!(
            "embedded workbook {workbook_part} has no {SHEET_NAME} worksheet"
        ));
    };
    if !sheet.cells.contains_key("A1") {
        return Err("embedded workbook category header A1 is missing".to_string());
    }
    for category in &plan.categories {
        if !sheet.cells.contains_key(&category.cell) {
            return Err(format!(
                "embedded workbook category cell {} is missing",
                category.cell
            ));
        }
    }
    for series in &plan.series {
        if !sheet.cells.contains_key(&series.name_cell) {
            return Err(format!(
                "embedded workbook series header {} is missing",
                series.name_cell
            ));
        }
        for (index, cell) in series.value_cells.iter().enumerate() {
            let Some(Some(actual)) = sheet.cells.get(cell) else {
                return Err(format!(
                    "embedded workbook value cell {cell} is missing or non-numeric"
                ));
            };
            let Some(expected) = series.values.get(index) else {
                return Err(format!("chart plan has no value for cell {cell}"));
            };
            if (*actual - *expected).abs() > 1e-9 {
                return Err(format!(
                    "embedded workbook cell {cell} holds {actual} instead of {expected}"
                ));
            }
        }
    }
    Ok(())
}
