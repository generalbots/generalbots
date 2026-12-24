//! Pivot cache refresh marker for source edits (#4254).
//!
//! Unrelated edits leave every pivot definition, cache definition and cache
//! records part byte-identical. When an edited cell intersects a pivot cache's
//! local source range, the cache definition gets `refreshOnLoad="1"` so Excel
//! refreshes the cache instead of displaying stale totals as calculated.

use std::collections::HashSet;

use crate::types::Spreadsheet;

use super::xlsx_cell_scan::parse_reference;
use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, XmlScanner};

pub(crate) type ChangedCells = HashSet<(String, u32, u32)>;

pub(crate) fn reconcile_pivot_caches(
    entries: &mut [(String, Vec<u8>)],
    sheet: &Spreadsheet,
    changed: &ChangedCells,
) -> Result<(), String> {
    if changed.is_empty() {
        return Ok(());
    }
    for (name, data) in entries.iter_mut() {
        let Some(file) = name.strip_prefix("xl/pivotCache/") else {
            continue;
        };
        if !(file.starts_with("pivotCacheDefinition") && file.ends_with(".xml")) {
            continue;
        }
        let text = String::from_utf8_lossy(data).to_string();
        let updated = reconcile_definition(&text, sheet, changed)
            .map_err(|reason| format!("{name}: pivot cache refresh marker failed: {reason}"))?;
        if updated != text {
            *data = updated.into_bytes();
        }
    }
    Ok(())
}

fn reconcile_definition(
    xml: &str,
    sheet: &Spreadsheet,
    changed: &ChangedCells,
) -> Result<String, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut root = None;
    let mut source = None;
    let mut source_type = None;
    while let Some(tag) = scanner.next_tag()? {
        if root.is_none() && !tag.closing && tag.local == "pivotCacheDefinition" {
            root = Some(tag.clone());
        }
        if !tag.closing && tag.local == "cacheSource" && is_spreadsheet_ns(tag.ns.as_deref()) {
            source_type = plain_attr(&tag, "type").map(str::to_string);
        }
        if !tag.closing
            && tag.local == "worksheetSource"
            && is_spreadsheet_ns(tag.ns.as_deref())
        {
            source = Some(tag);
        }
    }
    let Some(root) = root else { return Ok(xml.to_string()); };
    if !source_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("worksheet"))
    {
        return Err(format!(
            "pivot cache source type '{}' cannot be verified offline; refusing a possibly stale dependent cache",
            source_type.as_deref().unwrap_or("unknown")
        ));
    }
    let Some(source) = source else {
        return Err(
            "pivot cache has no worksheetSource; dependency cannot be verified offline".to_string(),
        );
    };
    let sheet_name = plain_attr(&source, "sheet");
    let reference = plain_attr(&source, "ref");
    let table_name = plain_attr(&source, "name");
    let mut intersects = false;
    if let Some(sheet_name) = sheet_name {
        if let Some((r0, c0, r1, c1)) = reference.and_then(parse_range) {
            intersects = changed.iter().any(|(name, row, col)| {
                name.eq_ignore_ascii_case(sheet_name)
                    && *row >= r0
                    && *row <= r1
                    && *col >= c0
                    && *col <= c1
            });
        } else if let Some(table_name) = table_name {
            if let Some(worksheet) = sheet
                .worksheets
                .iter()
                .find(|ws| ws.name.eq_ignore_ascii_case(sheet_name))
            {
                if let Some(table) = worksheet
                    .tables
                    .as_ref()
                    .and_then(|tables| {
                        tables
                            .iter()
                            .find(|table| table.name.eq_ignore_ascii_case(table_name))
                    })
                {
                    intersects = changed.iter().any(|(name, row, col)| {
                        name.eq_ignore_ascii_case(sheet_name)
                            && *row >= table.start_row
                            && *row <= table.end_row
                            && *col >= table.start_col
                            && *col <= table.end_col
                    });
                }
            }
        } else {
            intersects = changed
                .iter()
                .any(|(name, _, _)| name.eq_ignore_ascii_case(sheet_name));
        }
    } else if let Some(table_name) = table_name {
        for worksheet in &sheet.worksheets {
            let Some(table) = worksheet
                .tables
                .as_ref()
                .and_then(|tables| {
                    tables
                        .iter()
                        .find(|table| table.name.eq_ignore_ascii_case(table_name))
                })
            else {
                continue;
            };
            intersects |= changed.iter().any(|(name, row, col)| {
                name.eq_ignore_ascii_case(&worksheet.name)
                    && *row >= table.start_row
                    && *row <= table.end_row
                    && *col >= table.start_col
                    && *col <= table.end_col
            });
        }
    }
    if !intersects {
        return Ok(xml.to_string());
    }
    if let Some(attr) = root
        .attrs
        .iter()
        .find(|attr| attr.ns.is_none() && attr.local == "refreshOnLoad")
    {
        if attr.value == "1" || attr.value.eq_ignore_ascii_case("true") {
            return Ok(xml.to_string());
        }
        let mut out = xml.to_string();
        out.replace_range(attr.value_start..attr.value_end, "1");
        return Ok(out);
    }
    let insert = if root.self_closing {
        root.end - 2
    } else {
        root.end - 1
    };
    let mut out = xml.to_string();
    out.replace_range(insert..insert, r#" refreshOnLoad="1""#);
    Ok(out)
}

fn parse_range(reference: &str) -> Option<(u32, u32, u32, u32)> {
    let parse_cell = |text: &str| -> Option<(u32, u32)> {
        let cell = text.rsplit('!').next()?.trim().replace('$', "");
        parse_reference(&cell)
    };
    let mut parts = reference.split(':');
    let first = parse_cell(parts.next()?.trim())?;
    let second = match parts.next() {
        Some(text) => parse_cell(text.trim())?,
        None => first,
    };
    Some((
        first.0.min(second.0),
        first.1.min(second.1),
        first.0.max(second.0),
        first.1.max(second.1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn changed(sheet: &str, row: u32, col: u32) -> ChangedCells {
        let mut cells = HashSet::new();
        cells.insert((sheet.to_string(), row, col));
        cells
    }

    #[test]
    fn worksheet_source_marks_only_intersecting_caches() {
        let xml = concat!(
            r#"<pivotCacheDefinition xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<cacheSource type="worksheet"><worksheetSource ref="A1:B5" sheet="Data"/></cacheSource>"#,
            r#"</pivotCacheDefinition>"#
        );
        let sheet = crate::storage::create_new_spreadsheet("owner");
        let untouched = reconcile_definition(xml, &sheet, &changed("Other", 0, 0)).expect("ok");
        assert_eq!(untouched, xml);
        let refreshed =
            reconcile_definition(xml, &sheet, &changed("Data", 1, 1)).expect("refreshed");
        assert!(refreshed.contains(r#"refreshOnLoad="1""#), "{refreshed}");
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
}
