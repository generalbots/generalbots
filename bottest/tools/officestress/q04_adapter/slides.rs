//! Slides workload: PPTX import -> slide viewport/edit -> PPTX export (#4718).

use super::metrics::{elapsed_ms, measure_batch_latency_ms, Metrics, EDIT_MARKER};
use super::probe::measure_cancellation;
use botslides::ooxml::package::rewrite_package;
use botslides::pptx::{export_pptx_with_original, export_to_pptx, load_pptx};
use botslides::storage::create_presentation_with;
use botslides::types::{ElementContent, ElementStyle, Presentation, Slide, SlideElement};
use botslides::ui::export_to_svg;
use std::sync::Arc;
use std::time::Instant;

pub(crate) fn run(input: &Arc<Vec<u8>>) -> Result<Metrics, String> {
    let open_started = Instant::now();
    let opened = open_deck(input.as_slice());
    let (mut presentation, active_bytes, open_latency_ms, fallback_used) = match opened {
        Ok(deck) => (deck, Arc::clone(input), elapsed_ms(open_started), false),
        Err(open_error) => {
            let fallback_deck = create_presentation_with("q04-runner", Some("q04 synthetic"), None);
            let fallback_started = Instant::now();
            let package = export_to_pptx(&fallback_deck)
                .map_err(|error| format!("slides fallback package failed: {error}"))?;
            let active = Arc::new(package);
            let deck = load_pptx(active.as_slice()).map_err(|error| {
                format!("slides open failed: {open_error}; fallback open failed: {error}")
            })?;
            (deck, active, elapsed_ms(fallback_started), true)
        }
    };
    let decoded_bytes = decoded_deck_bytes(&presentation);
    if decoded_bytes == 0 {
        return Err("slides open decoded no deck model bytes".to_string());
    }

    let first_slide = presentation
        .slides
        .first()
        .ok_or_else(|| "slides deck has no slides".to_string())?;
    let mut viewport_len = 0usize;
    let first_viewport_ms = measure_batch_latency_ms(|| {
        viewport_len = export_to_svg(first_slide, 1280, 720).len();
        Ok(())
    })?;
    if viewport_len == 0 {
        return Err("slides first viewport rendered no output".to_string());
    }

    let mut inserted = false;
    let edit_latency_ms = measure_batch_latency_ms(|| {
        let first_slide = presentation
            .slides
            .first_mut()
            .ok_or_else(|| "slides deck has no slides".to_string())?;
        for element in &mut first_slide.elements {
            if let Some(text) = element.content.text.as_mut() {
                if !text.is_empty() {
                    let base_len = text
                        .strip_suffix(EDIT_MARKER)
                        .map_or(text.len(), str::len);
                    text.truncate(base_len);
                    text.push_str(EDIT_MARKER);
                    return Ok(());
                }
            }
        }
        if !inserted {
            first_slide.elements.push(SlideElement {
                id: "q04-deterministic-edit".to_string(),
                element_type: "text".to_string(),
                x: 24.0,
                y: 24.0,
                width: 320.0,
                height: 60.0,
                rotation: 0.0,
                content: ElementContent {
                    text: Some(EDIT_MARKER.to_string()),
                    ..Default::default()
                },
                style: ElementStyle::default(),
                animations: Vec::new(),
                z_index: 100,
                locked: false,
            });
            inserted = true;
        }
        Ok(())
    })?;

    let save_started = Instant::now();
    let saved = export_pptx_with_original(&presentation, Some(active_bytes.as_slice()))
        .map_err(|error| format!("slides save failed: {error}"))?
        .bytes;
    let save_latency_ms = elapsed_ms(save_started);
    let bytes_rewritten = saved.len() as u64;
    if bytes_rewritten == 0 {
        return Err("slides save produced no bytes".to_string());
    }
    verify_saved_reopen(&saved)?;

    let probe_slide: Arc<Slide> = Arc::new(
        presentation
            .slides
            .first()
            .cloned()
            .ok_or_else(|| "slides deck has no slides".to_string())?,
    );
    let cancellation_time_ms = measure_cancellation(move || {
        export_to_svg(probe_slide.as_ref(), 1280, 720).len()
    })?;

    Ok(Metrics {
        decoded_bytes,
        open_latency_ms,
        first_viewport_ms,
        edit_latency_ms,
        save_latency_ms,
        cancellation_time_ms,
        bytes_rewritten,
        fallback_used,
    })
}

fn verify_saved_reopen(saved: &[u8]) -> Result<(), String> {
    let reopened =
        load_pptx(saved).map_err(|error| format!("slides cold reopen failed: {error}"))?;
    if reopened.slides.is_empty() {
        return Err("slides cold reopen decoded no slides".to_string());
    }
    let has_edit = reopened.slides.iter().any(|slide| {
        slide.elements.iter().any(|element| {
            element
                .content
                .text
                .as_deref()
                .map(|text| text.contains(EDIT_MARKER))
                .unwrap_or(false)
        })
    });
    if !has_edit {
        return Err("slides cold reopen lost the deterministic edit".to_string());
    }
    Ok(())
}

fn open_deck(input: &[u8]) -> Result<Presentation, String> {
    match load_pptx(input) {
        Ok(deck) => Ok(deck),
        Err(first_error) => {
            let repaired = repair_generated_manifest(input)?;
            if repaired.as_slice() == input {
                return Err(format!("slides open failed: {first_error}"));
            }
            load_pptx(&repaired).map_err(|error| {
                format!("slides open failed: {first_error}; manifest retry failed: {error}")
            })
        }
    }
}

fn repair_generated_manifest(input: &[u8]) -> Result<Vec<u8>, String> {
    let targets = ["ppt/presentation.xml"];
    rewrite_package(input, &targets, |part, bytes| {
        if part != "ppt/presentation.xml" {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(bytes);
        match repair_presentation_xml(&text) {
            Some(repaired) => Ok(Some(repaired.into_bytes())),
            None => Ok(None),
        }
    })
}

fn repair_presentation_xml(xml: &str) -> Option<String> {
    const NEEDLE: &str = "r:id=\"rIdS";
    let mut output = String::with_capacity(xml.len());
    let mut rest = xml;
    let mut changed = false;
    while let Some(position) = rest.find(NEEDLE) {
        output.push_str(&rest[..position]);
        let after = &rest[position + NEEDLE.len()..];
        let Some(end) = after.find('"') else {
            return None;
        };
        let digits = &after[..end];
        let Ok(index) = digits.parse::<usize>() else {
            return None;
        };
        output.push_str(&format!("r:id=\"rId{}\"", index.saturating_add(2)));
        rest = &after[end + 1..];
        changed = true;
    }
    output.push_str(rest);
    changed.then_some(output)
}

fn decoded_deck_bytes(presentation: &Presentation) -> u64 {
    let mut total = presentation.name.len();
    for slide in &presentation.slides {
        total = total.saturating_add(slide.id.len());
        for element in &slide.elements {
            total = total.saturating_add(element.element_type.len());
            if let Some(text) = &element.content.text {
                total = total.saturating_add(text.len());
            }
            if let Some(html) = &element.content.html {
                total = total.saturating_add(html.len());
            }
            if let Some(source) = &element.content.src {
                total = total.saturating_add(source.len().saturating_mul(3) / 4);
            }
            if let Some(table) = &element.content.table_data {
                for row in &table.cells {
                    for cell in row {
                        total = total.saturating_add(cell.content.len());
                    }
                }
            }
        }
        if let Some(notes) = &slide.notes {
            total = total.saturating_add(notes.len());
        }
    }
    total as u64
}
