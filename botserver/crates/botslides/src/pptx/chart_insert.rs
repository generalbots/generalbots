//! #4843 — append native chart parts when the editor inserts a chart into an
//! imported deck's existing slide.
//!
//! The preserve path patches text, shapes, tables and existing chart caches in
//! place. A chart inserted in the editor has no source `p:graphicFrame`, chart
//! XML, embedded workbook, relationships or content-type override yet, so this
//! pass adds all of them together and leaves every unrelated part raw-copied.
//! Input is revalidated by the shared [`super::column_chart`] builder before
//! any part is written; unsupported families and over-limit values refuse the
//! save instead of truncating.

use std::collections::BTreeSet;

use crate::ooxml::package::{
    part_names, read_part_bytes, read_part_text, rewrite_package_editing, PackageEdits,
};
use crate::ooxml::xml::{attr_unprefixed, escape_attr, Document};

use super::chart::{chart_part_xml_with_workbook, inserted_chart_frame_xml};
use super::chart_xml::scan_chart;
use super::column_chart::{
    build_column_chart, unused_id, ColumnChartGeometry, ColumnChartInput, ColumnChartPlan,
    ColumnChartSeriesInput,
};
use super::column_chart_package::{
    chart_rels_xml, verify_workbook_values, workbook_xlsx, WORKBOOK_CONTENT_TYPE,
};
use super::graph_parts::relationships;
use super::model::ModelChart;
use super::surgery_parts::{add_content_type, next_relationship_id};

const CHART_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const CHART_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CONTENT_TYPES: &str = "[Content_Types].xml";
const WORKBOOK_REL_ID: &str = "rIdWorkbook";

/// One chart part this pass wrote, for the reference fingerprint verifier.
#[derive(Debug, Clone)]
pub(super) struct InsertedChartRef {
    pub(super) slide_part: String,
    pub(super) rel_id: String,
    pub(super) chart_part: String,
    pub(super) chart_xml: Vec<u8>,
    pub(super) chart_rels_part: String,
    pub(super) chart_rels_xml: Vec<u8>,
    pub(super) workbook_part: String,
    pub(super) workbook_bytes: Vec<u8>,
    pub(super) plan: ColumnChartPlan,
}

/// The rewritten package plus the new chart edges/parts it contains.
pub(super) struct AppliedCharts {
    pub(super) bytes: Vec<u8>,
    pub(super) written: usize,
    pub(super) inserted: Vec<InsertedChartRef>,
}

fn chart_plan(slide_part: &str, chart: &ModelChart) -> Result<ColumnChartPlan, String> {
    let Some(data) = chart.data.as_ref() else {
        return Err(format!(
            "{slide_part}: inserted chart has no structured chart_data"
        ));
    };
    let input = ColumnChartInput {
        chart_type: data.chart_type.clone(),
        title: chart.title.clone().unwrap_or_default(),
        categories: data.labels.clone(),
        series: data
            .datasets
            .iter()
            .map(|dataset| ColumnChartSeriesInput {
                name: dataset.label.clone(),
                values: dataset.data.clone(),
            })
            .collect(),
        geometry: ColumnChartGeometry {
            x: chart.rect.x,
            y: chart.rect.y,
            width: chart.rect.width,
            height: chart.rect.height,
            rotation: chart.rotation,
        },
    };
    build_column_chart(&input).map_err(|diagnostic| {
        format!(
            "{slide_part}: inserted chart refused ({}): {}",
            diagnostic.code(),
            diagnostic.message()
        )
    })
}

/// Adds one frame, chart part, embedded workbook, chart relationships,
/// slide relationship and content-type overrides per chart.
pub(super) fn apply_chart_insertions(
    original: &[u8],
    charts: &[(String, ModelChart)],
) -> Result<AppliedCharts, String> {
    if charts.is_empty() {
        return Ok(AppliedCharts {
            bytes: original.to_vec(),
            written: 0,
            inserted: Vec::new(),
        });
    }
    let mut names: BTreeSet<String> = part_names(original)?.into_iter().collect();
    let Some(mut types) = read_part_text(original, CONTENT_TYPES)? else {
        return Err("the package has no [Content_Types].xml".to_string());
    };
    let mut edits = PackageEdits::new();
    let mut inserted = Vec::new();
    let mut written = 0usize;

    let mut grouped: Vec<(String, Vec<&ModelChart>)> = Vec::new();
    for (slide_part, chart) in charts {
        match grouped.iter_mut().find(|(part, _)| part == slide_part) {
            Some((_, list)) => list.push(chart),
            None => grouped.push((slide_part.clone(), vec![chart])),
        }
    }

    for (slide_part, slide_charts) in grouped {
        let slide_xml = read_part_text(original, &slide_part)?
            .ok_or_else(|| format!("slide part {slide_part} is missing"))?;
        let mut frames = String::new();
        let mut used_ids = slide_shape_ids(&slide_xml)?;
        let rels_part = rels_part_name(&slide_part);
        let existing_rels = read_part_text(original, &rels_part)?;
        let rels_existed = existing_rels.is_some();
        let mut rels = existing_rels.unwrap_or_else(|| {
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{RELS_NS}\"></Relationships>")
        });
        let mut used_rel_ids: BTreeSet<String> = BTreeSet::new();
        let mut chart_count = 0usize;
        for chart in slide_charts {
            let plan = chart_plan(&slide_part, chart)?;
            let chart_part = next_chart_part(&mut names)?;
            let workbook_part = next_workbook_part(&mut names)?;
            let rel_id = allocate_rel_id(&rels, &mut used_rel_ids)?;
            rels = append_relationship(&rels, &rel_id, &chart_part)?;
            let id = unused_id(&used_ids)
                .ok_or_else(|| format!("{slide_part}: no free nonvisual shape id remains"))?;
            used_ids.push(id);
            frames.push_str(&inserted_chart_frame_xml(
                id,
                &rel_id,
                chart.rect,
                chart.rotation,
            ));
            let Some(data) = chart.data.as_ref() else {
                return Err(format!(
                    "{slide_part}: inserted chart has no structured chart_data"
                ));
            };
            let chart_xml = chart_part_xml_with_workbook(
                data,
                chart.title.as_deref(),
                WORKBOOK_REL_ID,
            )
            .into_bytes();
            let chart_rels_part = rels_part_name(&chart_part);
            let chart_rels = chart_rels_xml(&workbook_part).into_bytes();
            let workbook = workbook_xlsx(&plan)?;
            edits.add(&chart_part, chart_xml.clone());
            edits.add(&chart_rels_part, chart_rels.clone());
            edits.add(&workbook_part, workbook.clone());
            names.insert(chart_part.clone());
            names.insert(chart_rels_part.clone());
            names.insert(workbook_part.clone());
            types = add_content_type(&types, &chart_part, CHART_CONTENT_TYPE);
            types = add_content_type(&types, &workbook_part, WORKBOOK_CONTENT_TYPE);
            inserted.push(InsertedChartRef {
                slide_part: slide_part.clone(),
                rel_id,
                chart_part,
                chart_xml,
                chart_rels_part,
                chart_rels_xml: chart_rels,
                workbook_part,
                workbook_bytes: workbook,
                plan,
            });
            chart_count = chart_count.saturating_add(1);
        }
        let with_frames = insert_frames(&slide_xml, &frames)?;
        edits.put(&slide_part, with_frames.into_bytes());
        if rels_existed {
            edits.put(&rels_part, rels.into_bytes());
        } else {
            edits.add(&rels_part, rels.into_bytes());
        }
        written = written.saturating_add(2 + chart_count.saturating_mul(3));
    }
    edits.put(CONTENT_TYPES, types.into_bytes());
    let bytes = rewrite_package_editing(original, &edits)?;
    for item in &inserted {
        verify_inserted_chart(&bytes, item)?;
    }
    Ok(AppliedCharts {
        bytes,
        written,
        inserted,
    })
}

fn verify_inserted_chart(package: &[u8], inserted: &InsertedChartRef) -> Result<(), String> {
    let slide_rels = relationships(package, &inserted.slide_part)
        .map_err(|failure| format!("inserted chart slide relationships: {failure:?}"))?;
    let Some(edge) = slide_rels.get(&inserted.rel_id) else {
        return Err(format!(
            "inserted chart relationship {} is missing on {}",
            inserted.rel_id, inserted.slide_part
        ));
    };
    if edge.external
        || !edge.rel_type.ends_with("/chart")
        || edge.target.as_deref() != Some(inserted.chart_part.as_str())
    {
        return Err(format!(
            "inserted chart relationship {} does not target {}",
            inserted.rel_id, inserted.chart_part
        ));
    }
    let chart_rels = relationships(package, &inserted.chart_part)
        .map_err(|failure| format!("inserted chart relationships: {failure:?}"))?;
    let Some(workbook_edge) = chart_rels.get(WORKBOOK_REL_ID) else {
        return Err(format!(
            "inserted chart {} has no embedded workbook relationship",
            inserted.chart_part
        ));
    };
    if workbook_edge.external
        || workbook_edge.target.as_deref() != Some(inserted.workbook_part.as_str())
    {
        return Err(format!(
            "inserted chart {} workbook relationship does not target {}",
            inserted.chart_part, inserted.workbook_part
        ));
    }
    let chart_bytes = read_part_bytes(package, &inserted.chart_part)
        .map_err(|error| format!("could not read inserted chart part: {error}"))?
        .ok_or_else(|| format!("inserted chart part {} is missing", inserted.chart_part))?;
    let chart_xml = String::from_utf8(chart_bytes)
        .map_err(|_| "inserted chart XML is not UTF-8".to_string())?;
    Document::parse(&chart_xml)
        .map_err(|error| format!("inserted chart XML is invalid: {error}"))?;
    if !chart_xml.contains(&format!("r:id=\"{WORKBOOK_REL_ID}\"")) {
        return Err("inserted chart XML has no embedded workbook reference".to_string());
    }
    let scanned = scan_chart(&chart_xml)?;
    if scanned.len() != inserted.plan.series.len() {
        return Err("inserted chart series count changed".to_string());
    }
    for (index, series) in scanned.iter().enumerate() {
        let Some(expected) = inserted.plan.series.get(index) else {
            return Err("inserted chart series is missing from the plan".to_string());
        };
        if series.formula.as_deref() != Some(expected.value_formula.as_str()) {
            return Err(format!(
                "inserted chart series {index} formula does not match {}",
                expected.value_formula
            ));
        }
        if series.points.len() != expected.values.len() {
            return Err(format!(
                "inserted chart series {index} has {} points for {} values",
                series.points.len(),
                expected.values.len()
            ));
        }
        for (point, value) in series.points.iter().zip(expected.values.iter()) {
            if (point.value - *value).abs() > 1e-9 {
                return Err(format!(
                    "inserted chart point {} holds {} instead of {value}",
                    point.idx, point.value
                ));
            }
        }
    }
    verify_workbook_values(package, &inserted.workbook_part, &inserted.plan)
}

fn rels_part_name(part: &str) -> String {
    let base = part.rsplit('/').next().unwrap_or(part);
    match part.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{base}.rels"),
        None => format!("_rels/{base}.rels"),
    }
}

fn next_chart_part(names: &mut BTreeSet<String>) -> Result<String, String> {
    let highest = names
        .iter()
        .filter_map(|name| {
            let rest = name.strip_prefix("ppt/charts/chart")?;
            let number = rest.strip_suffix(".xml")?;
            number.parse::<usize>().ok()
        })
        .max()
        .unwrap_or(0);
    let mut number = highest
        .checked_add(1)
        .ok_or_else(|| "no chart part number remains".to_string())?;
    loop {
        let candidate = format!("ppt/charts/chart{number}.xml");
        if names.insert(candidate.clone()) {
            return Ok(candidate);
        }
        number = number
            .checked_add(1)
            .ok_or_else(|| "no chart part number remains".to_string())?;
    }
}

fn next_workbook_part(names: &mut BTreeSet<String>) -> Result<String, String> {
    let highest = names
        .iter()
        .filter_map(|name| {
            let rest = name.strip_prefix("ppt/embeddings/workbook")?;
            let number = rest.strip_suffix(".xlsx")?;
            number.parse::<usize>().ok()
        })
        .max()
        .unwrap_or(0);
    let mut number = highest
        .checked_add(1)
        .ok_or_else(|| "no embedded workbook number remains".to_string())?;
    loop {
        let candidate = format!("ppt/embeddings/workbook{number}.xlsx");
        if names.insert(candidate.clone()) {
            return Ok(candidate);
        }
        number = number
            .checked_add(1)
            .ok_or_else(|| "no embedded workbook number remains".to_string())?;
    }
}

fn append_relationship(rels: &str, id: &str, target_part: &str) -> Result<String, String> {
    let target = target_part
        .strip_prefix("ppt/charts/")
        .map(|file| format!("../charts/{file}"))
        .unwrap_or_else(|| target_part.to_string());
    let entry = format!(
        "<Relationship Id=\"{}\" Type=\"{CHART_REL_TYPE}\" Target=\"{}\"/>",
        escape_attr(id),
        escape_attr(&target)
    );
    let Some(position) = rels.rfind("</") else {
        return Err("the slide relationship part has no closing root".to_string());
    };
    let mut out = String::with_capacity(rels.len() + entry.len());
    out.push_str(&rels[..position]);
    out.push_str(&entry);
    out.push_str(&rels[position..]);
    Ok(out)
}

fn insert_frames(slide_xml: &str, frames: &str) -> Result<String, String> {
    let Some(position) = slide_xml.rfind("</p:spTree>") else {
        return Err("the slide has no p:spTree to insert a chart into".to_string());
    };
    let mut out = String::with_capacity(slide_xml.len() + frames.len());
    out.push_str(&slide_xml[..position]);
    out.push_str(frames);
    out.push_str(&slide_xml[position..]);
    Ok(out)
}

fn existing_rel_ids(rels: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let Ok(document) = Document::parse(rels) else {
        return ids;
    };
    for element in &document.elements {
        if element.local != "Relationship" {
            continue;
        }
        if let Some(id) = attr_unprefixed(element, "Id") {
            ids.insert(id.to_string());
        }
    }
    ids
}

fn allocate_rel_id(rels: &str, used: &mut BTreeSet<String>) -> Result<String, String> {
    let mut existing = existing_rel_ids(rels);
    existing.extend(used.iter().cloned());
    if existing.is_empty() {
        let fallback = next_relationship_id(rels);
        used.insert(fallback.clone());
        return Ok(fallback);
    }
    let highest = existing
        .iter()
        .filter_map(|id| id.strip_prefix("rId")?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    let mut number = highest
        .checked_add(1)
        .ok_or_else(|| "no free slide relationship id remains".to_string())?;
    loop {
        let candidate = format!("rId{number}");
        if !existing.contains(&candidate) {
            used.insert(candidate.clone());
            return Ok(candidate);
        }
        number = number
            .checked_add(1)
            .ok_or_else(|| "no free slide relationship id remains".to_string())?;
    }
}

/// The next free slide-scoped nonvisual shape id, above every existing shape
/// and timing reference, filling a free gap when one exists.
fn slide_shape_ids(slide_xml: &str) -> Result<Vec<u32>, String> {
    let mut used = vec![1u32];
    if let Some(id) = crate::ooxml::timing::scan_timing(slide_xml).highest_shape_id() {
        used.push(id);
    }
    let document = Document::parse(slide_xml)
        .map_err(|error| format!("slide XML is not valid: {error}"))?;
    for element in &document.elements {
        if element.local != "cNvPr" {
            continue;
        }
        if let Some(id) = attr_unprefixed(element, "id")
            .and_then(|value| value.trim().parse::<u32>().ok())
        {
            used.push(id);
        }
    }
    used.sort_unstable();
    used.dedup();
    Ok(used)
}
