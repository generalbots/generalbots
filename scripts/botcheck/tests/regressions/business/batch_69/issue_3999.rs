use super::support::{
    require_absent, require_match, require_text, strip_css_comments, suite, LOCALES,
};
use super::vision_selection::{
    crop_file, crop_to_canvas, normalize_region, pixel_rect, region_from_points, signature,
    valid_region, Region, SelectionController,
};

const KEYS: [&str; 13] = [
    "vision-selection-choose",
    "vision-selection-reset",
    "vision-selection-read",
    "vision-selection-hint",
    "vision-selection-invalid",
    "vision-selection-summary",
    "vision-selection-area-label",
    "vision-selection-left",
    "vision-selection-top",
    "vision-selection-width",
    "vision-selection-height",
    "vision-selection-stale",
    "vision-selection-empty",
];

fn close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 0.0002,
        "{label} ({actual} != {expected})"
    );
}

fn selection_pixels() -> Vec<Vec<i64>> {
    let mut pixels = Vec::new();
    for y in 0..4 {
        let mut row = Vec::new();
        for x in 0..4 {
            row.push(x + y * 4);
        }
        pixels.push(row);
    }
    pixels
}

#[test]
fn normalised_space_clamping_and_whole_pixel_edges() {
    let region = Region {
        left: 0.1,
        top: 0.2,
        width: 0.3,
        height: 0.4,
    };
    let rect = pixel_rect(Some(region), 1000.0, 500.0);
    assert_eq!(
        rect.map(|r| (r.left, r.top, r.width, r.height)),
        Some((100, 100, 300, 200))
    );
    let right = Region {
        left: 0.5,
        top: 0.0,
        width: 0.5,
        height: 1.0,
    };
    match pixel_rect(Some(right), 1001.0, 10.0) {
        Some(value) => assert_eq!(value.left + value.width, 1001),
        None => assert!(false, "right edge rectangle missing"),
    }
    assert!(pixel_rect(Some(Region { left: 1.0, top: 0.0, width: 0.0, height: 0.5 }), 100.0, 100.0).is_none());
    assert!(pixel_rect(Some(Region { left: 0.9995, top: 0.0, width: 0.0005, height: 1.0 }), 800.0, 10.0).is_none());
    assert!(pixel_rect(Some(Region { left: 0.2, top: 0.2, width: 0.6, height: 0.6 }), 0.0, 100.0).is_none());

    let normalized = normalize_region(Some(Region {
        left: -0.2,
        top: 0.9,
        width: 0.4,
        height: 0.4,
    }));
    match normalized {
        Some(value) => {
            assert!((value.left - -0.2).abs() < 1e-9);
            assert!((value.width - 0.4).abs() < 1e-9);
            assert!(!valid_region(Some(value)));
        }
        None => assert!(false, "normalized region missing"),
    }
    assert!(valid_region(Some(Region { left: 0.0, top: 0.0, width: 0.6, height: 0.6 })));
    assert!(!valid_region(Some(Region { left: 0.9, top: 0.0, width: 0.2, height: 0.2 })));
    assert!(!valid_region(Some(Region { left: 0.0, top: 0.0, width: 0.005, height: 0.5 })));
    assert_eq!(
        signature(Some(region)),
        "0.1000,0.2000,0.3000,0.4000"
    );
    assert_eq!(signature(None), "");
    assert!(region_from_points(0.0, 0.0, 0.5, 0.5).is_some());
}

#[test]
fn crop_contains_only_chosen_rectangle_and_crop_file_encodes_it() {
    let pixels = selection_pixels();
    let region = Region {
        left: 0.25,
        top: 0.25,
        width: 0.5,
        height: 0.5,
    };
    let (rect, selected) = match crop_to_canvas(&pixels, Some(region)) {
        Some(value) => value,
        None => {
            assert!(false, "crop missing");
            return;
        }
    };
    assert_eq!((rect.left, rect.top, rect.width, rect.height), (1, 1, 2, 2));
    assert_eq!(selected, vec![vec![5, 6], vec![9, 10]]);
    let flat: Vec<i64> = selected.clone().into_iter().flatten().collect();
    assert!(flat.iter().all(|value| *value == 5 || *value == 6 || *value == 9 || *value == 10));

    match crop_file(&pixels, Some(region)) {
        Ok(crop) => {
            assert_eq!(crop.signature, "0.2500,0.2500,0.5000,0.5000");
            assert_eq!(crop.width, 2);
            assert_eq!(crop.height, 2);
            assert!(crop.data_url.starts_with("data:image/png;base64,"));
            assert_eq!(crop.pixels, vec![vec![5, 6], vec![9, 10]]);
            assert_eq!(crop.blob_type, "image/png");
        }
        Err(error) => assert!(false, "crop_file failed: {error}"),
    }
    match crop_file(
        &pixels,
        Some(Region { left: 1.2, top: 0.0, width: 0.2, height: 0.2 }),
    ) {
        Ok(_) => assert!(false, "an out-of-bounds crop must be refused"),
        Err(error) => assert!(error.to_lowercase().contains("area")),
    }
}

#[test]
fn controller_choose_drag_resize_keyboard_bounds_reset() {
    let mut controller = SelectionController::new();
    controller.enable();
    assert!(!controller.controls_hidden);
    assert!(controller.region.is_none());
    assert!(controller.read_disabled);

    controller.choose();
    assert!(controller.region.is_some());
    assert!(controller.valid);
    match controller.events.last() {
        Some(event) => assert_eq!(event.source.as_deref(), Some("choose")),
        None => assert!(false, "choose event missing"),
    }
    assert!(!controller.read_disabled);

    controller.keydown("ArrowRight", false, false);
    let moved_left = match controller.region {
        Some(region) => region.left,
        None => 0.0,
    };
    close(moved_left, 0.21, "ArrowRight moves one percent");
    controller.keydown("ArrowUp", true, false);
    let shrunk_height = match controller.region {
        Some(region) => region.height,
        None => 0.0,
    };
    close(shrunk_height, 0.59, "Alt+ArrowUp shrinks height");
    controller.keydown("Escape", false, false);
    assert!(controller.region.is_none());
    assert!(controller.read_disabled);

    controller.choose();
    controller.pointer_down_stage(50.0, 25.0, None);
    controller.pointer_move(150.0, 75.0);
    controller.pointer_up();
    let dragged = match controller.region {
        Some(value) => value,
        None => {
            assert!(false, "dragged region missing");
            return;
        }
    };
    close(dragged.left, 0.25, "drag left");
    close(dragged.top, 0.25, "drag top");
    close(dragged.width, 0.5, "drag width");
    close(dragged.height, 0.5, "drag height");
    assert_eq!(controller.read_calls.len(), 0);

    controller.pointer_down_stage(50.0, 25.0, Some("nw"));
    controller.pointer_move(70.0, 35.0);
    controller.pointer_up();
    let resized_left = match controller.region {
        Some(region) => region.left,
        None => 0.0,
    };
    let resized_width = match controller.region {
        Some(region) => region.width,
        None => 0.0,
    };
    close(resized_left, 0.35, "nw left");
    close(resized_width, 0.4, "nw width");
    assert_eq!(controller.read_calls.len(), 0);
}

#[test]
fn controller_numeric_bounds_validation_stale_pairing_and_reset() {
    let mut controller = SelectionController::new();
    controller.enable();
    controller.choose();
    controller.set_bound("left", "10");
    controller.set_bound("top", "10");
    controller.set_bound("width", "30");
    controller.set_bound("height", "20");
    match controller.region {
        Some(region) => {
            close(region.left, 0.1, "typed left");
            close(region.width, 0.3, "typed width");
        }
        None => assert!(false, "typed region missing"),
    }
    assert!(controller.valid && !controller.read_disabled);

    controller.set_bound("left", "95");
    assert!(!controller.valid && controller.read_disabled);
    assert_eq!(controller.status_tone.as_deref(), Some("danger"));
    let before = controller.read_calls.len();
    controller.read_click();
    assert_eq!(controller.read_calls.len(), before);

    controller.set_bound("left", "10");
    controller.read_click();
    assert_eq!(controller.read_calls.len(), before + 1);
    assert!(controller.valid);
    let sig = controller.signature();
    assert!(!sig.is_empty());
    assert!(controller
        .events
        .iter()
        .any(|event| event.signature == sig));
    controller.click_reset();
    assert!(controller.region.is_none());
    assert_eq!(controller.read_calls.len(), before + 1);
}

#[test]
fn source_wiring_catalogs_and_css_hold() {
    let html = suite("vision/vision.html");
    let js = suite("vision/vision.js");
    let css = strip_css_comments(&suite("vision/vision-selection.css"));
    require_text(&html, "id=\"visionSelectionLayer\"", "selection layer");
    require_text(&html, "id=\"visionSelectionBox\"", "selection box");
    let core_at = html.find("23_vision_selection_core.js");
    let mod_at = html.find("23_vision_selection.js");
    let app_at = html.find("vision.js?v=");
    match (core_at, mod_at, app_at) {
        (Some(core), Some(module), Some(app)) => {
            assert!(core < module && module < app);
        }
        _ => assert!(false, "selection scripts not loaded in order"),
    }
    require_text(
        &html,
        "id=\"visionSelectionStatus\" role=\"status\" aria-live=\"polite\"",
        "selection status live region",
    );
    assert_eq!(super::support::radio_regex_count(&html, r#"type="number""#), 4);
    assert_eq!(
        super::support::radio_regex_count(&html, r#"inputmode="decimal""#),
        4
    );
    require_text(&html, "id=\"btnChooseArea\"", "choose action");
    require_text(&html, "id=\"btnResetArea\"", "reset action");
    require_text(&html, "id=\"btnReadSelection\"", "read action");

    for needle in [
        "module.cropFile(file, region)",
        "image_url: payload.dataUrl",
        "parameters.region = request.region",
        "source_sha256",
        "barcodeBody.append(\"file\", barcodePayload.blob",
        "data_base64: String(payload.dataUrl || \"\")",
        "state.resultRegion = request.region || \"\"",
        "state.resultRegion || \"\") === selectionSignature()",
        "vision-selection-stale",
        "fromReview ? \"\" : areaNote()",
        "state.token += 1",
        "function selectionChanged()",
        "function readSelection()",
        "analyzeImage(state.file)",
        "selection.reset({ source: \"file\", silent: true })",
    ] {
        require_text(&js, needle, "vision source wiring");
    }
    require_absent(&js, "image_url: imageUrl", "old full-image OCR body is gone");
    require_absent(&js, r"btnChooseArea[\s\S]{0,160}analyzeImage", "Choose area does not start OCR");

    require_text(&css, "var(--id-overlay)", "selection overlay token");
    require_text(&css, "var(--id-accent)", "selection accent token");
    require_match(&css, r"min-height:\s*44px", "44px controls");
    require_absent(&css, r"#[0-9a-fA-F]{3,6}", "selection styles add no ad-hoc colours");
    require_text(&css, "touch-action: none", "dragging does not scroll touch");
    require_text(&css, "@media (max-width: 550px)", "narrow window stacks preview");

    for locale in LOCALES {
        let catalog = super::support::read(&format!(
            "botlib/locales/{locale}/vision-selection.ftl"
        ));
        for key in KEYS {
            require_text(&catalog, &format!("{key} ="), "locale selection key");
        }
        let extra = super::support::read(&format!(
            "botlib/locales/{locale}/suite-apps-extra.ftl"
        ));
        assert!(!extra.contains("vision-selection-choose ="));
    }
    let pt = super::support::read("botlib/locales/pt-BR/vision-selection.ftl");
    require_text(&pt, "vision-selection-read = Ler seleção", "pt-BR read label");
    require_text(
        &pt,
        "vision-selection-invalid = A área deve ficar",
        "pt-BR invalid label",
    );
}
