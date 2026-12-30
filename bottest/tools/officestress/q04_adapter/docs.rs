//! Docs workload: DOCX import -> semantic viewport/edit -> DOCX export (#4718).

use super::metrics::{elapsed_ms, measure_batch_latency_ms, Metrics, EDIT_MARKER};
use super::probe::measure_cancellation;
use botdocs::semantic::{
    parse, patch, read_blocks, render, BlockKind, Operation, ReadOptions,
};
use botdocs::storage::{convert_docx_to_html, convert_html_to_docx};
use std::sync::Arc;
use std::time::Instant;

pub(crate) fn run(input: &Arc<Vec<u8>>) -> Result<Metrics, String> {
    let open_started = Instant::now();
    let opened = convert_docx_to_html(input.as_slice());
    let (html, open_latency_ms, fallback_used) = match opened {
        Ok(html) => (html, elapsed_ms(open_started), false),
        Err(open_error) => {
            let fallback_html = synthetic_html(input.len());
            let fallback_docx = convert_html_to_docx("q04 synthetic", &fallback_html)
                .map_err(|error| format!("docs fallback package failed: {error}"))?;
            let fallback_started = Instant::now();
            let html = convert_docx_to_html(&fallback_docx).map_err(|error| {
                format!("docs open failed: {open_error}; fallback open failed: {error}")
            })?;
            (html, elapsed_ms(fallback_started), true)
        }
    };
    let decoded_bytes = html.len() as u64;
    if decoded_bytes == 0 {
        return Err("docs open decoded no document model bytes".to_string());
    }

    let mut document = None;
    let mut last_total_blocks = 0usize;
    let first_viewport_ms = measure_batch_latency_ms(|| {
        let parsed = parse(&html);
        let viewport = read_blocks(
            &parsed,
            &ReadOptions {
                page: Some(1),
                from: 0,
                budget_tokens: 4_000,
            },
        );
        last_total_blocks = viewport.total_blocks;
        document = Some(parsed);
        Ok(())
    })?;
    let document = document.ok_or_else(|| "docs first viewport produced no document".to_string())?;
    if last_total_blocks == 0 && document.blocks.is_empty() && !html.is_empty() {
        return Err("docs first viewport found no semantic blocks".to_string());
    }

    let operations = match document.blocks.first() {
        Some(block) => vec![Operation::Replace {
            id: block.id.clone(),
            text: EDIT_MARKER.to_string(),
        }],
        None => vec![Operation::Insert {
            after: None,
            kind: BlockKind::Paragraph,
            text: EDIT_MARKER.to_string(),
        }],
    };
    let mut edited_html = String::new();
    let edit_latency_ms = measure_batch_latency_ms(|| {
        let patched = patch(&document, 1, 1, &operations)
            .map_err(|error| format!("docs edit failed: {error:?}"))?;
        edited_html = render(&patched.document);
        Ok(())
    })?;

    let save_started = Instant::now();
    let saved = convert_html_to_docx("q04 workload", &edited_html)
        .map_err(|error| format!("docs save failed: {error}"))?;
    let bytes_rewritten = saved.len() as u64;
    let save_latency_ms = elapsed_ms(save_started);
    if bytes_rewritten == 0 {
        return Err("docs save produced no bytes".to_string());
    }
    verify_saved_reopen(&saved)?;

    let probe_html = Arc::new(take_chars(&html, 16_384));
    let cancellation_time_ms = measure_cancellation(move || {
        let document = parse(probe_html.as_str());
        read_blocks(
            &document,
            &ReadOptions {
                page: Some(1),
                from: 0,
                budget_tokens: 512,
            },
        )
        .returned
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
    let reopened_html = convert_docx_to_html(saved)
        .map_err(|error| format!("docs cold reopen failed: {error}"))?;
    let reopened = parse(&reopened_html);
    if reopened.blocks.is_empty() {
        return Err("docs cold reopen decoded no semantic blocks".to_string());
    }
    let has_edit = reopened
        .blocks
        .iter()
        .any(|block| block.text.contains(EDIT_MARKER));
    if !has_edit {
        return Err("docs cold reopen lost the deterministic edit".to_string());
    }
    Ok(())
}

fn take_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn synthetic_html(size: usize) -> String {
    let paragraphs = (size / 16_384).clamp(8, 512);
    let mut html = String::new();
    for index in 0..paragraphs {
        html.push_str(&format!(
            "<p>q04 deterministic synthetic paragraph {index}</p>"
        ));
    }
    html
}
