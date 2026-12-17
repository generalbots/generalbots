//! Behavioral tests for #4258 render observation comparison using the
//! predeclared tolerances and separately recorded product/Word manifests.

use super::*;

fn fixtures() -> Result<(RenderObservation, RenderObservation, RenderTolerances), String> {
    let product = parse_render_observation(include_str!(
        "../tests/fixtures/4258/render_product_first_render.json"
    ))?;
    let word = parse_render_observation(include_str!(
        "../tests/fixtures/4258/render_word_saved.json"
    ))?;
    let tolerances = parse_render_tolerances(include_str!(
        "../tests/fixtures/4258/render_tolerances.json"
    ))?;
    Ok((product, word, tolerances))
}

#[test]
fn render_comparison_passes_within_tolerances_and_masks_only_antialias() -> Result<(), String> {
    let (product, word, tolerances) = fixtures()?;
    let report = compare_render_observations(&product, &word, &tolerances);
    assert!(report.passed, "fixture pair must pass: {:?}", report.errors);
    assert_eq!(report.compared_pages, 6);
    assert_eq!(report.compared_text, 8);
    assert_eq!(report.compared_objects, 2);
    assert_eq!(
        report.masked_antialias_pixels, 1,
        "the single pixel within the predeclared antialias delta is masked"
    );
    assert!(!report.document_sha256.is_empty());
    assert_eq!(
        product.source, "product-first-render",
        "product first render is recorded separately"
    );
    assert_eq!(word.source, "word-saved-bytes");
    Ok(())
}

#[test]
fn render_comparison_fails_on_missing_page_object_label_clipping_and_bounds() -> Result<(), String> {
    let (product, word, tolerances) = fixtures()?;

    let mut missing_page = word.clone();
    missing_page.pages.pop();
    let report = compare_render_observations(&product, &missing_page, &tolerances);
    assert!(!report.passed);
    assert!(
        report.errors.iter().any(|error| error.contains("missing page 6")),
        "missing page must always fail: {:?}",
        report.errors
    );

    let mut missing_object = word.clone();
    missing_object.objects.pop();
    let report = compare_render_observations(&product, &missing_object, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("missing object textbox.anchor.1")),
        "missing object must always fail: {:?}",
        report.errors
    );

    let mut missing_label = word.clone();
    missing_label.text_bounds[0].label = "  ".to_string();
    let report = compare_render_observations(&product, &missing_label, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("missing its label")),
        "missing label must always fail: {:?}",
        report.errors
    );

    let mut clipped = product.clone();
    clipped.text_bounds[0].bounds.x = 500.0;
    let report = compare_render_observations(&clipped, &word, &tolerances);
    assert!(!report.passed);
    assert!(
        report.errors.iter().any(|error| error.contains("is clipped")),
        "clipped text must fail: {:?}",
        report.errors
    );

    let mut shifted = word.clone();
    shifted.text_bounds[0].bounds.x = 74.0;
    let report = compare_render_observations(&product, &shifted, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("bounds exceed predeclared tolerance")),
        "bounds beyond tolerance must fail: {:?}",
        report.errors
    );

    let mut swapped_variant = word.clone();
    swapped_variant.pages[2].footer = Some("Body even footer".to_string());
    let report = compare_render_observations(&product, &swapped_variant, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("page 3 footer mismatch")),
        "swapped odd/even footer must fail: {:?}",
        report.errors
    );

    let mut wrong_number = word.clone();
    wrong_number.pages[1].printed_number = Some("1".to_string());
    let report = compare_render_observations(&product, &wrong_number, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("printed number mismatch")),
        "wrong page-number reset must fail: {:?}",
        report.errors
    );
    Ok(())
}

#[test]
fn render_comparison_rejects_beyond_antialias_and_unseparated_sources() -> Result<(), String> {
    let (product, word, tolerances) = fixtures()?;

    let mut different_pixel = word.clone();
    different_pixel.raster_frames[0].rgba[12] = 190;
    let report = compare_render_observations(&product, &different_pixel, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("raster difference beyond approved antialias mask")),
        "non-antialias raster difference must fail: {:?}",
        report.errors
    );

    let mut mixed_source = product.clone();
    mixed_source.source = "word-saved-bytes".to_string();
    let report = compare_render_observations(&mixed_source, &word, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("product render source must be recorded")),
        "product first render must be recorded separately: {:?}",
        report.errors
    );

    let mut changed_hash = word.clone();
    changed_hash.document_sha256 = "different".to_string();
    let report = compare_render_observations(&product, &changed_hash, &tolerances);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("saved-bytes hash mismatch")),
        "comparison requires the same saved bytes: {:?}",
        report.errors
    );

    let mut zero_tolerance = tolerances.clone();
    zero_tolerance.text_bounds_pt = 0.0;
    let report = compare_render_observations(&product, &word, &zero_tolerance);
    assert!(!report.passed);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("must be predeclared and positive")),
        "tolerances must be explicitly predeclared: {:?}",
        report.errors
    );
    assert!(parse_render_tolerances("not json").is_err());
    assert!(parse_render_observation("not json").is_err());
    Ok(())
}
