//! Offline Rust regression for #4251 — renaming `Pivot Mensal` in the
//! finance workbook must rewrite all nine chart formula references and every
//! other local reference-bearing part without touching strings, external
//! workbook references, structured labels or unrelated charts.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_xml.rs"]
mod xlsx_xml;

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_formula.rs"]
mod xlsx_formula;

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_rename.rs"]
mod xlsx_rename;

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read_repo(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

fn fixture_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let infos = support::zip_entries(bytes).expect("fixture zip entries");
    infos
        .iter()
        .map(|info| {
            let data = support::zip_read_entry(bytes, info).expect("read fixture entry");
            (info.name.clone(), data)
        })
        .collect()
}

fn entry_text(entries: &[(String, Vec<u8>)], name: &str) -> String {
    let data = entries
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| data)
        .unwrap_or_else(|| panic!("missing part {name}"));
    String::from_utf8(data.clone()).unwrap_or_else(|error| panic!("{name} not UTF-8: {error}"))
}

fn entry_bytes(entries: &[(String, Vec<u8>)], name: &str) -> Vec<u8> {
    entries
        .iter()
        .find(|(entry, _)| entry == name)
        .map(|(_, data)| data.clone())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

fn formula_bodies(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    while let Some(relative) = xml[offset..].find("<f") {
        let start = offset + relative;
        let after = &xml[start + 2..];
        let Some(gt) = after.find('>') else {
            break;
        };
        let next = after.as_bytes().first().copied().unwrap_or(b'>');
        if !(next == b'>' || next.is_ascii_whitespace()) {
            offset = start + 2;
            continue;
        }
        let body_start = start + 2 + gt + 1;
        let Some(close_relative) = xml[body_start..].find("</f>") else {
            break;
        };
        let close = body_start + close_relative;
        out.push(xml[body_start..close].to_string());
        offset = close + 4;
    }
    out
}

#[test]
fn finance_workbook_rename_rewrites_all_nine_chart_formulas() {
    let fixture = root().join("bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx");
    let bytes = fs::read(&fixture).expect("finance workbook fixture");
    assert_eq!(
        support::sha256_hex(&bytes),
        "39e3e650a0fd430cb76424c947acb028344a2d0d402df499d548923b6192a33b",
        "fixture identity"
    );
    let mut entries = fixture_entries(&bytes);
    let chart3_before = entry_bytes(&entries, "xl/charts/chart3.xml");
    let chart4_before = entry_bytes(&entries, "xl/charts/chart4.xml");
    let sheet7_before = entry_bytes(&entries, "xl/worksheets/sheet7.xml");

    xlsx_rename::rename_sheet_references(
        &mut entries,
        &[("Pivot Mensal".to_string(), "Monthly Totals".to_string())],
    )
    .expect("rename references");

    let chart1 = entry_text(&entries, "xl/charts/chart1.xml");
    let chart2 = entry_text(&entries, "xl/charts/chart2.xml");
    let expected_chart1 = vec![
        "'Monthly Totals'!B4",
        "'Monthly Totals'!$A$5:$A$28",
        "'Monthly Totals'!$B$5:$B$28",
        "'Monthly Totals'!C4",
        "'Monthly Totals'!$A$5:$A$28",
        "'Monthly Totals'!$C$5:$C$28",
    ];
    let expected_chart2 = vec![
        "'Monthly Totals'!E4",
        "'Monthly Totals'!$A$5:$A$28",
        "'Monthly Totals'!$E$5:$E$28",
    ];
    assert_eq!(formula_bodies(&chart1), expected_chart1, "chart1 formulas");
    assert_eq!(formula_bodies(&chart2), expected_chart2, "chart2 formulas");
    assert_eq!(chart1.matches("Monthly Totals").count(), 6, "chart1 refs");
    assert_eq!(chart2.matches("Monthly Totals").count(), 3, "chart2 refs");
    assert!(!chart1.contains("Pivot Mensal"), "stale chart1 ref");
    assert!(!chart2.contains("Pivot Mensal"), "stale chart2 ref");

    // Range anchors, titles, styling and the other charts stay untouched.
    assert!(chart1.contains("<a:t>Receita vs Despesa — mensal</a:t>"));
    assert!(chart1.contains(r#"val="2E7D5B""#) && chart1.contains(r#"val="C1443C""#));
    assert_eq!(entry_bytes(&entries, "xl/charts/chart3.xml"), chart3_before);
    assert_eq!(entry_bytes(&entries, "xl/charts/chart4.xml"), chart4_before);
    assert_eq!(entry_bytes(&entries, "xl/worksheets/sheet7.xml"), sheet7_before);
    assert!(
        entry_text(&entries, "xl/worksheets/sheet7.xml").contains("Pivot Mensal"),
        "worksheet text must survive the rename"
    );
    assert!(
        entry_text(&entries, "xl/workbook.xml").contains("'Dados'!$A$1:$M$457"),
        "unrelated defined name stays intact"
    );
}

#[test]
fn rename_back_restores_every_chart_part_byte_for_byte() {
    let fixture = root().join("bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx");
    let bytes = fs::read(&fixture).expect("finance workbook fixture");
    let mut entries = fixture_entries(&bytes);
    let chart1_before = entry_bytes(&entries, "xl/charts/chart1.xml");
    let chart2_before = entry_bytes(&entries, "xl/charts/chart2.xml");
    let chart3_before = entry_bytes(&entries, "xl/charts/chart3.xml");
    let chart4_before = entry_bytes(&entries, "xl/charts/chart4.xml");
    let workbook_before = entry_bytes(&entries, "xl/workbook.xml");

    xlsx_rename::rename_sheet_references(
        &mut entries,
        &[("Pivot Mensal".to_string(), "Monthly Totals".to_string())],
    )
    .expect("rename to Monthly Totals");
    xlsx_rename::rename_sheet_references(
        &mut entries,
        &[("Monthly Totals".to_string(), "Pivot Mensal".to_string())],
    )
    .expect("rename back to Pivot Mensal");

    assert_eq!(
        entry_bytes(&entries, "xl/charts/chart1.xml"),
        chart1_before,
        "chart1 must return to its original nine-checked formulas and styling"
    );
    assert_eq!(entry_bytes(&entries, "xl/charts/chart2.xml"), chart2_before);
    assert_eq!(entry_bytes(&entries, "xl/charts/chart3.xml"), chart3_before);
    assert_eq!(entry_bytes(&entries, "xl/charts/chart4.xml"), chart4_before);
    assert_eq!(entry_bytes(&entries, "xl/workbook.xml"), workbook_before);
    assert_eq!(
        formula_bodies(&entry_text(&entries, "xl/charts/chart1.xml")),
        vec![
            "'Pivot Mensal'!B4",
            "'Pivot Mensal'!$A$5:$A$28",
            "'Pivot Mensal'!$B$5:$B$28",
            "'Pivot Mensal'!C4",
            "'Pivot Mensal'!$A$5:$A$28",
            "'Pivot Mensal'!$C$5:$C$28",
        ],
        "chart1 round-trip formulas"
    );
}

#[test]
fn stale_chart_reference_fails_even_with_plausible_cached_points() {
    let stale = concat!(
        r#"<chartSpace xmlns="http://schemas.openxmlformats.org/drawingml/2006/chart"><chart><plotArea><barChart>"#,
        r#"<ser><cat><numRef><f>'Monthly Totals'!$A$5:$A$28</f><numCache><ptCount val="2"/>"#,
        r#"<pt idx="0"><v>1</v></pt><pt idx="1"><v>2</v></pt></numCache></numRef></cat>"#,
        r#"<val><numRef><f>'Pivot Mensal'!$B$5:$B$28</f><numCache><ptCount val="2"/>"#,
        r#"<pt idx="0"><v>10</v></pt><pt idx="1"><v>20</v></pt></numCache></numRef></val></ser>"#,
        r#"</barChart></plotArea></chart></chartSpace>"#
    );
    let entries = vec![("xl/charts/chart1.xml".to_string(), stale.as_bytes().to_vec())];
    let error = xlsx_rename::validate_chart_sheet_references(
        &entries,
        &["Monthly Totals".to_string()],
    )
    .expect_err("a stale local chart sheet reference must be rejected");
    assert!(error.contains("xl/charts/chart1.xml"), "{error}");
    assert!(error.contains("Pivot Mensal"), "{error}");
    assert!(error.contains("does not exist"), "{error}");

    let safe = concat!(
        r#"<chartSpace xmlns="http://schemas.openxmlformats.org/drawingml/2006/chart"><chart><plotArea><barChart>"#,
        r#"<ser><cat><numRef><f>'Monthly Totals'!$A$5:$A$28</f></numRef></cat>"#,
        r#"<val><numRef><f>'Monthly Totals'!$B$5:$B$28</f></numRef></val></ser>"#,
        r#"<ser><cat><strRef><f>'[Other.xlsx]Pivot Mensal'!$A$5:$A$28</f></strRef></cat>"#,
        r#"<val><numRef><f>'Monthly Totals'!$C$5:$C$28</f><numCache><ptCount val="0"/></numCache></numRef></val></ser>"#,
        r#"</barChart></plotArea></chart></chartSpace>"#
    );
    let safe_entries = vec![("xl/charts/chart2.xml".to_string(), safe.as_bytes().to_vec())];
    xlsx_rename::validate_chart_sheet_references(&safe_entries, &["Monthly Totals".to_string()])
        .expect("external workbook references are not local sheet references");

    let literal = r#"<chartSpace><chart><plotArea><barChart><ser><val><numRef><f>"Pivot Mensal!"</f></numRef></val></ser></barChart></plotArea></chart></chartSpace>"#;
    let literal_entries = vec![("xl/charts/chart3.xml".to_string(), literal.as_bytes().to_vec())];
    xlsx_rename::validate_chart_sheet_references(&literal_entries, &["Monthly Totals".to_string()])
        .expect("a string literal is not a sheet reference");
}

#[test]
fn apostrophe_rename_preserves_strings_foreign_refs_and_similar_tabs() {
    let worksheet = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><f>'Pivot Mensal'!A1</f></c>"#,
        r#"<c r="B1"><f>"Pivot Mensal!"</f></c>"#,
        r#"<c r="C1"><f>'[Other.xlsx]Pivot Mensal'!A1</f></c>"#,
        r#"<c r="D1"><f>'Pivot Mensal 2'!A1</f></c>"#,
        r#"<c r="E1"><f>'Pivot Mensal'!$A$5:$A$28</f></c>"#,
        r#"<c r="F1"><f>Table1[Pivot Mensal!]</f></c>"#,
        r#"<c r="G1"><f>'Pivot Mensal'!A1+'Pivot Mensal'!B2</f></c></row></sheetData>"#,
        r#"<hyperlinks><hyperlink ref="A1" location="'Pivot Mensal'!A1"/></hyperlinks>"#,
        r#"<dataValidations count="1"><dataValidation type="list" formula1="'Pivot Mensal'!$A$1:$A$5" formula2="&quot;Pivot Mensal!&quot;"/></dataValidations>"#,
        r#"<conditionalFormatting sqref="B1"><cfRule type="expression"><formula>'Pivot Mensal'!B1&gt;0</formula></cfRule></conditionalFormatting>"#,
        r#"<extLst><ext uri="{X}"><x14:conditionalFormattings xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main" xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#,
        r#"<x14:conditionalFormatting><x14:cfRule type="expression"><xm:f>'Pivot Mensal'!C1&gt;0</xm:f></x14:cfRule></x14:conditionalFormatting>"#,
        r#"</x14:conditionalFormattings></ext></extLst></worksheet>"#
    );
    let workbook = concat!(
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><definedNames>"#,
        r#"<definedName name="_xlnm.Print_Area" localSheetId="2">'Pivot Mensal'!$A$1:$B$10,'Dados'!$A$1</definedName>"#,
        r#"<definedName name="ScopedTotal" localSheetId="2">'Pivot Mensal'!$C$1</definedName>"#,
        r#"<definedName name="Similar" localSheetId="0">'Pivot Mensal 2'!$A$1</definedName>"#,
        r#"</definedNames></workbook>"#
    );
    let rels = concat!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r##"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#'Pivot Mensal'!A1"/>"##,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.test/#Pivot%20Mensal!A1" TargetMode="External"/>"#,
        r##"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="#%27Pivot%20Mensal%27!A1"/>"##,
        r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="sheet1.xml"/>"#,
        r#"</Relationships>"#
    );
    let pivot = concat!(
        r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cacheSource type="worksheet"><worksheetSource ref="A1:B5" sheet="Pivot Mensal"/></cacheSource>"#,
        r#"</pivotCacheDefinition>"#
    );
    let external = r#"<externalLink xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><externalBook><sheetNames><sheetName val="Pivot Mensal"/></sheetNames></externalBook></externalLink>"#;
    let mut entries = vec![
        ("xl/worksheets/sheet1.xml".to_string(), worksheet.as_bytes().to_vec()),
        ("xl/worksheets/_rels/sheet1.xml.rels".to_string(), rels.as_bytes().to_vec()),
        ("xl/workbook.xml".to_string(), workbook.as_bytes().to_vec()),
        ("xl/pivotCache/pivotCacheDefinition1.xml".to_string(), pivot.as_bytes().to_vec()),
        ("xl/externalLinks/externalLink1.xml".to_string(), external.as_bytes().to_vec()),
    ];
    let external_before = entry_bytes(&entries, "xl/externalLinks/externalLink1.xml");

    xlsx_rename::rename_sheet_references(
        &mut entries,
        &[("Pivot Mensal".to_string(), "Director's Review".to_string())],
    )
    .expect("rename references");

    let sheet = entry_text(&entries, "xl/worksheets/sheet1.xml");
    let renamed = "'Director''s Review'!";
    assert!(sheet.contains(&format!("<f>{renamed}A1</f>")), "{sheet}");
    assert!(sheet.contains(r#"<f>"Pivot Mensal!"</f>"#), "{sheet}");
    assert!(sheet.contains("<f>'[Other.xlsx]Pivot Mensal'!A1</f>"), "{sheet}");
    assert!(sheet.contains("<f>'Pivot Mensal 2'!A1</f>"), "{sheet}");
    assert!(sheet.contains(&format!("<f>{renamed}$A$5:$A$28</f>")), "{sheet}");
    assert!(sheet.contains("<f>Table1[Pivot Mensal!]</f>"), "{sheet}");
    assert!(
        sheet.contains(&format!("<f>{renamed}A1+{renamed}B2</f>")),
        "{sheet}"
    );
    assert!(
        sheet.contains(r#"location="&apos;Director&apos;&apos;s Review&apos;!A1""#),
        "{sheet}"
    );
    assert!(
        sheet.contains("formula1=\"&apos;Director&apos;&apos;s Review&apos;!$A$1:$A$5\""),
        "{sheet}"
    );
    assert!(
        sheet.contains("formula2=\"&quot;Pivot Mensal!&quot;\""),
        "{sheet}"
    );
    assert!(
        sheet.contains("<formula>&apos;Director&apos;&apos;s Review&apos;!B1&gt;0</formula>")
            || sheet.contains("<formula>'Director''s Review'!B1&gt;0</formula>"),
        "{sheet}"
    );
    assert!(
        sheet.contains("<xm:f>&apos;Director&apos;&apos;s Review&apos;!C1&gt;0</xm:f>")
            || sheet.contains("<xm:f>'Director''s Review'!C1&gt;0</xm:f>"),
        "{sheet}"
    );

    let workbook_after = entry_text(&entries, "xl/workbook.xml");
    assert!(
        workbook_after.contains("'Director''s Review'!$A$1:$B$10,'Dados'!$A$1"),
        "{workbook_after}"
    );
    assert!(
        workbook_after.contains("'Director''s Review'!$C$1"),
        "{workbook_after}"
    );
    assert!(
        workbook_after.contains("'Pivot Mensal 2'!$A$1"),
        "{workbook_after}"
    );

    let rels_after = entry_text(&entries, "xl/worksheets/_rels/sheet1.xml.rels");
    assert!(
        rels_after.contains("Target=\"#&apos;Director&apos;&apos;s Review&apos;!A1\""),
        "{rels_after}"
    );
    assert!(
        rels_after.contains("Target=\"https://example.test/#Pivot%20Mensal!A1\" TargetMode=\"External\""),
        "external hyperlink must stay untouched: {rels_after}"
    );
    assert!(
        rels_after.contains("Target=\"#&apos;Director&apos;&apos;s%20Review&apos;!A1\""),
        "{rels_after}"
    );

    let pivot_after = entry_text(&entries, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(
        pivot_after.contains("sheet=\"Director&apos;s Review\""),
        "{pivot_after}"
    );
    assert!(!pivot_after.contains("Pivot Mensal"), "{pivot_after}");
    assert_eq!(
        entry_bytes(&entries, "xl/externalLinks/externalLink1.xml"),
        external_before,
        "external links are never dereferenced or rewritten"
    );
}

#[test]
fn unparseable_reference_part_aborts_before_committing_any_rename() {
    let workbook = r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><definedNames><definedName name="Total">'Pivot Mensal'!$A$1</definedName></definedNames></workbook>"#;
    let chart = r#"<chartSpace xmlns="http://schemas.openxmlformats.org/drawingml/2006/chart"><chart><plotArea><barChart><ser><val><numRef><f>'Pivot Mensal'!$B$5:$B$28</f></numRef></val></ser></barChart></plotArea></chart></chartSpace>"#;
    let malformed = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1"><f attr</f></c></row></sheetData></worksheet>"#;
    let mut entries = vec![
        ("xl/workbook.xml".to_string(), workbook.as_bytes().to_vec()),
        ("xl/charts/chart1.xml".to_string(), chart.as_bytes().to_vec()),
        ("xl/worksheets/sheet1.xml".to_string(), malformed.as_bytes().to_vec()),
    ];
    let before = entries.clone();
    let error = xlsx_rename::rename_sheet_references(
        &mut entries,
        &[("Pivot Mensal".to_string(), "Monthly Totals".to_string())],
    )
    .expect_err("malformed worksheet must abort the rename");
    assert!(
        error.contains("xl/worksheets/sheet1.xml"),
        "offending part missing from error: {error}"
    );
    assert!(
        error.contains("unsafe reference-bearing XML"),
        "reason missing from error: {error}"
    );
    assert_eq!(entries, before, "no part may be partially renamed");
}

#[test]
fn complete_save_path_forwards_renames_into_chart_patch_and_model_refs() {
    let passthrough = read_repo("botserver/crates/botsheet/src/storage/xlsx_passthrough.rs");
    assert!(
        passthrough.contains("apply_workbook_changes(&mut entries, &resolution)?;"),
        "rename reference rewrite stays in the save path"
    );
    assert!(
        passthrough.contains("patch_chart_entries(&mut entries, sheet, &renames)?;"),
        "chart patch must receive the rename map"
    );
    assert!(
        passthrough.contains("validate_chart_sheet_references(&entries, &sheet_names)?;"),
        "rename saves must reject stale local chart references"
    );
    let worksheets = read_repo("botserver/crates/botsheet/src/handlers/worksheets.rs");
    assert!(
        worksheets.contains("rename_worksheet_model(&mut sheet, idx, name)"),
        "the rename endpoint must propagate the rename into the live model"
    );
    let chart_patch = read_repo("botserver/crates/botsheet/src/storage/xlsx_chart_patch.rs");
    assert!(
        chart_patch.contains("renames: &[(String, String)]"),
        "chart patch accepts renames"
    );
    assert!(
        chart_patch.contains("sheet_index, renames"),
        "chart patch compares model series under the renamed sheet names"
    );
    let chart_xml = read_repo("botserver/crates/botsheet/src/storage/xlsx_chart_xml.rs");
    assert!(
        chart_xml.contains("rename_formula_sheet_refs(value, renames)")
            && chart_xml.contains("rename_formula_sheet_refs(&values_ref, renames)"),
        "chart emission maps retained model references through the rename"
    );
    let workbook = read_repo("botserver/crates/botsheet/src/storage/xlsx_workbook.rs");
    assert!(
        workbook.contains("pub(crate) fn renames(&self) -> Vec<(String, String)>"),
        "resolution exposes a single rename map"
    );
}
