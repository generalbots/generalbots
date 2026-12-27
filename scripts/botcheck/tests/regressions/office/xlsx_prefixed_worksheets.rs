//! Offline Rust contract for #4249: prefixed XLSX worksheets bind to their
//! original part and cell patches keep namespace prefixes instead of creating
//! a replacement sheet. Reads the shipped sources only (no cargo/node/python).

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: must not contain `{needle}`");
}

#[test]
fn workbook_binding_resolves_expanded_names_and_never_invents_a_sheet() {
    let workbook = read("botserver/crates/botsheet/src/storage/xlsx_workbook.rs");
    for contract in [
        "XmlScanner",
        "is_spreadsheet_tag(&tag, \"sheet\")",
        "relationship_attr(&tag, \"id\")",
        "is_package_relationship_tag(&tag, \"Relationship\")",
        "resolve_package_target(\"xl\", &target)",
        "rels.ambiguous.contains(&o.rid)",
        "if unresolved {",
        "return Ok(preserve_only_bindings(&orig, &rels, &meta, sheet));",
        "deleted_targets: Vec::new(),",
        "preserve_structure: true,",
    ] {
        assert_contains(&workbook, contract, "workbook binding");
    }
    // A missing/ambiguous relationship leaves the binding unpatched rather than
    // falling back to a fabricated `xl/worksheets/sheetN.xml` part.
    assert_absent(
        &workbook,
        "format!(\"xl/worksheets/sheet{}.xml\", index + 1)",
        "workbook binding fallback",
    );
    assert_contains(
        &workbook,
        ".unwrap_or_default();",
        "unresolved binding target",
    );

    let xml = read("botserver/crates/botsheet/src/storage/xlsx_xml.rs");
    for contract in [
        "scope.get(\"\").cloned()",
        "None | Some(SPREADSHEET_MAIN_NS) | Some(SPREADSHEET_STRICT_NS)",
        "None | Some(PACKAGE_REL_NS)",
        "\"..\" => {",
        "parts.pop()?;",
        "pub(crate) fn relationship_attr",
    ] {
        assert_contains(&xml, contract, "namespace scanner");
    }
}

#[test]
fn worksheet_scan_and_cell_patch_preserve_prefixes_and_close_markers() {
    let scan = read("botserver/crates/botsheet/src/storage/xlsx_cell_scan.rs");
    for contract in [
        "XmlScanner::new(xml)",
        "is_spreadsheet_ns(tag.ns.as_deref())",
        "if !spreadsheet {",
        "pending.close_start = Some(tag.start);",
        "tag.local == \"sheetData\"",
        "parse_reference(&reference)",
    ] {
        assert_contains(&scan, contract, "worksheet scan");
    }

    let patch = read("botserver/crates/botsheet/src/storage/xlsx_cell_patch.rs");
    for contract in [
        "let scan = scan_sheet(&text)?;",
        "qualified(&row_prefix, \"row\")",
        "insert_into_row(&text, &scan, source_row, &added, &mut edits)",
        "insert_new_rows(&text, &scan, &mut fresh_rows, &mut edits)?",
        "data.qname",
        "rows.sort_by_key(|(row, _)| *row);",
        "existing.col > *col",
    ] {
        assert_contains(&patch, contract, "cell patch");
    }
    assert_absent(
        &patch,
        "xml.find(\"</sheetData\")",
        "cell patch close marker must be namespace-aware",
    );

    let build = read("botserver/crates/botsheet/src/storage/xlsx_cell_build.rs");
    for contract in [
        "fn open_cell(source: Option<&str>, reference: &str, prefix: &str, wanted_type: Option<&str>)",
        "fn prefix_of_source(source: Option<&str>) -> String",
        "let qname = tag",
        "let f = qualified(&prefix, \"f\");",
        "let v = qualified(&prefix, \"v\");",
        "let is = qualified(prefix, \"is\");",
    ] {
        assert_contains(&build, contract, "cell emission");
    }

    let cache = read("botserver/crates/botsheet/src/storage/xlsx_cell_cache.rs");
    for contract in [
        "XmlScanner::new(source_raw)",
        "tag.qname.clone()",
        "qualified(&cell_prefix, \"v\")",
    ] {
        assert_contains(&cache, contract, "formula cache");
    }
    assert_absent(
        &cache,
        "qualified(&cell_prefix, \"f\")",
        "formula cache keeps the source formula bytes",
    );

    let dimension = read("botserver/crates/botsheet/src/storage/xlsx_cell_dimension.rs");
    assert_contains(
        &dimension,
        "is_spreadsheet_ns(tag.ns.as_deref())",
        "dimension scan",
    );
    assert_contains(
        &dimension,
        "XmlScanner::new(xml)",
        "dimension scan namespace context",
    );
}

#[test]
fn passthrough_shared_strings_and_workbook_parts_stay_namespace_aware() {
    let passthrough = read("botserver/crates/botsheet/src/storage/xlsx_passthrough.rs");
    for contract in [
        "if binding.is_new",
        "fresh_worksheet_xml()",
        "xmlns=\\\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\\\"",
    ] {
        assert_contains(&passthrough, contract, "passthrough");
    }

    let shared = read("botserver/crates/botsheet/src/storage/xlsx_shared_strings.rs");
    for contract in [
        "XmlScanner::new(xml)",
        "is_spreadsheet_ns(tag.ns.as_deref())",
        "let si = qualified(&open.prefix, \"si\");",
        "let t = qualified(&open.prefix, \"t\");",
        "uniqueCount=\"{new_unique}\"",
    ] {
        assert_contains(&shared, contract, "shared strings");
    }
    assert_absent(
        &shared,
        "xml.rfind(\"</sst>\")",
        "shared strings close marker",
    );
    assert_absent(
        &shared,
        "cached_re!(r\"(?s)<si>",
        "shared strings entry scan",
    );

    let workbook_patch = read("botserver/crates/botsheet/src/storage/xlsx_workbook_patch.rs");
    for contract in [
        "is_package_relationship_ns(tag.ns.as_deref())",
        "is_content_types_ns(tag.ns.as_deref())",
        "let unchanged = bindings.len() == original_sheets.len()",
        "if unchanged {",
        "if !dropped_any && !adding {",
        "xml[tag.start..tag.end]",
    ] {
        assert_contains(&workbook_patch, contract, "workbook patch");
    }

    let rename = read("botserver/crates/botsheet/src/storage/xlsx_rename.rs");
    assert_contains(&rename, "XmlScanner::new(xml)", "rename scanner");
    assert_contains(
        &rename,
        "fn is_worksheet_formula_tag(tag: &XmlTag) -> bool",
        "rename formula classifier",
    );
    assert_contains(
        &rename,
        "PartKind::Worksheet => is_worksheet_formula_tag(&tag)",
        "rename worksheet formula dispatch",
    );
    assert_contains(
        &rename,
        "\"formula\" => is_spreadsheet_tag(tag, \"formula\")",
        "rename formula element scan",
    );
    assert_contains(
        &rename,
        "is_spreadsheet_tag(tag, \"f\")",
        "rename f element scan",
    );
}

#[test]
fn relevant_preserve_paths_do_not_strip_spreadsheet_prefixes() {
    for path in [
        "botserver/crates/botsheet/src/storage/xlsx_workbook.rs",
        "botserver/crates/botsheet/src/storage/xlsx_workbook_patch.rs",
        "botserver/crates/botsheet/src/storage/xlsx_cell_patch.rs",
        "botserver/crates/botsheet/src/storage/xlsx_cell_scan.rs",
        "botserver/crates/botsheet/src/storage/xlsx_cell_build.rs",
        "botserver/crates/botsheet/src/storage/xlsx_passthrough.rs",
        "botserver/crates/botsheet/src/storage/xlsx_shared_strings.rs",
    ] {
        let source = read(path);
        assert_absent(
            &source,
            ".replace(\"x:\",",
            &format!("{path} prefix stripping"),
        );
        assert_absent(
            &source,
            ".trim_start_matches(\"x:\")",
            &format!("{path} prefix stripping"),
        );
    }
}
