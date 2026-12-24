//! Zip-level xlsx preserve-and-passthrough (#788, #3265).
//!
//! The umya-spreadsheet round-trip cannot preserve every part Excel writes
//! (notably pivot tables). This module instead opens the original `.xlsx` as a
//! zip, rewrites ONLY the worksheet cell data (`xl/worksheets/sheetN.xml`) and
//! the workbook's sheet list for the changes the model owns, and copies every
//! other entry byte-for-byte — charts, drawings, pivot tables, VML, macros,
//! custom XML, styles and shared strings all survive an edit round-trip
//! untouched. Worksheet rename/add/delete live in [`xlsx_workbook`].
//!
//! Since #3265 the cell rewrite is dirty-only: [`super::xlsx_cell_patch`] leaves
//! every modelled cell that matches the source verbatim and reports how many
//! were preserved vs re-emitted, so an untouched save is byte-identical.
//!
//! Since #3266 the package is written through [`super::xlsx_zip_preserve`] —
//! the shared `botcore::office_zip` rewriter used by Sheets, Docs and Slides:
//! an entry whose bytes did not change is copied as raw compressed data, so its
//! payload, compression method, timestamp, unix mode and the archive comment
//! survive the save exactly.

use crate::types::Spreadsheet;
use botsheet_core::types::{PassthroughReport, PassthroughWarningCode};

use super::xlsx_shared_strings::{
    count_shared_references, rewrite_shared_strings, SharedStrings,
};
use super::xlsx_zip_preserve::{read_entries, write_package};

/// Bytes of the patched package plus what the patch did with the model.
#[derive(Debug)]
pub struct MergeOutcome {
    pub bytes: Vec<u8>,
    pub report: PassthroughReport,
}

/// Rewrites the edited cells into the ORIGINAL xlsx package.
///
/// Preserve-and-passthrough: only `xl/worksheets/sheetN.xml` cell data and the
/// workbook sheet list (rename/add/delete) are rewritten; every other zip entry
/// is copied verbatim. This is what makes a pivot table (or chart, or image)
/// Sheet cannot render survive being edited around.
pub fn merge_into_original(original_bytes: &[u8], sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    merge_into_original_report(original_bytes, sheet).map(|outcome| outcome.bytes)
}

/// Same as [`merge_into_original`], also naming the cells preserved and the
/// parts that could not be carried forward (#3265).
pub fn merge_into_original_report(
    original_bytes: &[u8],
    sheet: &Spreadsheet,
) -> Result<MergeOutcome, String> {
    let (mut entries, report, resolution) = patch_package(original_bytes, sheet)?;

    // 5. Apply workbook-level changes: rename/add/delete sheets, rewiring
    //    workbook.xml, relationships and content-types.
    super::xlsx_workbook_patch::apply_workbook_changes(&mut entries, &resolution)?;

    // 5b. Emit native pivot definition/cache parts for newly saved pivots (#4216).
    #[cfg(feature = "xlsx")]
    super::xlsx_pivots_write::patch_entries(&mut entries, sheet, false)?;

    // 5c. Patch intentional chart edits and attach new chart parts (#4214).
    // Renames are forwarded so the model's retained chart references are
    // compared/emitted under the new sheet names instead of reverting them.
    #[cfg(feature = "xlsx")]
    let renames = resolution.renames();
    #[cfg(feature = "xlsx")]
    super::xlsx_chart_patch::patch_chart_entries(&mut entries, sheet, &renames)?;
    // A rename save may not ship a chart that still names a missing local tab,
    // even when its cached series points would render a plausible picture.
    #[cfg(feature = "xlsx")]
    if !renames.is_empty() {
        let sheet_names: Vec<String> = sheet
            .worksheets
            .iter()
            .map(|worksheet| worksheet.name.clone())
            .collect();
        super::xlsx_rename::validate_chart_sheet_references(&entries, &sheet_names)?;
    }

    // 6. Write the new package: every untouched part is copied as raw
    //    compressed data, so its bytes and metadata survive the save (#3266).
    Ok(MergeOutcome {
        bytes: write_package(original_bytes, &entries)?,
        report,
    })
}

/// The report a save would produce for `original_bytes`, without writing a
/// package. The plain save response uses it when the working copy has a retained
/// package but no Drive target to write back to (#3265).
pub fn merge_report(
    original_bytes: &[u8],
    sheet: &Spreadsheet,
) -> Result<PassthroughReport, String> {
    patch_package(original_bytes, sheet).map(|(_, report, _)| report)
}

/// Patches the worksheet parts and the shared-string table; the caller either
/// writes the package ([`merge_into_original_report`]) or only reads the report
/// ([`merge_report`]).
fn patch_package(
    original_bytes: &[u8],
    sheet: &Spreadsheet,
) -> Result<
    (
        Vec<(String, Vec<u8>)>,
        PassthroughReport,
        super::xlsx_workbook::WorkbookResolution,
    ),
    String,
> {
    // #2043 — only an OOXML workbook can be patched here. `.ods` and legacy
    // `.xls` are kept as a source snapshot but are not this format: patching
    // them would write xlsx parts into a different package, so the caller must
    // regenerate instead.
    let mut entries = read_entries(original_bytes)?;
    if entries.iter().all(|(name, _)| name != "xl/workbook.xml") {
        return Err("source package is not an xlsx workbook".to_string());
    }

    // 2. Resolve which original worksheet part each model sheet binds to
    //    (name-first, positional fallback for renames; new sheets get a fresh
    //    part, deleted sheets are dropped).
    let resolution = super::xlsx_workbook::resolve_bindings(&entries, sheet)?;

    // Shared-string table: an edited text cell keeps the Excel-native `t="s"`
    // storage — reusing an existing entry, or appending a new one. A missing
    // or unparseable table simply falls back to inline strings (never an error,
    // never a corrupted package).
    let shared_xml = entry_text(&entries, "xl/sharedStrings.xml").ok();
    let mut shared = SharedStrings::from_xml(shared_xml.as_deref());
    let workbook_xml = entry_text(&entries, "xl/workbook.xml").ok();
    let manual_calculation = workbook_xml
        .as_deref()
        .and_then(|xml| super::xlsx_workbook_meta::WorkbookMeta::parse(xml, None).ok())
        .is_some_and(|meta| meta.is_manual_calculation());
    let original_shared_refs = if shared.has_table() {
        Some(shared_reference_count(&entries)?)
    } else {
        None
    };
    let derived_context = super::xlsx_derived_refs::DerivedContext::new(
        &sheet.worksheets,
        sheet.named_ranges.as_deref().unwrap_or(&[]),
        workbook_xml.as_deref(),
        &entries,
    );
    let raw_arrays = super::xlsx_derived_arrays::raw_array_ranges(
        &entries,
        &resolution.bindings,
        &sheet.worksheets,
    );
    let mut report = PassthroughReport::new();
    let mut changed_cells: std::collections::HashSet<(String, u32, u32)> =
        std::collections::HashSet::new();
    let mut semantic_edit = false;
    let mut formula_changed = false;
    let mut cache_written = false;

    // 3. Rewrite only the worksheet cell data; everything else stays verbatim.
    for (index, worksheet) in sheet.worksheets.iter().enumerate() {
        let binding = &resolution.bindings[index];
        if !binding.is_new && binding.target.is_empty() {
            continue;
        }
        let (xml, is_new) = if binding.is_new {
            (fresh_worksheet_xml(), true)
        } else {
            let Some(xml) = entries
                .iter()
                .find(|(n, _)| n == &binding.target)
                .map(|(_, d)| d.clone())
            else {
                // A sheet the workbook references but the package lacks is left
                // alone and named, instead of silently dropping its model cells.
                report.warn(
                    PassthroughWarningCode::WorksheetNotPatched,
                    &binding.target,
                    "",
                    "the worksheet part is missing from the source package; its cells were not written",
                );
                continue;
            };
            (xml, false)
        };
        let patch =
            super::xlsx_cell_patch::patch_cells(&xml, worksheet, &binding.target, &mut shared)?;
        for warning in patch.warnings {
            report.warnings.push(warning);
        }
        report.cells_preserved = report.cells_preserved.saturating_add(patch.preserved);
        report.cells_reemitted = report.cells_reemitted.saturating_add(patch.reemitted);
        semantic_edit |= patch.semantic_edit;
        formula_changed |= patch.formula_changed;
        cache_written |= patch.cache_written;
        for (row, col) in patch.changed_cells {
            changed_cells.insert((worksheet.name.clone(), row, col));
        }
        report.patched_sheet();
        let text = String::from_utf8_lossy(&patch.xml);
        let patched = super::xlsx_layout_patch::patch_layout(&text, worksheet).into_bytes();
        if is_new {
            entries.push((binding.target.clone(), patched));
        } else if let Some(entry) = entries.iter_mut().find(|(n, _)| n == &binding.target) {
            entry.1 = patched;
        }
    }

    // Manual calculation mode: Excel does not recalculate caches on input
    // edits. Preserve an independent literal edit (existing caches untouched),
    // but refuse to write recalculated formula caches or formula edits.
    if manual_calculation && (formula_changed || cache_written) {
        return Err(
            "workbook is in manual calculation mode; refusing to preserve a formula edit or recalculated formula cache"
                .to_string(),
        );
    }

    // 4. Persist new strings and reconcile the shared-string count whenever the
    //    number of `t="s"` references changed, even without an append (#4688).
    //    Untouched tables stay byte-identical (#3265).
    let reference_count = if shared.has_table() {
        Some(shared_reference_count(&entries)?)
    } else {
        None
    };
    let count_changed = reference_count.is_some_and(|count| Some(count) != original_shared_refs);
    if !shared.appended.is_empty() || count_changed {
        if let (Some(original), Some(reference_count)) = (shared_xml.as_deref(), reference_count) {
            let rewritten =
                rewrite_shared_strings(original, &shared.appended, shared.unique, reference_count)
                    .map_err(|_| "sharedStrings.xml rewrite failed — aborting save".to_string())?;
            if let Some(entry) = entries
                .iter_mut()
                .find(|(n, _)| n == "xl/sharedStrings.xml")
            {
                entry.1 = rewritten.into_bytes();
            }
        }
    }

    if semantic_edit && !changed_cells.is_empty() {
        // #4692/#4691 — a changed cell whose dependency closure reaches a
        // cycle, missing sheet, external workbook, defined name, structured
        // table reference or dynamic spill/array formula cannot be verified
        // offline: refuse the preservation write instead of keeping a stale
        // cache.
        if let Some(reason) = super::xlsx_derived_guard::refusal_for_changed_cells_with(
            &sheet.worksheets,
            &changed_cells,
            &derived_context,
            &raw_arrays,
        ) {
            return Err(reason);
        }
        let charts_changed =
            super::xlsx_chart_cache::reconcile_chart_caches(&mut entries, sheet, &changed_cells)?;
        if manual_calculation && charts_changed {
            return Err(
                "workbook is in manual calculation mode; refusing to preserve a recalculated chart cache"
                    .to_string(),
            );
        }
        super::xlsx_pivot_refresh::reconcile_pivot_caches(&entries, sheet, &changed_cells)?;
    }

    if let Some(reason) =
        external_link_refusal(&entries, sheet, &changed_cells, semantic_edit, &resolution)
    {
        return Err(reason);
    }

    // 5. Apply workbook-level changes: rename/add/delete sheets, rewiring
    //    workbook.xml, relationships and content-types.
    Ok((entries, report, resolution))
}

fn shared_reference_count(entries: &[(String, Vec<u8>)]) -> Result<usize, String> {
    let mut count = 0usize;
    for (name, data) in entries {
        if name.starts_with("xl/worksheets/") && name.ends_with(".xml") {
            let text = String::from_utf8_lossy(data);
            count += count_shared_references(&text)?;
        }
    }
    Ok(count)
}

/// Fail closed when a changed workbook carries externalLinks that cannot be
/// traced or refreshed offline.
fn external_link_refusal(
    entries: &[(String, Vec<u8>)],
    sheet: &Spreadsheet,
    changed: &std::collections::HashSet<(String, u32, u32)>,
    semantic_edit: bool,
    resolution: &super::xlsx_workbook::WorkbookResolution,
) -> Option<String> {
    let has_changes = (semantic_edit && !changed.is_empty())
        || !resolution.deleted_targets.is_empty()
        || !resolution.renames().is_empty()
        || resolution.bindings.iter().any(|binding| binding.is_new);
    if !has_changes {
        return None;
    }
    if let Some(part) = super::xlsx_external_links::preserved_external_link_marker(entries) {
        return Some(format!(
            "workbook externalLinks ({part}) cannot be traced or refreshed offline; refusing to preserve a possibly stale external cache"
        ));
    }
    let links = sheet.external_links.as_ref()?;
    if links.is_empty() {
        return None;
    }
    Some(format!(
        "workbook externalLinks ({} model links) cannot be traced or refreshed offline; refusing to preserve a possibly stale external cache",
        links.len()
    ))
}

/// A minimal, namespace-correct worksheet part for a freshly added sheet.
fn fresh_worksheet_xml() -> Vec<u8> {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheetData/></worksheet>"
        .as_bytes()
        .to_vec()
}

fn entry_text(entries: &[(String, Vec<u8>)], name: &str) -> Result<String, String> {
    entries
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, d)| String::from_utf8_lossy(d).to_string())
        .ok_or_else(|| format!("missing {name}"))
}
