//! Deterministic prefixed FIN-204-shaped XLSX fixture (#4249).
//!
//! One `Daily review` worksheet, 15 rows × 8 columns = 120 cells, 12 formulas,
//! six merges and shared strings, serialized with default, `x:` and arbitrary
//! prefixes, prefixed relationship attributes, reordered attributes, multiline
//! start tags and foreign-namespace elements that must be ignored.

use crate::types::MergedCell;
use botsheet_core::engine::value::format_number;

pub(super) const S_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub(super) const R_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(super) const PKG_REL_NS: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships";
pub(super) const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const WORKSHEET_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
const STYLES_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const SHARED_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings";

pub(super) struct Style {
    pub(super) main: String,
    pub(super) rel: String,
    pub(super) rels: String,
    pub(super) ct: String,
    pub(super) multiline: bool,
}

pub(super) fn default_style() -> Style {
    Style {
        main: String::new(),
        rel: "r".to_string(),
        rels: String::new(),
        ct: String::new(),
        multiline: false,
    }
}

pub(super) fn x_style() -> Style {
    Style {
        main: "x".to_string(),
        rel: "rel".to_string(),
        rels: "pr".to_string(),
        ct: "ct".to_string(),
        multiline: true,
    }
}

pub(super) fn alt_style() -> Style {
    Style {
        main: "ss".to_string(),
        rel: "r2".to_string(),
        rels: "p".to_string(),
        ct: "t".to_string(),
        multiline: true,
    }
}

pub(super) fn q(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

fn ns_decl(prefix: &str, ns: &str) -> String {
    if prefix.is_empty() {
        format!("xmlns=\"{ns}\"")
    } else {
        format!("xmlns:{prefix}=\"{ns}\"")
    }
}

fn headers() -> [&'static str; 8] {
    [
        "Category",
        "Owner",
        "Code",
        "Budget",
        "Actual",
        "Variance",
        "Utilization",
        "Notes",
    ]
}

fn shared_texts() -> Vec<String> {
    let mut texts: Vec<String> = headers().iter().map(|text| text.to_string()).collect();
    for row in 2..=15u32 {
        texts.push(format!("Item {row}"));
        texts.push(format!("Note {row}"));
    }
    texts
}

pub(super) fn fin204_merges() -> Vec<MergedCell> {
    vec![
        MergedCell { start_row: 0, start_col: 0, end_row: 0, end_col: 1 },
        MergedCell { start_row: 0, start_col: 2, end_row: 0, end_col: 3 },
        MergedCell { start_row: 0, start_col: 4, end_row: 0, end_col: 5 },
        MergedCell { start_row: 0, start_col: 6, end_row: 0, end_col: 7 },
        MergedCell { start_row: 14, start_col: 0, end_row: 14, end_col: 1 },
        MergedCell { start_row: 14, start_col: 2, end_row: 14, end_col: 3 },
    ]
}

pub(super) const MERGE_REFS: [&str; 6] = [
    "A1:B1", "C1:D1", "E1:F1", "G1:H1", "A15:B15", "C15:D15",
];

fn workbook_xml(style: &Style) -> String {
    let root = q(&style.main, "workbook");
    let sheets = q(&style.main, "sheets");
    let sheet = q(&style.main, "sheet");
    let sheet_tag = if style.multiline {
        format!(
            "<{sheet}\n      sheetId=\"1\"\n      name=\"Daily review\"\n      {}:id=\"rId1\"/>",
            style.rel
        )
    } else {
        format!(
            "<{sheet} name=\"Daily review\" sheetId=\"1\" {}:id=\"rId1\"/>",
            style.rel
        )
    };
    let foreign = format!(
        "<ext:sheet xmlns:ext=\"urn:example:extension\" name=\"Ghost\" sheetId=\"9\" {}:id=\"rId99\"/>",
        style.rel
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<{root} {} {}><{sheets}>{sheet_tag}{foreign}</{sheets}></{root}>",
        ns_decl(&style.main, S_NS),
        ns_decl(&style.rel, R_NS)
    )
}

pub(super) fn workbook_rels_xml(style: &Style, target: Option<&str>, ambiguous: bool) -> String {
    let root = q(&style.rels, "Relationships");
    let rel = q(&style.rels, "Relationship");
    let mut body = String::new();
    if let Some(target) = target {
        body.push_str(&format!(
            "<{rel} Id=\"rId1\" Type=\"{}\" Target=\"{target}\"/>",
            WORKSHEET_REL
        ));
        if ambiguous {
            body.push_str(&format!(
                "<{rel} Id=\"rId1\" Type=\"{}\" Target=\"worksheets/other.xml\"/>",
                WORKSHEET_REL
            ));
        }
    }
    body.push_str(&format!(
        "<{rel} Id=\"rId2\" Type=\"{}\" Target=\"styles.xml\"/>",
        STYLES_REL
    ));
    body.push_str(&format!(
        "<{rel} Id=\"rId3\" Type=\"{}\" Target=\"sharedStrings.xml\"/>",
        SHARED_REL
    ));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<{root} {}>{body}</{root}>",
        ns_decl(&style.rels, PKG_REL_NS)
    )
}

fn content_types_xml(style: &Style) -> String {
    let root = q(&style.ct, "Types");
    let default = q(&style.ct, "Default");
    let override_tag = q(&style.ct, "Override");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<{root} {}>\
<{default} Extension=\"xml\" ContentType=\"application/xml\"/>\
<{override_tag} PartName=\"/xl/worksheets/sheet1.xml\" \
ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
</{root}>",
        ns_decl(&style.ct, CT_NS)
    )
}

fn shared_strings_xml(style: &Style) -> String {
    let root = q(&style.main, "sst");
    let si = q(&style.main, "si");
    let t = q(&style.main, "t");
    let texts = shared_texts();
    let mut body = String::new();
    for text in &texts {
        body.push_str(&format!("<{si}><{t}>{text}</{t}></{si}>"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<{root} {} count=\"{}\" uniqueCount=\"{}\">{body}</{root}>",
        ns_decl(&style.main, S_NS),
        texts.len(),
        texts.len()
    )
}

fn styles_xml(style: &Style) -> String {
    let root = q(&style.main, "styleSheet");
    let num_fmts = q(&style.main, "numFmts");
    let num_fmt = q(&style.main, "numFmt");
    let cell_xfs = q(&style.main, "cellXfs");
    let xf = q(&style.main, "xf");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<{root} {}><{num_fmts} count=\"1\">\
<{num_fmt} numFmtId=\"164\" formatCode=\"0.00%\"/></{num_fmts}>\
<{cell_xfs} count=\"2\"><{xf} numFmtId=\"0\"/>\
<{xf} numFmtId=\"164\" applyNumberFormat=\"1\"/></{cell_xfs}></{root}>",
        ns_decl(&style.main, S_NS)
    )
}

pub(super) fn fin204_text(row: u32, col: u32) -> Option<String> {
    if row == 1 {
        return Some(headers()[col as usize].to_string());
    }
    match col {
        0 => Some(format!("Item {row}")),
        7 => Some(format!("Note {row}")),
        _ => None,
    }
}

pub(super) fn fin204_formula(row: u32, col: u32) -> Option<(String, String)> {
    if !(7..=12).contains(&row) {
        return None;
    }
    match col {
        5 => Some((format!("D{row}-E{row}"), "0".to_string())),
        6 => Some((format!("IFERROR(E{row}/D{row},0)"), "1".to_string())),
        _ => None,
    }
}

pub(super) fn fin204_number(row: u32, col: u32) -> Option<f64> {
    if row == 1 {
        return None;
    }
    let formula_row = (7..=12).contains(&row);
    match col {
        1 => Some(f64::from(100 + row)),
        2 => Some(f64::from(200 + row)),
        3 => Some(if formula_row { 24.0 } else { f64::from(20 + row) }),
        4 => Some(if formula_row { 24.0 } else { f64::from(18 + row) }),
        5 if !formula_row => Some(f64::from(10 + row)),
        6 if !formula_row => Some(f64::from(20 + row)),
        _ => None,
    }
}

fn cell_xml(style: &Style, row: u32, col: u32) -> String {
    let mp = &style.main;
    let c = q(mp, "c");
    let v = q(mp, "v");
    let reference = format!("{}{}", super::xlsx_write::get_col_letter(col + 1), row);
    let text = fin204_text(row, col);
    let mut attrs: Vec<String> = Vec::new();
    if row == 7 && col == 4 {
        if style.multiline {
            attrs.push("s=\"21\"".to_string());
            attrs.push(format!("r=\"{reference}\""));
        } else {
            attrs.push(format!("r=\"{reference}\""));
            attrs.push("s=\"21\"".to_string());
        }
    } else if row == 7 && col == 5 {
        attrs.push(format!("r=\"{reference}\""));
        attrs.push("s=\"22\"".to_string());
    } else if row == 7 && col == 6 {
        attrs.push(format!("r=\"{reference}\""));
        attrs.push("s=\"23\"".to_string());
    } else if text.is_some() {
        if style.multiline {
            attrs.push("t=\"s\"".to_string());
            attrs.push(format!("r=\"{reference}\""));
        } else {
            attrs.push(format!("r=\"{reference}\""));
            attrs.push("t=\"s\"".to_string());
        }
    } else {
        attrs.push(format!("r=\"{reference}\""));
    }
    let open = if style.multiline {
        format!("<{c}\n      {}>", attrs.join("\n      "))
    } else {
        format!("<{c} {}>", attrs.join(" "))
    };
    let body = if let Some(text) = text {
        let index = shared_texts()
            .iter()
            .position(|candidate| candidate == &text)
            .expect("fixture shared string");
        format!("<{v}>{index}</{v}>")
    } else if let Some((formula, cached)) = fin204_formula(row, col) {
        let f = q(mp, "f");
        format!("<{f}>{formula}</{f}><{v}>{cached}</{v}>")
    } else {
        let number = fin204_number(row, col).expect("fixture number");
        format!("<{v}>{}</{v}>", format_number(number))
    };
    format!("{open}{body}</{c}>")
}

fn worksheet_xml(style: &Style) -> String {
    let mp = &style.main;
    let root = q(mp, "worksheet");
    let dimension = q(mp, "dimension");
    let sheet_data = q(mp, "sheetData");
    let row_q = q(mp, "row");
    let merge_cells = q(mp, "mergeCells");
    let merge_cell = q(mp, "mergeCell");
    let cond = q(mp, "conditionalFormatting");
    let cf_rule = q(mp, "cfRule");
    let formula = q(mp, "formula");
    let mut rows = String::new();
    for row in 1..=15u32 {
        if style.multiline {
            rows.push_str(&format!("<{row_q}\n      r=\"{row}\">"));
        } else {
            rows.push_str(&format!("<{row_q} r=\"{row}\">"));
        }
        for col in 0..8u32 {
            rows.push_str(&cell_xml(style, row, col));
        }
        rows.push_str(&format!("</{row_q}>"));
    }
    rows.push_str(
        "<ext:row xmlns:ext=\"urn:example:extension\" r=\"99\">\
<ext:c r=\"Z99\"><ext:v>999</ext:v></ext:c></ext:row>",
    );
    let mut merges = format!("<{merge_cells} count=\"6\">");
    for reference in MERGE_REFS {
        merges.push_str(&format!("<{merge_cell} ref=\"{reference}\"/>"));
    }
    merges.push_str(&format!("</{merge_cells}>"));
    let conditional = format!(
        "<{cond} sqref=\"G7:G12\"><{cf_rule} type=\"cellIs\" dxfId=\"0\" priority=\"1\" \
operator=\"lessThan\"><{formula}>0.5</{formula}></{cf_rule}></{cond}>"
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<{root} {} {}><{dimension} ref=\"A1:H15\"/>\
<{sheet_data}>{rows}</{sheet_data}>{merges}{conditional}</{root}>",
        ns_decl(mp, S_NS),
        ns_decl(&style.rel, R_NS)
    )
}

pub(super) fn fin204_entries_with(
    style: &Style,
    target: Option<&str>,
    ambiguous: bool,
) -> Vec<(String, Vec<u8>)> {
    vec![
        ("[Content_Types].xml".to_string(), content_types_xml(style).into_bytes()),
        (
            "_rels/.rels".to_string(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" \
Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" \
Target=\"xl/workbook.xml\"/></Relationships>"
                .as_bytes()
                .to_vec(),
        ),
        ("xl/workbook.xml".to_string(), workbook_xml(style).into_bytes()),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            workbook_rels_xml(style, target, ambiguous).into_bytes(),
        ),
        ("xl/worksheets/sheet1.xml".to_string(), worksheet_xml(style).into_bytes()),
        ("xl/styles.xml".to_string(), styles_xml(style).into_bytes()),
        ("xl/sharedStrings.xml".to_string(), shared_strings_xml(style).into_bytes()),
    ]
}

pub(super) fn fin204_entries(style: &Style) -> Vec<(String, Vec<u8>)> {
    fin204_entries_with(style, Some("worksheets/sheet1.xml"), false)
}

pub(super) fn replace_entry(
    entries: &mut Vec<(String, Vec<u8>)>,
    name: &str,
    text: String,
) {
    if let Some(entry) = entries.iter_mut().find(|(part, _)| part == name) {
        entry.1 = text.into_bytes();
    }
}

pub(super) fn entries_text(entries: &[(String, Vec<u8>)], name: &str) -> String {
    entries
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| String::from_utf8_lossy(data).to_string())
        .unwrap_or_else(|| panic!("missing entry {name}"))
}

