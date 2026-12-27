//! #4842 — atomic planning for linked chart caches and embedded workbook edits.
//!
//! A numeric edit is staged for the chart cache and the embedded worksheet
//! together. The strict shared planner (`chart_binding`) verifies destinations
//! and current values, rejects conflicts across charts and distinguishes
//! unchanged, staged and unsupported outcomes. Both the patched chart XML and
//! the rewritten workbook reparse before anything is returned; the caller
//! publishes all parts in one package rewrite or leaves the source untouched.

use std::collections::BTreeMap;

use crate::ooxml::package::read_part_bytes;
use crate::ooxml::xml::{element_matches, Document, CHART_NS};
use crate::types::ChartData;

use super::chart_binding::{
    plan_chart_binding_updates, ChartBindingChart, ChartBindingOutcome, ChartBindingRefusalKind,
    ChartBindingSeries,
};
use super::chart_workbook::{load_embedded_workbook, patch_workbook_sheets, EmbeddedWorkbook};
use super::chart_xml::{apply_chart_cache_edits, scan_chart, verify_chart_cache_patch, ScannedSeries};
use super::graph_parts::{is_relationship_attribute, relationships};
use super::model::ModelSlide;
use super::source::SourceTexts;

pub(super) struct ChartPatchRefusal {
    pub(super) slide: usize,
    pub(super) chart: usize,
    pub(super) kind: ChartPatchRefusalKind,
    pub(super) detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChartPatchRefusalKind {
    Unsupported,
    MissingWorkbook,
    Conflict,
    CellMismatch,
}

pub(super) enum ChartPatchOutcome {
    Unchanged,
    Staged(BTreeMap<String, Vec<u8>>),
    Unsupported(ChartPatchRefusal),
}

struct PendingChart {
    slide: usize,
    chart: usize,
    chart_part: String,
    chart_xml: String,
    scanned: Vec<ScannedSeries>,
    workbook_part: Option<String>,
    input: ChartBindingChart,
}

enum WorkbookBinding {
    CacheOnlyOrExternal,
    Embedded(String),
    Missing(String),
    Unsupported(String),
}

fn refusal(
    pending: &PendingChart,
    kind: ChartPatchRefusalKind,
    detail: impl Into<String>,
) -> ChartPatchOutcome {
    ChartPatchOutcome::Unsupported(ChartPatchRefusal {
        slide: pending.slide,
        chart: pending.chart,
        kind,
        detail: detail.into(),
    })
}

fn resolve_workbook_binding(
    original: &[u8],
    chart_part: &str,
    chart_xml: &str,
) -> WorkbookBinding {
    let Ok(document) = Document::parse(chart_xml) else {
        return WorkbookBinding::Unsupported("chart XML is not well formed".to_string());
    };
    let external: Vec<&crate::ooxml::xml::Element> = document
        .elements
        .iter()
        .filter(|element| element.local == "externalData")
        .collect();
    if external.is_empty() {
        return WorkbookBinding::CacheOnlyOrExternal;
    }
    if external.len() > 1 {
        return WorkbookBinding::Unsupported(
            "chart declares more than one externalData relationship".to_string(),
        );
    }
    let Some(rel_id) = external
        .first()
        .and_then(|element| {
            element
                .attrs
                .iter()
                .find(|attr| is_relationship_attribute(attr))
        })
        .map(|attr| attr.value.clone())
    else {
        return WorkbookBinding::Unsupported(
            "chart externalData has no relationship id".to_string(),
        );
    };
    let rels = match relationships(original, chart_part) {
        Ok(rels) => rels,
        Err(failure) => return WorkbookBinding::Unsupported(format!("{failure:?}")),
    };
    let Some(rel) = rels.get(&rel_id) else {
        return WorkbookBinding::Unsupported(format!(
            "chart externalData references missing relationship {rel_id}"
        ));
    };
    if rel.external {
        // External links are never fetched; only the local chart cache can be
        // updated while every relationship byte stays untouched.
        return WorkbookBinding::CacheOnlyOrExternal;
    }
    let Some(target) = rel.target.as_deref() else {
        return WorkbookBinding::Unsupported(
            "chart externalData relationship has no target".to_string(),
        );
    };
    if !target.starts_with("ppt/embeddings/")
        || !(target.ends_with(".xlsx") || target.ends_with(".xlsm"))
    {
        return WorkbookBinding::Unsupported(format!(
            "chart externalData target {target} is not an embedded workbook part"
        ));
    }
    match read_part_bytes(original, target) {
        Ok(Some(_)) => WorkbookBinding::Embedded(target.to_string()),
        Ok(None) => WorkbookBinding::Missing(target.to_string()),
        Err(error) => WorkbookBinding::Unsupported(format!(
            "could not read embedded workbook {target}: {error}"
        )),
    }
}

fn planner_refusal_kind(kind: ChartBindingRefusalKind) -> ChartPatchRefusalKind {
    match kind {
        ChartBindingRefusalKind::MissingWorkbook => ChartPatchRefusalKind::MissingWorkbook,
        ChartBindingRefusalKind::Conflict => ChartPatchRefusalKind::Conflict,
        ChartBindingRefusalKind::UnverifiableCell
        | ChartBindingRefusalKind::ValueMismatch => ChartPatchRefusalKind::CellMismatch,
        ChartBindingRefusalKind::UnsupportedBinding
        | ChartBindingRefusalKind::MissingDestination
        | ChartBindingRefusalKind::InvalidSeries => ChartPatchRefusalKind::Unsupported,
    }
}

/// Plans the chart-part and workbook-part replacements for every paired slide.
/// The returned map is keyed by package part name and holds complete bytes.
pub(super) fn plan_chart_updates(
    original: &[u8],
    pairs: &[(usize, usize)],
    source: &SourceTexts,
    model: &[ModelSlide],
) -> ChartPatchOutcome {
    let mut pending: Vec<PendingChart> = Vec::new();
    let mut workbooks: BTreeMap<String, EmbeddedWorkbook> = BTreeMap::new();
    for (model_index, source_index) in pairs {
        let Some(model_slide) = model.get(*model_index) else {
            continue;
        };
        let Some(source_slide) = source.slides.get(*source_index) else {
            continue;
        };
        if source_slide.charts == 0
            || model_slide.charts < source_slide.charts
            || model_slide.chart_data.len() < source_slide.charts
        {
            continue;
        }
        let Some(slide_bytes) = read_part_bytes(original, &source_slide.part).ok().flatten() else {
            continue;
        };
        let slide_xml = String::from_utf8_lossy(&slide_bytes);
        let Ok(document) = Document::parse(&slide_xml) else {
            continue;
        };
        let Ok(rels) = relationships(original, &source_slide.part) else {
            continue;
        };
        let mut chart_refs: Vec<String> = Vec::new();
        for element in &document.elements {
            if !element_matches(element, "chart", CHART_NS) {
                continue;
            }
            let rel_id = element
                .attrs
                .iter()
                .find(|attr| is_relationship_attribute(attr))
                .map(|attr| attr.value.clone())
                .unwrap_or_default();
            chart_refs.push(rel_id);
        }
        if chart_refs.len() != source_slide.charts
            || chart_refs.iter().any(|rel_id| rel_id.is_empty())
        {
            continue;
        }
        for (chart_index, rel_id) in chart_refs.iter().enumerate() {
            let Some(rel) = rels.get(rel_id) else {
                continue;
            };
            if rel.external || !rel.rel_type.to_ascii_lowercase().ends_with("/chart") {
                continue;
            }
            let Some(part) = rel.target.as_deref() else {
                continue;
            };
            if !part.starts_with("ppt/charts/") || !part.ends_with(".xml") {
                continue;
            }
            let Some(data) = model_slide.chart_data.get(chart_index) else {
                continue;
            };
            let Some(bytes) = read_part_bytes(original, part).ok().flatten() else {
                continue;
            };
            let xml = String::from_utf8(bytes)
                .map_err(|_| "chart XML is not UTF-8".to_string());
            let Ok(xml) = xml else {
                return ChartPatchOutcome::Unsupported(ChartPatchRefusal {
                    slide: *model_index,
                    chart: chart_index,
                    kind: ChartPatchRefusalKind::Unsupported,
                    detail: "chart XML is not UTF-8".to_string(),
                });
            };
            let Some((scanned, input_series, changed)) = scan_model_chart(&xml, data) else {
                return ChartPatchOutcome::Unsupported(ChartPatchRefusal {
                    slide: *model_index,
                    chart: chart_index,
                    kind: ChartPatchRefusalKind::Unsupported,
                    detail: format!(
                        "chart {part} series or cache points do not match the edited model"
                    ),
                });
            };
            if !changed {
                continue;
            }
            let workbook_part = match resolve_workbook_binding(original, part, &xml) {
                WorkbookBinding::CacheOnlyOrExternal => None,
                WorkbookBinding::Embedded(workbook_part) => {
                    if !workbooks.contains_key(&workbook_part) {
                        match load_embedded_workbook(original, &workbook_part) {
                            Ok(workbook) => {
                                workbooks.insert(workbook_part.clone(), workbook);
                            }
                            Err(detail) => {
                                return ChartPatchOutcome::Unsupported(ChartPatchRefusal {
                                    slide: *model_index,
                                    chart: chart_index,
                                    kind: ChartPatchRefusalKind::Unsupported,
                                    detail,
                                })
                            }
                        }
                    }
                    Some(workbook_part)
                }
                WorkbookBinding::Missing(target) => {
                    return ChartPatchOutcome::Unsupported(ChartPatchRefusal {
                        slide: *model_index,
                        chart: chart_index,
                        kind: ChartPatchRefusalKind::MissingWorkbook,
                        detail: format!("embedded workbook part {target} is missing"),
                    })
                }
                WorkbookBinding::Unsupported(detail) => {
                    return ChartPatchOutcome::Unsupported(ChartPatchRefusal {
                        slide: *model_index,
                        chart: chart_index,
                        kind: ChartPatchRefusalKind::Unsupported,
                        detail,
                    })
                }
            };
            pending.push(PendingChart {
                slide: *model_index,
                chart: chart_index,
                chart_part: part.to_string(),
                chart_xml: xml,
                scanned,
                workbook_part: workbook_part.clone(),
                input: ChartBindingChart {
                    chart_id: part.to_string(),
                    workbook_part,
                    series: input_series,
                },
            });
        }
    }
    if pending.is_empty() {
        return ChartPatchOutcome::Unchanged;
    }
    let charts: Vec<ChartBindingChart> = pending.iter().map(|item| item.input.clone()).collect();
    let workbook_inputs: BTreeMap<String, super::chart_binding::ChartBindingWorkbook> = workbooks
        .iter()
        .map(|(part, workbook)| (part.clone(), workbook.binding_input()))
        .collect();
    match plan_chart_binding_updates(&charts, &workbook_inputs) {
        ChartBindingOutcome::Unchanged => ChartPatchOutcome::Unchanged,
        ChartBindingOutcome::Unsupported(failure) => {
            let Some(target) = pending
                .iter()
                .find(|item| item.chart_part == failure.chart_id)
                .or_else(|| pending.first())
            else {
                return ChartPatchOutcome::Unchanged;
            };
            let kind = planner_refusal_kind(failure.kind);
            ChartPatchOutcome::Unsupported(ChartPatchRefusal {
                slide: target.slide,
                chart: target.chart,
                kind,
                detail: failure.detail,
            })
        }
        ChartBindingOutcome::Staged(plan) => {
            let mut updates: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            for item in &pending {
                let edits: Vec<super::chart_binding::ChartCacheEdit> = plan
                    .cache_edits
                    .iter()
                    .filter(|edit| edit.chart_id == item.chart_part)
                    .cloned()
                    .collect();
                if edits.is_empty() {
                    continue;
                }
                let updated = match apply_chart_cache_edits(&item.chart_xml, &item.scanned, &edits)
                {
                    Ok(Some(updated)) => updated,
                    Ok(None) => continue,
                    Err(detail) => return refusal(item, ChartPatchRefusalKind::Unsupported, detail),
                };
                if let Err(detail) = verify_chart_cache_patch(&item.chart_xml, &updated, &edits) {
                    return refusal(item, ChartPatchRefusalKind::CellMismatch, detail);
                }
                updates.insert(item.chart_part.clone(), updated.into_bytes());
            }
            let mut by_workbook: BTreeMap<String, Vec<super::chart_binding::ChartCellEdit>> =
                BTreeMap::new();
            for edit in plan.cell_edits {
                by_workbook
                    .entry(edit.workbook_part.clone())
                    .or_default()
                    .push(edit);
            }
            for (workbook_part, edits) in by_workbook {
                let Some(workbook) = workbooks.get(&workbook_part) else {
                    let target = pending
                        .iter()
                        .find(|item| item.workbook_part.as_deref() == Some(workbook_part.as_str()))
                        .or_else(|| pending.first());
                    return match target {
                        Some(target) => refusal(
                            target,
                            ChartPatchRefusalKind::MissingWorkbook,
                            format!("embedded workbook part {workbook_part} is missing"),
                        ),
                        None => ChartPatchOutcome::Unchanged,
                    };
                };
                match patch_workbook_sheets(workbook, &edits) {
                    Ok(updated) => {
                        updates.insert(workbook_part, updated);
                    }
                    Err(detail) => {
                        let target = pending
                            .iter()
                            .find(|item| item.workbook_part.as_deref() == Some(workbook_part.as_str()))
                            .or_else(|| pending.first());
                        return match target {
                            Some(target) => refusal(
                                target,
                                ChartPatchRefusalKind::CellMismatch,
                                detail,
                            ),
                            None => ChartPatchOutcome::Unchanged,
                        };
                    }
                }
            }
            if updates.is_empty() {
                ChartPatchOutcome::Unchanged
            } else {
                ChartPatchOutcome::Staged(updates)
            }
            // #4188 — PowerPoint Edit Data reads the embedded workbook, not the
            // chart cache. Keep the workbook cells referenced by the chart's
            // series formulas in sync with the same edited model values.
            if let Some(workbook_part) = chart_workbook_part(original, part, &working_xml) {
                if let Some(workbook_bytes) =
                    read_part_bytes(original, &workbook_part).ok().flatten()
                {
                    if let Some(updated_workbook) =
                        patch_workbook_xlsx(&workbook_bytes, &working_xml, data)
                    {
                        if updated_workbook != workbook_bytes {
                            updates.insert(workbook_part, updated_workbook);
                        }
                    }
                }
            }
        }
    }
}

fn scan_model_chart(
    xml: &str,
    data: &ChartData,
) -> Option<(Vec<ScannedSeries>, Vec<ChartBindingSeries>, bool)> {
    if data.datasets.is_empty() {
        return None;
    }
    let scanned = scan_chart(xml).ok()?;
    if scanned.len() != data.datasets.len() {
        return None;
    }
    let mut changed = false;
    let mut inputs = Vec::with_capacity(scanned.len());
    for (series, dataset) in scanned.iter().zip(data.datasets.iter()) {
        if series.points.len() != dataset.data.len() {
            return None;
        }
        for (point, desired) in series.points.iter().zip(dataset.data.iter()) {
            if !desired.is_finite() {
                return None;
            }
            if (point.value - *desired).abs() > 1e-9 {
                changed = true;
            }
        }
        inputs.push(ChartBindingSeries {
            series_index: series.series_index,
            point_ids: series.points.iter().map(|point| point.idx).collect(),
            cached_values: series.points.iter().map(|point| point.value).collect(),
            desired_values: dataset.data.clone(),
            formula: series.formula.clone(),
        });
    }
    Some((scanned, inputs, changed))
}
