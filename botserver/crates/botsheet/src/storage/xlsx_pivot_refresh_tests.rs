//! Pivot cache refusal policy tests (#4254, #4691).

use super::xlsx_pivot_refresh::{reconcile_definition, ChangedCells};
use std::collections::HashSet;

fn changed(sheet: &str, row: u32, col: u32) -> ChangedCells {
    let mut cells = HashSet::new();
    cells.insert((sheet.to_string(), row, col));
    cells
}

#[test]
fn worksheet_source_leaves_unrelated_caches_untouched_and_refuses_intersecting_ones() {
    let xml = concat!(
        r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cacheSource type="worksheet"><worksheetSource ref="A1:B5" sheet="Data"/></cacheSource>"#,
        r#"</pivotCacheDefinition>"#
    );
    let sheet = crate::storage::create_new_spreadsheet("owner");
    let untouched = reconcile_definition(xml, &sheet, &changed("Other", 0, 0)).expect("ok");
    assert_eq!(untouched, xml);
    let error = reconcile_definition(xml, &sheet, &changed("Data", 1, 1))
        .expect_err("intersecting pivot cache refused");
    assert!(error.contains("pivot cache"), "{error}");
    assert!(error.contains("stale"), "{error}");
    assert!(error.contains("offline"), "{error}");
}

#[test]
fn external_or_missing_pivot_source_is_refused_instead_of_left_stale() {
    let external = concat!(
        r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cacheSource type="external"><worksheetSource ref="A1:B2" sheet="Data"/></cacheSource>"#,
        r#"</pivotCacheDefinition>"#
    );
    let sheet = crate::storage::create_new_spreadsheet("owner");
    let error = reconcile_definition(external, &sheet, &changed("Data", 0, 0))
        .expect_err("external pivot refused");
    assert!(error.contains("cannot be verified offline"), "{error}");

    let missing = concat!(
        r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<cacheSource type="worksheet"/>"#,
        r#"</pivotCacheDefinition>"#
    );
    let error = reconcile_definition(missing, &sheet, &changed("Data", 0, 0))
        .expect_err("missing source refused");
    assert!(error.contains("no worksheetSource"), "{error}");
}
