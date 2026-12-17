use super::layout_geometry::*;
use super::layout_pages::*;
use super::layout_rules::*;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn page_variant_for(page: &Page, first_page_different: bool) -> &'static str {
    if page.is_section_first && first_page_different {
        return "first";
    }
    if page.number % 2 == 0 {
        "even"
    } else {
        "odd"
    }
}

pub fn variant_value(
    bucket: Option<&Variants>,
    variant: &str,
    fallback: Option<&Variants>,
) -> String {
    if let Some(value) = bucket {
        if let Some(found) = value.get(variant) {
            return found.clone();
        }
        if let Some(found) = value.odd.as_ref() {
            return found.clone();
        }
    }
    if let Some(value) = fallback {
        if let Some(found) = value.get(variant) {
            return found.clone();
        }
    }
    String::new()
}

fn value_to_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::Null) | None => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

pub fn resolve_fields(template: Option<&str>, ctx: &Value) -> String {
    let text = match template {
        Some(value) => value,
        None => "",
    };
    let rx = match Regex::new(r"(?i)\{\s*\$?\s*(page|total|date|title|author)\s*\}") {
        Ok(rx) => rx,
        Err(_) => return text.to_string(),
    };
    rx.replace_all(text, |caps: &regex::Captures| -> String {
        let name = match caps.get(1) {
            Some(found) => found.as_str().to_lowercase(),
            None => return String::new(),
        };
        value_to_string(ctx.get(&name))
    })
    .to_string()
}

pub fn resolve_page_chrome(
    page: &mut Page,
    section: &Section,
    fields: &Fields,
    total: usize,
) {
    let ctx = json!({
        "page": page.number,
        "total": total,
        "date": fields.date.clone(),
        "title": fields.title.clone(),
        "author": fields.author.clone(),
    });
    let variant = page_variant_for(page, section.first_page_different).to_string();
    page.variant = variant.clone();
    let header = variant_value(Some(&section.header), &variant, None);
    let footer = variant_value(Some(&section.footer), &variant, None);
    page.header_lines = vec![resolve_fields(Some(&header), &ctx)];
    page.footer_lines = vec![resolve_fields(Some(&footer), &ctx)];
    let watermark = match &section.watermark {
        Some(value) => value.as_str(),
        None => "",
    };
    page.watermark = resolve_fields(Some(watermark), &ctx);
}

pub fn page_signature(page: &Page) -> String {
    let boxes: Vec<Value> = page
        .boxes
        .iter()
        .map(|item| {
            json!([
                item.id.clone(),
                item.y,
                item.height,
                item.column,
                item.anchor.clone()
            ])
        })
        .collect();
    let lines: Vec<Value> = page
        .lines
        .iter()
        .map(|line| json!([line.id.clone(), line.text.clone()]))
        .collect();
    let footnotes: Vec<Value> = page
        .footnotes
        .iter()
        .map(|note| json!(note.id.clone()))
        .collect();
    let payload = json!({
        "n": page.number,
        "s": page.section_id.clone(),
        "v": page.variant.clone(),
        "b": boxes,
        "t": lines,
        "f": footnotes,
        "h": page.header_lines.clone(),
        "ft": page.footer_lines.clone(),
        "w": page.watermark.clone(),
    });
    payload.to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaginateResult {
    pub pages: Vec<Page>,
    pub total_pages: usize,
    pub section_count: usize,
    pub fields: Fields,
    pub keep_firings: Vec<RuleFiring>,
    pub reused_count: usize,
    pub changed_from: usize,
    pub changed_pages: Vec<usize>,
}

fn new_page(
    section: &Section,
    index_of_section: usize,
    setup: &Setup,
    pages: &mut Vec<Page>,
    page_number: &mut i64,
    at_section_start: &mut bool,
) {
    if section.restart_numbering && *at_section_start {
        *page_number = section.start_number.max(1) - 1;
    }
    *page_number += 1;
    let geometry = resolve_geometry(
        Some(setup),
        Some(&section.geometry),
        Some(*page_number as f64),
    );
    let page = Page {
        index: pages.len(),
        number: *page_number,
        section_id: section.id.clone(),
        section_index: index_of_section,
        section_name: section.name.clone(),
        is_section_first: *at_section_start,
        geometry,
        lines: Vec::new(),
        footnotes: Vec::new(),
        keep_rules_fired: Vec::new(),
        boxes: Vec::new(),
        line_count: 0,
        signature: String::new(),
        variant: String::new(),
        header_lines: Vec::new(),
        footer_lines: Vec::new(),
        watermark: String::new(),
    };
    pages.push(page);
    *at_section_start = false;
}

pub fn paginate_input(
    lines: &[Line],
    setup: Option<&Setup>,
    sections_input: Option<&[Section]>,
    fields: Option<&Fields>,
    keep: Option<&KeepSettings>,
) -> PaginateResult {
    let setup_value = match setup {
        Some(value) => value.clone(),
        None => default_setup(),
    };
    let sections = build_sections(sections_input);
    let fields_value = match fields {
        Some(value) => value.clone(),
        None => Fields::default(),
    };
    let settings = match keep {
        Some(value) => value.clone(),
        None => KeepSettings::default(),
    };
    let first_geometry = resolve_geometry(
        Some(&setup_value),
        Some(&sections[0].geometry),
        Some(1.0),
    );
    let entries: Vec<Entry> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let metrics = line_metrics(line, &first_geometry);
            Entry {
                id: line.id.clone(),
                line_index: index,
                text: line.text.clone(),
                para_id: line.para_id.clone(),
                keep_with_next: line.keep_with_next,
                keep_group: line.keep_group.clone(),
                table_row: line.table_row,
                force_break: line.force_break,
                metrics,
                footnote: line.footnote.clone(),
            }
        })
        .collect();
    let mut group_heights: BTreeMap<String, f64> = BTreeMap::new();
    for item in &entries {
        if let Some(group) = &item.keep_group {
            let slot = group_heights.entry(group.clone()).or_insert(0.0);
            *slot += item.metrics.height;
        }
    }
    let mut boundaries: BTreeMap<usize, usize> = BTreeMap::new();
    for (index, section) in sections.iter().enumerate() {
        if section.start_line > 0 {
            boundaries.insert(section.start_line as usize, index);
        }
    }
    let mut pages: Vec<Page> = Vec::new();
    let mut page_number = 0i64;
    let mut section_index = 0usize;
    let mut section = sections[0].clone();
    let mut at_section_start = true;
    new_page(
        &section,
        section_index,
        &setup_value,
        &mut pages,
        &mut page_number,
        &mut at_section_start,
    );
    let mut page_idx = pages.len() - 1;
    for (index, item) in entries.iter().enumerate() {
        if let Some(boundary) = boundaries.get(&index) {
            if *boundary != section_index {
                section_index = *boundary;
                section = sections[section_index].clone();
                at_section_start = true;
                new_page(
                    &section,
                    section_index,
                    &setup_value,
                    &mut pages,
                    &mut page_number,
                    &mut at_section_start,
                );
                page_idx = pages.len() - 1;
            }
        }
        if item.force_break && !pages[page_idx].lines.is_empty() {
            new_page(
                &section,
                section_index,
                &setup_value,
                &mut pages,
                &mut page_number,
                &mut at_section_start,
            );
            page_idx = pages.len() - 1;
            let page_index = pages[page_idx].index;
            pages[page_idx].keep_rules_fired.push(RuleFiring {
                rule: "manual-page-break".to_string(),
                id: item.id.clone(),
                page: page_index,
            });
        }
        let decision = break_decision(
            item,
            entries.get(index + 1),
            &pages[page_idx],
            &group_heights,
            &settings,
        );
        if decision.should_break {
            new_page(
                &section,
                section_index,
                &setup_value,
                &mut pages,
                &mut page_number,
                &mut at_section_start,
            );
            page_idx = pages.len() - 1;
            if let Some(rule) = decision.rule {
                let page_index = pages[page_idx].index;
                pages[page_idx].keep_rules_fired.push(RuleFiring {
                    rule,
                    id: item.id.clone(),
                    page: page_index,
                });
            }
        }
        pages[page_idx].lines.push(item.clone());
        if let Some(note) = &item.footnote {
            let page_index = pages[page_idx].index;
            pages[page_idx].footnotes.push(FootnoteOut {
                id: note.id.clone(),
                text: note.text.clone(),
                ref_line_id: item.id.clone(),
                page: page_index,
            });
        }
    }
    apply_widow_orphan(&mut pages, Some(&settings));
    for page in pages.iter_mut() {
        normalize_boxes(page);
    }
    let total = pages.len();
    for index in 0..total {
        let section_index = pages[index].section_index;
        let section_for_page = sections[section_index].clone();
        resolve_page_chrome(
            &mut pages[index],
            &section_for_page,
            &fields_value,
            total,
        );
        let signature = page_signature(&pages[index]);
        pages[index].signature = signature;
    }
    let mut firings: Vec<RuleFiring> = Vec::new();
    for page in &pages {
        firings.extend(page.keep_rules_fired.clone());
    }
    PaginateResult {
        total_pages: pages.len(),
        section_count: sections.len(),
        pages,
        fields: fields_value,
        keep_firings: firings,
        reused_count: 0,
        changed_from: 0,
        changed_pages: Vec::new(),
    }
}

pub fn repaginate(
    previous: Option<&PaginateResult>,
    lines: &[Line],
    setup: Option<&Setup>,
    sections_input: Option<&[Section]>,
    fields: Option<&Fields>,
) -> PaginateResult {
    let mut fresh = paginate_input(lines, setup, sections_input, fields, None);
    let prior = match previous {
        Some(value) => value.pages.clone(),
        None => Vec::new(),
    };
    let limit = prior.len().min(fresh.pages.len());
    let mut reused = 0usize;
    while reused < limit && prior[reused].signature == fresh.pages[reused].signature {
        reused += 1;
    }
    for index in 0..reused {
        fresh.pages[index] = prior[index].clone();
    }
    fresh.reused_count = reused;
    fresh.changed_from = reused;
    fresh.changed_pages = fresh.pages[reused..]
        .iter()
        .map(|page| page.index)
        .collect();
    fresh
}

