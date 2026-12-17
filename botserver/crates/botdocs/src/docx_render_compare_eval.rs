//! Render-observation comparison helpers for #4258 (split from
//! `docx_render_compare.rs` to keep each module focused and under 450 lines).

use std::collections::BTreeMap;

use super::{
    ObjectObservation, PageObservation, PRODUCT_RENDER_SOURCE, RasterFrame, RenderBounds,
    RenderComparisonReport, RenderObservation, RenderTolerances, TextObservation,
    WORD_RENDER_SOURCE, validate_tolerances,
};

fn bounds_finite(bounds: &RenderBounds) -> bool {
    bounds.x.is_finite()
        && bounds.y.is_finite()
        && bounds.width.is_finite()
        && bounds.height.is_finite()
}

fn check_clipping(
    label: &str,
    observation: &RenderObservation,
    page_number: usize,
    bounds: &RenderBounds,
    tolerance: f64,
    errors: &mut Vec<String>,
) {
    let Some(page) = observation.pages.iter().find(|page| page.page == page_number) else {
        return;
    };
    if !bounds_finite(bounds) {
        errors.push(format!(
            "{label} has non-finite bounds on page {page_number} in {} render",
            observation.source
        ));
        return;
    }
    let overflow_left = -bounds.x;
    let overflow_top = -bounds.y;
    let overflow_right = bounds.x + bounds.width - page.width_pt;
    let overflow_bottom = bounds.y + bounds.height - page.height_pt;
    let overflow = [overflow_left, overflow_top, overflow_right, overflow_bottom]
        .into_iter()
        .fold(0.0_f64, f64::max);
    if overflow > tolerance {
        errors.push(format!(
            "{label} is clipped on page {page_number} in {} render (overflows page by {overflow:.3}pt)",
            observation.source
        ));
    }
}

fn check_bounds_delta(
    label: &str,
    product: &RenderBounds,
    word: &RenderBounds,
    tolerance: f64,
) -> Option<String> {
    if !bounds_finite(product) || !bounds_finite(word) {
        return Some(format!("{label} has non-finite bounds"));
    }
    let deltas = [
        ("x", product.x - word.x),
        ("y", product.y - word.y),
        ("width", product.width - word.width),
        ("height", product.height - word.height),
    ];
    let exceeded: Vec<String> = deltas
        .into_iter()
        .filter(|(_, delta)| delta.abs() > tolerance)
        .map(|(edge, delta)| format!("{edge} delta {delta:.3}pt"))
        .collect();
    if exceeded.is_empty() {
        None
    } else {
        Some(format!(
            "{label} bounds exceed predeclared tolerance {tolerance:.3}pt: {}",
            exceeded.join(", ")
        ))
    }
}

fn compare_pages(
    product: &RenderObservation,
    word: &RenderObservation,
    tolerances: &RenderTolerances,
    errors: &mut Vec<String>,
) -> usize {
    let mut before: BTreeMap<usize, &PageObservation> = BTreeMap::new();
    for page in &product.pages {
        if before.insert(page.page, page).is_some() {
            errors.push(format!("duplicate product page {}", page.page));
        }
    }
    let mut after: BTreeMap<usize, &PageObservation> = BTreeMap::new();
    for page in &word.pages {
        if after.insert(page.page, page).is_some() {
            errors.push(format!("duplicate word page {}", page.page));
        }
    }
    let mut keys: Vec<usize> = before.keys().cloned().collect();
    keys.extend(after.keys().cloned());
    keys.sort();
    keys.dedup();
    let mut compared = 0usize;
    for key in keys {
        match (before.get(&key), after.get(&key)) {
            (Some(_), None) => errors.push(format!("missing page {key} in Word render")),
            (None, Some(_)) => errors.push(format!("missing page {key} in product render")),
            (Some(left), Some(right)) => {
                compared += 1;
                if left.header != right.header {
                    errors.push(format!(
                        "page {key} header mismatch: product={:?} word={:?}",
                        left.header, right.header
                    ));
                }
                if left.footer != right.footer {
                    errors.push(format!(
                        "page {key} footer mismatch: product={:?} word={:?}",
                        left.footer, right.footer
                    ));
                }
                if left.printed_number != right.printed_number {
                    errors.push(format!(
                        "page {key} printed number mismatch: product={:?} word={:?}",
                        left.printed_number, right.printed_number
                    ));
                }
                if (left.width_pt - right.width_pt).abs() > tolerances.paper_metrics_pt
                    || (left.height_pt - right.height_pt).abs() > tolerances.paper_metrics_pt
                {
                    errors.push(format!(
                        "page {key} paper metrics mismatch: product={}x{} word={}x{}",
                        left.width_pt, left.height_pt, right.width_pt, right.height_pt
                    ));
                }
            }
            (None, None) => {}
        }
    }
    compared
}

fn compare_text(
    product: &RenderObservation,
    word: &RenderObservation,
    tolerances: &RenderTolerances,
    errors: &mut Vec<String>,
) -> usize {
    let mut before: BTreeMap<&str, &TextObservation> = BTreeMap::new();
    for text in &product.text_bounds {
        if before.insert(text.id.as_str(), text).is_some() {
            errors.push(format!("duplicate product text id {}", text.id));
        }
    }
    let mut after: BTreeMap<&str, &TextObservation> = BTreeMap::new();
    for text in &word.text_bounds {
        if after.insert(text.id.as_str(), text).is_some() {
            errors.push(format!("duplicate word text id {}", text.id));
        }
    }
    let mut keys: Vec<&str> = before.keys().cloned().collect();
    keys.extend(after.keys().cloned());
    keys.sort();
    keys.dedup();
    let mut compared = 0usize;
    for key in keys {
        match (before.get(key), after.get(key)) {
            (Some(_), None) => errors.push(format!("missing text {key} in Word render")),
            (None, Some(_)) => errors.push(format!("missing text {key} in product render")),
            (Some(left), Some(right)) => {
                compared += 1;
                if left.label.trim().is_empty() || right.label.trim().is_empty() {
                    errors.push(format!("text {key} is missing its label"));
                    continue;
                }
                if left.page != right.page {
                    errors.push(format!(
                        "text {key} page mismatch: product={} word={}",
                        left.page, right.page
                    ));
                }
                if left.label != right.label {
                    errors.push(format!(
                        "text {key} label mismatch: product={:?} word={:?}",
                        left.label, right.label
                    ));
                }
                if left.text != right.text {
                    errors.push(format!("text {key} content mismatch"));
                }
                if left.printed_number != right.printed_number {
                    errors.push(format!(
                        "text {key} printed number mismatch: product={:?} word={:?}",
                        left.printed_number, right.printed_number
                    ));
                }
                if let Some(problem) = check_bounds_delta(
                    &format!("text {key}"),
                    &left.bounds,
                    &right.bounds,
                    tolerances.text_bounds_pt,
                ) {
                    errors.push(problem);
                }
                check_clipping(
                    &format!("text {key}"),
                    product,
                    left.page,
                    &left.bounds,
                    tolerances.text_bounds_pt,
                    errors,
                );
                check_clipping(
                    &format!("text {key}"),
                    word,
                    right.page,
                    &right.bounds,
                    tolerances.text_bounds_pt,
                    errors,
                );
            }
            (None, None) => {}
        }
    }
    compared
}

fn compare_objects(
    product: &RenderObservation,
    word: &RenderObservation,
    tolerances: &RenderTolerances,
    errors: &mut Vec<String>,
) -> usize {
    let mut before: BTreeMap<&str, &ObjectObservation> = BTreeMap::new();
    for object in &product.objects {
        if before.insert(object.id.as_str(), object).is_some() {
            errors.push(format!("duplicate product object id {}", object.id));
        }
    }
    let mut after: BTreeMap<&str, &ObjectObservation> = BTreeMap::new();
    for object in &word.objects {
        if after.insert(object.id.as_str(), object).is_some() {
            errors.push(format!("duplicate word object id {}", object.id));
        }
    }
    let mut keys: Vec<&str> = before.keys().cloned().collect();
    keys.extend(after.keys().cloned());
    keys.sort();
    keys.dedup();
    let mut compared = 0usize;
    for key in keys {
        match (before.get(key), after.get(key)) {
            (Some(_), None) => errors.push(format!("missing object {key} in Word render")),
            (None, Some(_)) => errors.push(format!("missing object {key} in product render")),
            (Some(left), Some(right)) => {
                compared += 1;
                if left.page != right.page {
                    errors.push(format!(
                        "object {key} page mismatch: product={} word={}",
                        left.page, right.page
                    ));
                }
                if left.kind != right.kind {
                    errors.push(format!(
                        "object {key} kind mismatch: product={:?} word={:?}",
                        left.kind, right.kind
                    ));
                }
                if left.text != right.text {
                    errors.push(format!(
                        "object {key} text mismatch: product={:?} word={:?}",
                        left.text, right.text
                    ));
                }
                if let Some(problem) = check_bounds_delta(
                    &format!("object {key}"),
                    &left.bounds,
                    &right.bounds,
                    tolerances.object_bounds_pt,
                ) {
                    errors.push(problem);
                }
                check_clipping(
                    &format!("object {key}"),
                    product,
                    left.page,
                    &left.bounds,
                    tolerances.object_bounds_pt,
                    errors,
                );
                check_clipping(
                    &format!("object {key}"),
                    word,
                    right.page,
                    &right.bounds,
                    tolerances.object_bounds_pt,
                    errors,
                );
            }
            (None, None) => {}
        }
    }
    compared
}

fn compare_rasters(
    product: &RenderObservation,
    word: &RenderObservation,
    tolerances: &RenderTolerances,
    errors: &mut Vec<String>,
) -> usize {
    if product.raster_frames.is_empty() && word.raster_frames.is_empty() {
        return 0;
    }
    let mut before: BTreeMap<usize, &RasterFrame> = BTreeMap::new();
    for frame in &product.raster_frames {
        before.insert(frame.page, frame);
    }
    let mut after: BTreeMap<usize, &RasterFrame> = BTreeMap::new();
    for frame in &word.raster_frames {
        after.insert(frame.page, frame);
    }
    let mut keys: Vec<usize> = before.keys().cloned().collect();
    keys.extend(after.keys().cloned());
    keys.sort();
    keys.dedup();
    let mut masked = 0usize;
    for page in keys {
        let (Some(left), Some(right)) = (before.get(&page), after.get(&page)) else {
            errors.push(format!("missing raster frame for page {page}"));
            continue;
        };
        if left.width != right.width || left.height != right.height {
            errors.push(format!(
                "raster frame size mismatch on page {page}: product={}x{} word={}x{}",
                left.width, left.height, right.width, right.height
            ));
            continue;
        }
        if left.rgba.len() != right.rgba.len() || left.rgba.len() % 4 != 0 {
            errors.push(format!("raster frame byte length mismatch on page {page}"));
            continue;
        }
        for (pixel, (old, new)) in left
            .rgba
            .chunks_exact(4)
            .zip(right.rgba.chunks_exact(4))
            .enumerate()
        {
            let max_delta = old
                .iter()
                .zip(new.iter())
                .map(|(a, b)| (*a).abs_diff(*b))
                .max()
                .unwrap_or(0);
            if max_delta > tolerances.allowed_antialias_delta {
                errors.push(format!(
                    "raster difference beyond approved antialias mask on page {page} pixel {pixel} (delta {max_delta} > {})",
                    tolerances.allowed_antialias_delta
                ));
                break;
            }
            if max_delta > 0 {
                masked += 1;
            }
        }
    }
    masked
}

pub fn compare_render_observations(
    product: &RenderObservation,
    word: &RenderObservation,
    tolerances: &RenderTolerances,
) -> RenderComparisonReport {
    let mut errors = Vec::new();
    if product.source != PRODUCT_RENDER_SOURCE {
        errors.push(format!(
            "product render source must be recorded as {PRODUCT_RENDER_SOURCE:?} (got {:?})",
            product.source
        ));
    }
    if word.source != WORD_RENDER_SOURCE {
        errors.push(format!(
            "Word render source must be recorded separately as {WORD_RENDER_SOURCE:?} (got {:?})",
            word.source
        ));
    }
    if product.case_id != word.case_id {
        errors.push(format!(
            "case id mismatch: product={:?} word={:?}",
            product.case_id, word.case_id
        ));
    }
    if product.document_sha256.is_empty() || product.document_sha256 != word.document_sha256 {
        errors.push(format!(
            "saved-bytes hash mismatch: product={:?} word={:?}",
            product.document_sha256, word.document_sha256
        ));
    }
    if let Err(error) = validate_tolerances(tolerances) {
        errors.push(error);
    }
    let compared_pages = compare_pages(product, word, tolerances, &mut errors);
    let compared_text = compare_text(product, word, tolerances, &mut errors);
    let compared_objects = compare_objects(product, word, tolerances, &mut errors);
    let masked_antialias_pixels = compare_rasters(product, word, tolerances, &mut errors);
    RenderComparisonReport {
        passed: errors.is_empty(),
        errors,
        compared_pages,
        compared_text,
        compared_objects,
        masked_antialias_pixels,
        document_sha256: word.document_sha256.clone(),
    }
}
