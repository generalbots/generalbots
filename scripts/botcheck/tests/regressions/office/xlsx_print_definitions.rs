//! Offline Rust regression for issue #4264: XLSX local print areas and repeated
//! titles must survive quoted sheet names with commas/apostrophes, local sheet
//! scope, import and save. No browser, Python or Node process is started.

use std::fs;
use std::path::PathBuf;

#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_xml.rs"]
mod xlsx_xml;
#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_print_names.rs"]
mod xlsx_print_names;
#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_formula.rs"]
mod xlsx_formula;
#[path = "../../../../../botserver/crates/botsheet/src/storage/xlsx_rename.rs"]
mod xlsx_rename;

use xlsx_print_names::{extract_print_definitions, split_defined_union};

const S_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_repo(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn workbook_xml(defined_names: &[(&str, Option<usize>, &str)]) -> String {
    let mut names = String::new();
    for (name, local, address) in defined_names {
        let local_attr = local
            .map(|index| format!(r#" localSheetId="{index}""#))
            .unwrap_or_default();
        names.push_str(&format!(
            r#"<definedName name="{name}"{local_attr}>{address}</definedName>"#
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{S_NS}"><sheets/><definedNames>{names}</definedNames></workbook>"#
    )
}

fn sheet_names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn quoted_comma_sheet_keeps_both_print_areas_and_repeated_row_titles() {
    let xml = workbook_xml(&[
        (
            "_xlnm.Print_Area",
            Some(0),
            "'Revenue, West'!$A$6:$J$78,'Revenue, West'!$M$6:$O$20",
        ),
        ("_xlnm.Print_Titles", Some(0), "'Revenue, West'!$1:$2"),
    ]);
    let definitions = extract_print_definitions(&xml, &sheet_names(&["Revenue, West"]));
    assert_eq!(
        definitions.areas.get(&0),
        Some(&vec!["A6:J78".to_string(), "M6:O20".to_string()]),
        "two areas must survive and no fabricated area may be added"
    );
    let titles = definitions.titles.get(&0).expect("row titles scoped to sheet 0");
    assert_eq!(titles.rows.as_deref(), Some("1:2"));
    assert_eq!(titles.columns, None, "quoted comma must not become a column title");

    let address = "'Revenue, West'!$A$6:$J$78,'Revenue, West'!$M$6:$O$20";
    assert_eq!(
        split_defined_union(address),
        vec![
            "'Revenue, West'!$A$6:$J$78",
            "'Revenue, West'!$M$6:$O$20"
        ]
    );
}

#[test]
fn county_ranking_control_and_doubled_apostrophe_keep_scope_and_mixed_titles() {
    let control = workbook_xml(&[
        ("_xlnm.Print_Area", Some(0), "'County Ranking'!$A$6:$J$78"),
        ("_xlnm.Print_Titles", Some(0), "'County Ranking'!$1:$2"),
    ]);
    let parsed = extract_print_definitions(&control, &sheet_names(&["County Ranking"]));
    assert_eq!(
        parsed.areas.get(&0),
        Some(&vec!["A6:J78".to_string()]),
        "control has one area"
    );
    assert_eq!(
        parsed.titles.get(&0).and_then(|titles| titles.rows.as_deref()),
        Some("1:2")
    );
    assert_eq!(
        parsed.titles.get(&0).and_then(|titles| titles.columns.as_deref()),
        None
    );

    let apostrophe = workbook_xml(&[
        (
            "_xlnm.Print_Area",
            Some(0),
            "'O''Brien, East'!$A$1:$C$4,'O''Brien, East'!$E$1:$F$2",
        ),
        (
            "_xlnm.Print_Titles",
            Some(0),
            "'O''Brien, East'!$1:$2,'O''Brien, East'!$B:$D",
        ),
    ]);
    let parsed = extract_print_definitions(&apostrophe, &sheet_names(&["O'Brien, East"]));
    assert_eq!(
        parsed.areas.get(&0),
        Some(&vec!["A1:C4".to_string(), "E1:F2".to_string()]),
        "doubled apostrophe is part of the quoted sheet name"
    );
    let titles = parsed.titles.get(&0).expect("titles scoped to sheet 0");
    assert_eq!(titles.rows.as_deref(), Some("1:2"));
    assert_eq!(titles.columns.as_deref(), Some("B:D"));
}

#[test]
fn leading_tab_and_same_named_local_definition_on_second_tab_stay_separate() {
    let xml = workbook_xml(&[
        (
            "_xlnm.Print_Area",
            Some(1),
            "'Revenue, West'!$A$6:$J$78,'Revenue, West'!$M$6:$O$20",
        ),
        ("_xlnm.Print_Titles", Some(1), "'Revenue, West'!$1:$2"),
        ("_xlnm.Print_Area", Some(2), "'Notes'!$A$10:$B$12"),
        ("_xlnm.Print_Titles", Some(2), "'Notes'!$3:$4"),
    ]);
    let parsed = extract_print_definitions(
        &xml,
        &sheet_names(&["Summary", "Revenue, West", "Notes"]),
    );
    assert_eq!(
        parsed.areas.get(&1),
        Some(&vec!["A6:J78".to_string(), "M6:O20".to_string()]),
        "two areas belong to the moved report tab"
    );
    assert_eq!(parsed.areas.get(&0), None, "no leakage to the leading tab");
    assert_eq!(
        parsed.areas.get(&2),
        Some(&vec!["A10:B12".to_string()])
    );
    assert_eq!(parsed.titles.get(&1).and_then(|t| t.rows.as_deref()), Some("1:2"));
    assert_eq!(parsed.titles.get(&2).and_then(|t| t.rows.as_deref()), Some("3:4"));
}

#[test]
fn moved_middle_tab_keeps_ownership_by_local_sheet_id_and_global_names_use_sheet_name() {
    let xml = workbook_xml(&[
        (
            "_xlnm.Print_Area",
            Some(1),
            "'Revenue, West'!$A$6:$J$78,'Revenue, West'!$M$6:$O$20",
        ),
        ("_xlnm.Print_Titles", Some(1), "'Revenue, West'!$1:$2"),
        (
            "_xlnm.Print_Area",
            None,
            "'Global, Sheet'!$C$1:$D$5",
        ),
    ]);
    let parsed = extract_print_definitions(
        &xml,
        &sheet_names(&["Summary", "Revenue, West", "Global, Sheet"]),
    );
    assert_eq!(
        parsed.areas.get(&1),
        Some(&vec!["A6:J78".to_string(), "M6:O20".to_string()])
    );
    assert_eq!(parsed.titles.get(&1).and_then(|t| t.rows.as_deref()), Some("1:2"));
    assert_eq!(
        parsed.areas.get(&2),
        Some(&vec!["C1:D5".to_string()]),
        "workbook-scoped name resolves from its quoted sheet name"
    );

    // A negative control that redirects localSheetId moves ownership with the
    // scope attribute, proving the scope is not ignored.
    let redirected = workbook_xml(&[(
        "_xlnm.Print_Area",
        Some(0),
        "'Revenue, West'!$A$6:$J$78",
    )]);
    let parsed = extract_print_definitions(&redirected, &sheet_names(&["Summary", "Revenue, West"]));
    assert_eq!(parsed.areas.get(&0), Some(&vec!["A6:J78".to_string()]));
    assert_eq!(parsed.areas.get(&1), None);
}

#[test]
fn save_rename_rewrites_quoted_comma_and_apostrophe_definitions_keeping_scope() {
    let workbook = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{S_NS}"><sheets><sheet name="O'Brien, East" sheetId="1" r:id="rId1"/></sheets><definedNames><definedName name="_xlnm.Print_Area" localSheetId="1">'O''Brien, East'!$A$1:$B$2,'O''Brien, East'!$D$1:$E$2</definedName><definedName name="_xlnm.Print_Titles" localSheetId="1">'O''Brien, East'!$1:$2</definedName></definedNames></workbook>"#
    );
    let mut entries = vec![("xl/workbook.xml".to_string(), workbook.into_bytes())];
    xlsx_rename::rename_sheet_references(
        &mut entries,
        &[(
            "O'Brien, East".to_string(),
            "O'Brien, West, East".to_string(),
        )],
    )
    .expect("rename references");
    let rewritten = String::from_utf8_lossy(&entries[0].1);
    assert!(
        rewritten.contains(
            r#"localSheetId="1">'O''Brien, West, East'!$A$1:$B$2,'O''Brien, West, East'!$D$1:$E$2</definedName>"#
        ),
        "both areas and localSheetId survive the rename: {rewritten}"
    );
    assert!(
        rewritten.contains(r#"'O''Brien, West, East'!$1:$2"#),
        "repeated title row span survives the rename: {rewritten}"
    );

    let mut untouched = vec![(
        "xl/workbook.xml".to_string(),
        format!(
            r#"<workbook xmlns="{S_NS}"><definedNames><definedName name="_xlnm.Print_Area" localSheetId="0">'Revenue, West'!$A$1:$B$2</definedName></definedNames></workbook>"#
        )
        .into_bytes(),
    )];
    let before = untouched[0].1.clone();
    xlsx_rename::rename_sheet_references(&mut untouched, &[]).expect("no renames");
    assert_eq!(untouched[0].1, before, "no rename leaves definitions untouched");
}

#[test]
fn import_and_save_layers_use_raw_scoped_definitions_and_preserve_page_setup() {
    let import = read_repo("botserver/crates/botsheet/src/storage/import/xlsx.rs");
    assert!(import.contains(r#"read_part_text(bytes, "xl/workbook.xml")"#));
    assert!(import.contains("apply_print_definitions_from_xml("));
    assert!(
        !import.contains("extract_print_areas(&workbook)")
            && !import.contains("extract_print_titles(&workbook)"),
        "import must not rely on umya's workbook-only local-name loss"
    );

    let layout = read_repo("botserver/crates/botsheet/src/storage/xlsx_layout.rs");
    assert!(layout.contains("extract_print_definitions_from_xml"));
    assert!(layout.contains("fit_to_page: Some(fit_to_page)"));

    let print_setup = read_repo("botserver/crates/botsheet-core/src/types/print_setup.rs");
    assert!(print_setup.contains("pub fit_to_page: Option<bool>"));

    let print_report = read_repo("botserver/crates/botsheet/src/handlers/print_report.rs");
    assert!(print_report.contains("setup.fit_to_page == Some(true)"));
    assert!(print_report.contains("ScaleMode::Percent(percent.clamp(10, 200))"));

    let passthrough = read_repo("botserver/crates/botsheet/src/storage/xlsx_passthrough.rs");
    assert!(passthrough.contains("write_package(original_bytes, &entries)"));
    assert!(!passthrough.contains("xl/definedNames"));

    let layout_patch = read_repo("botserver/crates/botsheet/src/storage/xlsx_layout_patch.rs");
    for element in ["pageSetup", "pageMargins", "headerFooter", "pageSetUpPr"] {
        assert!(
            !layout_patch.contains(element),
            "layout patch must leave {element} untouched for passthrough fidelity"
        );
    }
}
