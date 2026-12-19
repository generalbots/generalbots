//! OOXML table audit regressions: styles, borders, shading, merges, widths,
//! headers, nested tables and compatibility notes.

use crate::docx_table::{build_layout, parse_docx_table_import};

use super::{package, STYLES_XML, THEME_XML};

fn doc(body: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#)
}

fn styles(inner: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{inner}</w:styles>"#)
}

fn p(text: &str) -> String { format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>") }
fn cell(pr: &str, inner: &str) -> String { format!("<w:tc><w:tcPr>{pr}</w:tcPr>{inner}</w:tc>") }
fn row(pr: &str, cells: &str) -> String { format!("<w:tr><w:trPr>{pr}</w:trPr>{cells}</w:tr>") }

fn grid(cols: &[u32]) -> String {
    let cols = cols.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)).collect::<String>();
    format!("<w:tblGrid>{cols}</w:tblGrid>")
}
fn table(pr: &str, grid: &str, rows: &str) -> String {
    format!("<w:tbl><w:tblPr>{pr}</w:tblPr>{grid}{rows}</w:tbl>")
}

#[test]
fn caption_description_style_name_and_missing_style_fallback() {
    let styles_xml = styles(
        r#"<w:style w:type="table" w:default="1" w:styleId="FallbackStyle">
<w:name w:val="Fallback Name"/>
<w:tblPr><w:tblW w:w="3000" w:type="dxa"/>
<w:tblCellMar><w:left w:w="150" w:type="dxa"/></w:tblCellMar></w:tblPr>
</w:style>"#,
    );
    let table_xml = table(
        r#"<w:tblStyle w:val="MissingStyle"/>
<w:tblCaption w:val="Report &amp; totals"></w:tblCaption>
<w:tblDescription w:val="Grouped data"></w:tblDescription>"#,
        &grid(&[3000]),
        &row(
            "",
            &cell(
                r#"<w:tcW w:w="3000" w:type="dxa"/>"#,
                &p("Body"),
            ),
        ),
    );
    let import = parse_docx_table_import(&package(&doc(&table_xml), &styles_xml, THEME_XML));
    assert_eq!(import.styles.default_table_style.as_deref(), Some("FallbackStyle"));
    assert_eq!(
        import.styles.styles.get("FallbackStyle").map(|style| style.name.as_str()),
        Some("Fallback Name")
    );
    let parsed = &import.tables[0];
    assert_eq!(parsed.caption.as_deref(), Some("Report & totals"));
    assert_eq!(parsed.description.as_deref(), Some("Grouped data"));
    let layout = build_layout(parsed, &import.styles);
    assert!(layout.table_open.contains("width:200px;"));
    assert!(layout.table_open.contains(r#"data-table-style="MissingStyle""#));
    assert!(layout.rows[0].cells[0].open.contains("padding-left:10px;"));
}

#[test]
fn conditional_table_borders_margins_table_shading_and_style_spacing() {
    let styles_xml = styles(
        r#"<w:style w:type="table" w:styleId="Decor">
<w:name w:val="Decor"/>
<w:tblPr><w:tblCellSpacing w:w="120" w:type="dxa"/>
<w:tblCellMar><w:left w:w="100" w:type="dxa"/></w:tblCellMar>
<w:shd w:val="clear" w:fill="FEFEFE"/></w:tblPr>
<w:tblStylePr w:type="firstRow">
<w:tblPr>
<w:tblBorders><w:bottom w:val="single" w:sz="12" w:space="0" w:color="123456"/></w:tblBorders>
<w:tblCellMar><w:left w:w="200" w:type="dxa"/></w:tblCellMar>
</w:tblPr>
<w:tcPr><w:tcMar><w:left w:w="400" w:type="dxa"/></w:tcMar>
<w:shd w:val="clear" w:fill="ABCDEF"/></w:tcPr>
</w:tblStylePr>
</w:style>"#,
    );
    let table_xml = table(
        r#"<w:tblStyle w:val="Decor"/>
<w:tblLook w:val="0020" w:firstRow="1"/>
<w:shd w:val="solid" w:color="112233" w:fill="445566"/>"#,
        &grid(&[2000]),
        &row("<w:tblHeader/>", &cell("", &p("Header"))),
    );
    let import = parse_docx_table_import(&package(&doc(&table_xml), &styles_xml, THEME_XML));
    let layout = build_layout(&import.tables[0], &import.styles);
    assert!(layout.table_open.contains("border-collapse:separate;border-spacing:8px;"));
    assert!(layout.table_open.contains(r#"data-cell-spacing="120""#));
    assert!(layout.table_open.contains("background-color:#112233;"));
    let header = &layout.rows[0].cells[0].open;
    assert!(header.contains("border-bottom:2px solid #123456;"));
    assert!(header.contains("background-color:#ABCDEF;"));
    assert!(header.contains("padding-left:26.67px;"));
}

#[test]
fn shading_solid_color_theme_alias_and_pattern_note() {
    let cells = [
        cell(
            r#"<w:shd w:val="solid" w:color="FF0000" w:fill="00FF00"/>"#,
            &p("Solid"),
        ),
        cell(
            r#"<w:shd w:val="clear" w:themeFill="text1" w:themeFillTint="33"/>"#,
            &p("Alias"),
        ),
        cell(
            r#"<w:shd w:val="clear" w:fill="FF0000" w:themeFill="background1"/>"#,
            &p("Background"),
        ),
        cell(
            r#"<w:shd w:val="pct25" w:fill="ABCDEF"/>"#,
            &p("Pattern"),
        ),
    ]
    .concat();
    let table_xml = table("", &grid(&[1000]), &row("", &cells));
    let import = parse_docx_table_import(&package(&doc(&table_xml), STYLES_XML, THEME_XML));
    let layout = build_layout(&import.tables[0], &import.styles);
    assert!(layout.rows[0].cells[0].open.contains("background-color:#FF0000;"));
    assert!(layout.rows[0].cells[1].open.contains("background-color:#CFCFCF;"));
    assert!(layout.rows[0].cells[2].open.contains("background-color:#FFFFFF;"));
    assert!(layout.rows[0].cells[3].open.contains("background-color:#ABCDEF;"));
    assert!(layout.compatibility_note.as_deref().unwrap_or("").contains("shading pattern"));
    assert!(layout.table_open.contains(r#"data-docx-compat="shading pattern""#));
}

#[test]
fn vmerge_continuation_inherits_origin_grid_span_and_columns() {
    let rows = [
        row(
            "",
            &[
                cell(
                    r#"<w:tcW w:w="2000" w:type="dxa"/><w:gridSpan w:val="2"/><w:vMerge w:val="restart"/>"#,
                    &p("Merged"),
                ),
                cell(r#"<w:tcW w:w="1000" w:type="dxa"/>"#, &p("B1")),
                cell(r#"<w:tcW w:w="1000" w:type="dxa"/>"#, &p("C1")),
            ]
            .concat(),
        ),
        row(
            "",
            &[
                cell("<w:vMerge/>", &p("")),
                cell(r#"<w:tcW w:w="1000" w:type="dxa"/>"#, &p("B2")),
                cell(r#"<w:tcW w:w="1000" w:type="dxa"/>"#, &p("C2")),
            ]
            .concat(),
        ),
    ]
    .concat();
    let orphan_xml = table(
        "",
        &grid(&[1000]),
        &row("", &cell(r#"<w:vMerge w:val="continue"/>"#, &p("Orphan"))),
    );
    let table_xml = format!("{}{}", table("", "", &rows), orphan_xml);
    let import = parse_docx_table_import(&package(&doc(&table_xml), STYLES_XML, THEME_XML));
    let layout = build_layout(&import.tables[0], &import.styles);
    assert_eq!(import.tables[0].column_count(), 4);
    let origin = &layout.rows[0].cells[0].open;
    assert!(origin.contains(r#"colspan="2""#));
    assert!(origin.contains(r#"rowspan="2""#));
    assert!(layout.rows[1].cells[0].continuation);
    assert!(layout.rows[1].cells[1].open.contains(r#"data-grid-col="2""#));
    assert!(layout.rows[1].cells[2].open.contains(r#"data-grid-col="3""#));
    let orphan = build_layout(&import.tables[1], &import.styles);
    assert!(!orphan.rows[0].cells[0].continuation);
    assert!(!orphan.rows[0].cells[0].open.contains("rowspan="));
}

#[test]
fn column_width_fallback_padding_and_no_all_zero_colgroup() {
    let rows = [
        row(
            "",
            &[
                cell(r#"<w:tcW w:w="1500" w:type="dxa"/>"#, &p("A")),
                cell(
                    r#"<w:tcW w:w="3000" w:type="dxa"/><w:gridSpan w:val="2"/>"#,
                    &p("BC"),
                ),
            ]
            .concat(),
        ),
        row(
            "",
            &[
                cell("", &p("A2")),
                cell(r#"<w:gridSpan w:val="2"/>"#, &p("B2C2")),
            ]
            .concat(),
        ),
    ]
    .concat();
    let table_xml = table(r#"<w:tblLayout w:type="fixed"/>"#, "", &rows);
    let import = parse_docx_table_import(&package(&doc(&table_xml), STYLES_XML, THEME_XML));
    let layout = build_layout(&import.tables[0], &import.styles);
    assert!(layout.table_open.contains(r#"data-grid="1500 1500 1500""#));
    assert_eq!(layout.table_open.matches(r#"data-twips="1500""#).count(), 3);
    assert!(layout.rows[0].cells[1].open.contains("width:200px;"));
    assert!(layout.rows[1].cells[0].open.contains("width:100px;"));
    assert!(layout.rows[1].cells[1].open.contains("width:200px;"));

    let no_widths = table(
        "",
        "",
        &row("", &[cell("", &p("One")), cell("", &p("Two"))].concat()),
    );
    let import = parse_docx_table_import(&package(&doc(&no_widths), STYLES_XML, THEME_XML));
    let layout = build_layout(&import.tables[0], &import.styles);
    assert!(!layout.table_open.contains("<colgroup>"));
    assert!(!layout.table_open.contains("width:0px"));
}

#[test]
fn grid_before_and_after_emit_placeholder_cells() {
    let table_xml = table(
        "",
        &grid(&[1000, 1000, 1000, 1000]),
        &row(
            r#"<w:gridBefore w:val="1"/><w:gridAfter w:val="1"/>"#,
            &cell(
                r#"<w:tcW w:w="2000" w:type="dxa"/><w:gridSpan w:val="2"/>"#,
                &p("Middle"),
            ),
        ),
    );
    let bytes = package(&doc(&table_xml), STYLES_XML, THEME_XML);
    let import = parse_docx_table_import(&bytes);
    let layout = build_layout(&import.tables[0], &import.styles);
    assert_eq!(layout.rows[0].grid_before, 1);
    assert_eq!(layout.rows[0].grid_after, 1);
    assert_eq!(layout.rows[0].grid_after_start, 3);
    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert fixture");
    assert!(html.contains(r#"data-grid-gap="before" data-grid-col="0""#));
    assert!(html.contains(r#"data-grid-gap="after" data-grid-col="3""#));
    assert!(html.contains(r#"colspan="2""#));
    assert!(html.contains(r#"data-grid-col="1""#));
}

#[test]
fn tbl_header_rows_theads_and_row_height_zero() {
    let rows = [
        row(
            r#"<w:tblHeader/><w:cantSplit/><w:trHeight w:val="240" w:hRule="atLeast"/>"#,
            &cell("", &p("H1")),
        ),
        row(
            r#"<w:tblHeader w:val="1"/><w:trHeight w:val="0"/>"#,
            &cell("", &p("H2")),
        ),
        row("", &cell("", &p("Body"))),
        row(r#"<w:tblHeader w:val="1"/>"#, &cell("", &p("Late"))),
    ]
    .concat();
    let table_xml = table("", &grid(&[2000]), &rows);
    let bytes = package(&doc(&table_xml), STYLES_XML, THEME_XML);
    let import = parse_docx_table_import(&bytes);
    let layout = build_layout(&import.tables[0], &import.styles);
    assert_eq!(layout.header_rows, 2);
    assert!(layout.table_open.contains(r#"data-tbl-header-rows="2""#));
    assert!(layout.table_open.contains(r#"data-docs-tbl-repeat="1""#));
    assert!(layout.rows[0].open.contains(r#"data-tbl-header="1""#));
    assert!(layout.rows[0].open.contains(r#"data-cant-split="1""#));
    assert!(layout.rows[0].open.contains(r#"height:16px"#));
    assert!(layout.rows[1].open.contains(r#"data-height="0""#));
    assert!(!layout.rows[1].open.contains("height:0px"));
    let header_cell = &layout.rows[0].cells[0].open;
    assert!(header_cell.starts_with("<th"));
    assert!(header_cell.contains("font-weight:normal;"));
    assert!(header_cell.contains("text-align:left;"));
    assert!(layout.rows[3].cells[0].open.starts_with("<th"));
    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert fixture");
    assert!(html.contains("<thead>"));
    assert!(html.contains("</thead><tbody>"));
}

#[test]
fn nested_table_in_skipped_vmerge_cell_does_not_desync_cursor() {
    let nested_one = table(
        r#"<w:tblW w:w="1111" w:type="dxa"/>"#,
        &grid(&[1111]),
        &row("", &cell("", &p("Hidden nested"))),
    );
    let nested_two = table(
        r#"<w:tblW w:w="2222" w:type="dxa"/>"#,
        &grid(&[2222]),
        &row("", &cell("", &p("Visible nested"))),
    );
    let rows = [
        row(
            "",
            &[
                cell(
                    r#"<w:vMerge w:val="restart"/>"#,
                    &p("Origin"),
                ),
                cell("", &p("Right")),
            ]
            .concat(),
        ),
        row(
            "",
            &[
                cell(r#"<w:vMerge/>"#, &nested_one),
                cell("", &nested_two),
            ]
            .concat(),
        ),
    ]
    .concat();
    let table_xml = table("", &grid(&[3000, 3000]), &rows);
    let bytes = package(&doc(&table_xml), STYLES_XML, THEME_XML);
    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert fixture");
    assert!(html.contains("Visible nested"));
    assert!(!html.contains("Hidden nested"));
    assert!(html.contains(r#"data-width="2222""#));
    assert!(!html.contains(r#"data-width="1111""#));
}

#[test]
fn no_wrap_style_inheritance_and_margin_pct_nil_defaults() {
    let styles_xml = styles(
        r#"<w:style w:type="table" w:styleId="WrapStyle">
<w:name w:val="Wrap"/>
<w:tcPr><w:noWrap w:val="1"/></w:tcPr>
</w:style>"#,
    );
    let cells = [
        cell("", &p("Inherited")),
        cell(
            r#"<w:noWrap w:val="0"/>
<w:tcMar><w:top w:w="100"/><w:left w:w="500" w:type="pct"/>
<w:bottom w:type="nil"/></w:tcMar>"#,
            &p("Cleared"),
        ),
        cell("<w:noWrap/>", &p("Direct")),
    ]
    .concat();
    let table_xml = table(r#"<w:tblStyle w:val="WrapStyle"/>"#, &grid(&[1000]), &row("", &cells));
    let import = parse_docx_table_import(&package(&doc(&table_xml), &styles_xml, THEME_XML));
    let table = &import.tables[0];
    assert!(table.rows[0].cells[1].no_wrap_specified);
    let layout = build_layout(table, &import.styles);
    assert!(layout.rows[0].cells[0].open.contains("white-space:nowrap;"));
    let cleared = &layout.rows[0].cells[1].open;
    assert!(!cleared.contains("white-space:nowrap;"));
    assert!(cleared.contains("padding-top:6.67px;"));
    assert!(cleared.contains("padding-left:10%;"));
    assert!(cleared.contains("padding-bottom:0px;"));
    assert!(layout.rows[0].cells[2].open.contains("white-space:nowrap;"));
}

#[test]
fn border_nil_override_auto_color_and_dash_style() {
    let styles_xml = styles(
        r#"<w:style w:type="table" w:styleId="BorderStyle">
<w:name w:val="Border"/>
<w:tblPr><w:tblBorders>
<w:top w:val="single" w:sz="8" w:space="0" w:color="112233"/>
<w:bottom w:val="single" w:sz="12" w:space="0" w:color="445566"/>
</w:tblBorders></w:tblPr>
</w:style>"#,
    );
    let table_xml = table(
        r#"<w:tblStyle w:val="BorderStyle"/>
<w:tblBorders><w:top w:val="nil"/></w:tblBorders>"#,
        &grid(&[2000]),
        &row(
            "",
            &cell(
                r#"<w:tcBorders>
<w:left w:val="nil"/><w:right w:val="dashDotStroked" w:sz="12" w:space="0" w:color="Auto"/>
</w:tcBorders>"#,
                &p("Cell"),
            ),
        ),
    );
    let import = parse_docx_table_import(&package(&doc(&table_xml), &styles_xml, THEME_XML));
    let layout = build_layout(&import.tables[0], &import.styles);
    let open = &layout.rows[0].cells[0].open;
    assert!(open.contains("border-top:none;"));
    assert!(open.contains("border-left:none;"));
    assert!(open.contains("border-right:2px dashed #000000;"));
    assert!(open.contains("border-bottom:2px solid #445566;"));
}

#[test]
fn compatibility_note_covers_table_row_cell_and_style_features() {
    let styles_xml = styles(
        r#"<w:style w:type="table" w:styleId="PatternStyle">
<w:name w:val="Pattern"/>
<w:tblStylePr w:type="firstRow"><w:tcPr>
<w:shd w:val="pct25" w:fill="FEDCBA"/>
</w:tcPr></w:tblStylePr>
</w:style>"#,
    );
    let rows = format!(
        r#"<w:tr><w:tblPrEx><w:tblBorders/></w:tblPrEx>{}</w:tr>"#,
        cell(
            r#"<w:hMerge w:val="restart"/><w:tcFitText/>"#,
            &p("Header"),
        )
    );
    let table_xml = table(
        r#"<w:tblStyle w:val="PatternStyle"/>
<w:tblLook w:firstRow="1"/>
<w:tblOverlap w:val="overlap"/>"#,
        &grid(&[2000]),
        &rows,
    );
    let bytes = package(&doc(&table_xml), &styles_xml, THEME_XML);
    let import = parse_docx_table_import(&bytes);
    let layout = build_layout(&import.tables[0], &import.styles);
    let note = layout.compatibility_note.as_deref().unwrap_or("");
    for code in ["tblOverlap", "tblPrEx", "hMerge", "tcFitText", "shading pattern"] {
        assert!(note.contains(code), "missing {code} in {note}");
    }
    assert!(layout.table_open.contains(r#"data-docx-compat=""#));
    let html = crate::storage_docx::convert_docx_to_html(&bytes).expect("convert fixture");
    assert!(html.contains("gb-docx-compat-note"));
    let paragraphs = crate::storage_core::html_to_paragraphs(&html);
    assert!(!paragraphs.iter().any(|text| text.contains("not fully supported")));
}
