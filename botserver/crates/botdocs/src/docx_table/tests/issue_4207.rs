//! #4207 — fixture-A computed grid and the two-page financial reference table.

use crate::docx_table::{build_layout, parse_docx_table_import};

use super::{package, THEME_XML};

fn fixture_a() -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../../bottest/tests/fixtures/office-fidelity/Alex_Rivera_Resume_Futuristic.docx",
    );
    std::fs::read(path).expect("fixture A is committed")
}

#[test]
fn fixture_a_computed_grid_spacers_fills_and_border_exceptions() {
    let bytes = fixture_a();
    let import = parse_docx_table_import(&bytes);
    assert_eq!(import.tables.len(), 7, "fixture A has seven tables");
    let grids: Vec<Vec<u32>> = import.tables.iter().map(|table| table.grid.clone()).collect();
    assert_eq!(
        grids,
        vec![
            vec![10205],
            vec![10205],
            vec![3288, 170, 3288, 170, 3288],
            vec![7597, 2608],
            vec![7597, 2608],
            vec![7597, 2608],
            vec![10205],
        ],
        "every table keeps its authored grid"
    );
    let rows: Vec<usize> = import.tables.iter().map(|table| table.rows.len()).collect();
    assert_eq!(rows, vec![1, 1, 5, 1, 1, 1, 1], "11 rows");
    let cells: usize = import
        .tables
        .iter()
        .flat_map(|table| table.rows.iter())
        .map(|row| row.cells.len())
        .sum();
    assert_eq!(cells, 34, "34 authored cells");
    let widths: usize = import
        .tables
        .iter()
        .flat_map(|table| table.rows.iter())
        .flat_map(|row| row.cells.iter())
        .filter(|cell| cell.width.is_some())
        .count();
    assert_eq!(widths, 34, "34 cell widths");

    let table3 = &import.tables[2];
    for (row_index, row) in table3.rows.iter().enumerate() {
        assert_eq!(row.cells.len(), 5);
        for spacer_column in [1usize, 3] {
            let spacer = &row.cells[spacer_column];
            assert_eq!(spacer.width.map(|width| width.value), Some(170));
            assert!(spacer.shading.is_none(), "spacer column stays unfilled");
            assert!(spacer.borders.is_empty(), "spacer column stays borderless");
        }
        let filled_row = matches!(row_index, 0 | 2 | 4);
        for text_column in [0usize, 2, 4] {
            let cell = &row.cells[text_column];
            assert_eq!(cell.width.map(|width| width.value), Some(3288));
            if filled_row {
                assert_eq!(
                    cell.shading
                        .as_ref()
                        .and_then(|shading| shading.visible_fill()),
                    Some("141E36")
                );
                assert_eq!(cell.borders.top.as_ref().map(|b| b.color.as_str()), Some("22304D"));
            } else {
                assert!(cell.shading.is_none());
                assert!(cell.borders.is_empty());
            }
        }
    }

    let table2 = &import.tables[1];
    let exception = &table2.rows[0].cells[0];
    assert!(exception.borders.top.as_ref().map(|b| b.style.as_str()) == Some("nil"));
    assert!(exception.borders.bottom.as_ref().map(|b| b.style.as_str()) == Some("nil"));
    assert!(exception.borders.right.as_ref().map(|b| b.style.as_str()) == Some("nil"));
    let left = exception.borders.left.as_ref().expect("left accent rule");
    assert_eq!(left.style, "single");
    assert_eq!(left.color, "22D3EE");
    assert_eq!(
        exception.shading.as_ref().and_then(|shading| shading.visible_fill()),
        Some("0E1526")
    );

    let shaded: usize = import
        .tables
        .iter()
        .flat_map(|table| table.rows.iter())
        .flat_map(|row| row.cells.iter())
        .filter(|cell| {
            cell.shading
                .as_ref()
                .and_then(|shading| shading.visible_fill())
                .is_some()
        })
        .count();
    assert_eq!(shaded, 12, "12 directly shaded cells");

    let layouts: Vec<_> = import
        .tables
        .iter()
        .map(|table| build_layout(table, &import.styles))
        .collect();
    assert!(layouts[2]
        .table_open
        .contains(r#"data-grid="3288 170 3288 170 3288""#));
    assert_eq!(layouts[2].table_open.matches(r#"data-twips="170""#).count(), 2);
    for index in [0usize, 3, 4, 5, 6] {
        assert!(
            layouts[index].table_open.contains("docs-tbl-noborders"),
            "layout table {} must not draw lines",
            index + 1
        );
    }
    assert!(!layouts[1].table_open.contains("docs-tbl-noborders"));
    assert!(!layouts[2].table_open.contains("docs-tbl-noborders"));

    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert fixture A");
    assert_eq!(html.matches("<table").count(), 7);
    assert_eq!(html.matches("docs-tbl-noborders").count(), 5);
    assert_eq!(html.matches("background-color:#141E36").count(), 9);
    assert_eq!(html.matches("background-color:#22D3EE").count(), 2);
    assert_eq!(html.matches("background-color:#0E1526").count(), 1);
    assert!(html.contains(r#"data-grid="3288 170 3288 170 3288""#));

    let legacy = crate::storage_core::paragraphs_inner_html_to_html(
        &crate::storage_core::html_to_paragraphs(&html),
    );
    assert!(!legacy.contains("<table"), "old copies were paragraph-only");
    let upgraded = crate::storage_docx_upgrade::upgrade_stored_table_html(&legacy, &bytes)
        .expect("existing paragraph-only document upgrades");
    assert!(upgraded.contains("<table"));
    assert!(upgraded.contains("background-color:#141E36"));
}

const FINANCIAL_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="table" w:styleId="Ledger2026">
<w:name w:val="Financial Ledger"/>
<w:tblPr>
<w:tblW w:w="9000" w:type="dxa"/>
<w:tblCellMar>
<w:top w:w="60" w:type="dxa"/><w:left w:w="120" w:type="dxa"/>
<w:bottom w:w="60" w:type="dxa"/><w:right w:w="120" w:type="dxa"/>
</w:tblCellMar>
<w:tblBorders>
<w:top w:val="single" w:sz="8" w:space="0" w:color="1F4E78"/>
<w:bottom w:val="single" w:sz="8" w:space="0" w:color="1F4E78"/>
<w:insideH w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
<w:insideV w:val="single" w:sz="4" w:space="0" w:color="B4C6E7"/>
</w:tblBorders>
<w:tblStyleRowBandSize w:val="1"/>
</w:tblPr>
<w:tcPr><w:shd w:val="clear" w:fill="FFFFFF"/></w:tcPr>
<w:tblStylePr w:type="firstRow">
<w:rPr><w:b/><w:color w:val="FFFFFF"/></w:rPr>
<w:tcPr><w:shd w:val="clear" w:fill="1F4E78"/><w:vAlign w:val="center"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="lastRow">
<w:rPr><w:b/></w:rPr>
<w:tcPr><w:shd w:val="clear" w:fill="FFF2CC"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="band1Horz">
<w:tcPr><w:shd w:val="clear" w:fill="EAF1F8"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="band2Horz">
<w:tcPr><w:shd w:val="clear" w:fill="FDF5E6"/></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="band1Vert">
<w:tcPr><w:tcBorders><w:left w:val="single" w:sz="4" w:space="0" w:color="4472C4"/></w:tcBorders></w:tcPr>
</w:tblStylePr>
<w:tblStylePr w:type="firstCol">
<w:rPr><w:i/></w:rPr>
<w:tcPr><w:shd w:val="clear" w:fill="D9E1F2"/></w:tcPr>
</w:tblStylePr>
</w:style>
</w:styles>"#;

fn financial_table_xml() -> String {
    let cell = |pr: &str, inner: &str| format!("<w:tc><w:tcPr>{pr}</w:tcPr>{inner}</w:tc>");
    let p = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
    let header_row = |cells: &str| {
        format!("<w:tr><w:trPr><w:tblHeader/></w:trPr>{cells}</w:tr>")
    };
    let nested = r#"<w:tbl><w:tblPr><w:tblW w:w="2000" w:type="dxa"/>
<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="4472C4"/>
<w:left w:val="single" w:sz="4" w:space="0" w:color="4472C4"/>
<w:bottom w:val="single" w:sz="4" w:space="0" w:color="4472C4"/>
<w:right w:val="single" w:sz="4" w:space="0" w:color="4472C4"/></w:tblBorders></w:tblPr>
<w:tblGrid><w:gridCol w:w="1000"/><w:gridCol w:w="1000"/></w:tblGrid>
<w:tr><w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Sub A</w:t></w:r></w:p></w:tc>
<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Sub B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let rows = [
        header_row(&[
            cell(r#"<w:tcW w:w="3600" w:type="dxa"/><w:gridSpan w:val="2"/>"#, &p("Account")),
            cell(r#"<w:tcW w:w="5400" w:type="dxa"/><w:gridSpan w:val="3"/>"#, &p("Half-year 2026")),
        ].concat()),
        header_row(&[
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Account")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Category")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Q1")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Q2")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Total")),
        ].concat()),
        format!("<w:tr>{}{}{}{}{}</w:tr>",
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Revenue")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Operations")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("120")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="FF0000"/><w:vAlign w:val="center"/>"#, &p("140")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("260")),
        ),
        format!("<w:tr>{}{}{}{}{}</w:tr>",
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("Cost")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &format!("{}{}", p("Payroll"), nested)),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("80")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("90")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, r#"<w:p><w:pPr><w:bidi/><w:jc w:val="right"/></w:pPr><w:r><w:t>الإجمالي</w:t></w:r></w:p>"#),
        ),
        format!("<w:tr>{}{}{}{}{}</w:tr>",
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("EBITDA")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("40")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("50")),
            cell(r#"<w:tcW w:w="1800" w:type="dxa"/>"#, &p("90")),
        ),
        format!("<w:tr>{}</w:tr>", cell(r#"<w:tcW w:w="9000" w:type="dxa"/><w:gridSpan w:val="5"/>"#, &p("Total 2026"))),
    ].concat();
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>Financial statement page 1</w:t></w:r></w:p>
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
<w:tbl w:tblCaption="Two-page financial table" w:tblDescription="Two-level header, banding and totals">
<w:tblPr><w:tblStyle w:val="Ledger2026"/><w:tblW w:w="1800" w:type="dxa"/>
<w:tblLayout w:type="fixed"/>
<w:tblCellMar><w:top w:w="60" w:type="dxa"/><w:left w:w="120" w:type="dxa"/><w:bottom w:w="60" w:type="dxa"/><w:right w:w="120" w:type="dxa"/></w:tblCellMar>
<w:tblLook w:val="04A0" w:firstRow="1" w:lastRow="1" w:firstColumn="1" w:lastColumn="1" w:noHBand="0" w:noVBand="0"/>
</w:tblPr>
<w:tblGrid><w:gridCol w:w="1800"/><w:gridCol w:w="1800"/><w:gridCol w:w="1800"/><w:gridCol w:w="1800"/><w:gridCol w:w="1800"/></w:tblGrid>
{rows}
</w:tbl>
<w:p><w:r><w:t>After table</w:t></w:r></w:p>
</w:body></w:document>"#)
}

#[test]
fn two_page_financial_table_keeps_two_level_header_banding_total_nested_and_rtl() {
    let bytes = package(&financial_table_xml(), FINANCIAL_STYLES, THEME_XML);
    let import = parse_docx_table_import(&bytes);
    assert_eq!(import.tables.len(), 1);
    assert_eq!(import.table_refs().len(), 2, "nested table is preserved");
    let table = &import.tables[0];
    assert_eq!(table.grid, vec![1800, 1800, 1800, 1800, 1800]);
    assert!(table.rows[0].header && table.rows[1].header);
    assert!(table.rows[3].cells[4].rtl);
    assert!(table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .any(|cell| !cell.nested_tables.is_empty()));

    let layout = build_layout(table, &import.styles);
    assert_eq!(layout.header_rows, 2);
    assert!(layout.table_open.contains(r#"data-docs-tbl-repeat="1""#));
    assert!(layout.table_open.contains(r#"data-table-style="Ledger2026""#));
    assert!(layout.table_open.contains("<caption>Two-page financial table</caption>"));
    assert!(layout.rows[0].cells[0].open.contains(r#"colspan="2""#));
    assert!(layout.rows[0].cells[1].open.contains(r#"colspan="3""#));
    assert!(layout.rows[0].cells[0].open.contains("background-color:#1F4E78"));
    assert!(layout.rows[0].cells[0].open.contains("font-weight:bold"));
    let body_row_one = &layout.rows[2];
    assert!(body_row_one.cells[1].open.contains("background-color:#FDF5E6"));
    assert!(body_row_one.cells[0].open.contains("background-color:#D9E1F2"));
    assert!(body_row_one.cells[0].open.contains("font-style:italic"));
    assert!(body_row_one.cells[3].open.contains("background-color:#FF0000"));
    assert!(body_row_one.cells[3].open.contains("vertical-align:middle"));
    let body_row_two = &layout.rows[3];
    assert!(body_row_two.cells[1].open.contains("background-color:#EAF1F8"));
    assert!(body_row_two.cells[4].open.contains(r#"dir="rtl""#));
    assert!(body_row_two.cells[4].open.contains("direction:rtl;"));
    let total = &layout.rows[5];
    assert_eq!(total.cells.len(), 1, "total row is one cell spanning five columns");
    assert!(total.cells[0].open.contains(r#"colspan="5""#));
    assert!(total.cells[0].open.contains("background-color:#FFF2CC"));
    assert!(total.cells[0].open.contains("font-weight:bold"));
    let column_banding = layout
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .any(|cell| cell.open.contains("#4472C4"));
    assert!(column_banding, "vertical band conditional border is carried");

    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert financial table");
    assert_eq!(html.matches("<table").count(), 2);
    assert!(html.contains(crate::storage_docx::PAGE_BREAK_MARKER));
    assert!(html.contains("<thead>"));
    assert!(html.contains("Payroll"));
    assert!(html.contains("Sub A"));
    assert!(html.contains("الإجمالي"));
}
