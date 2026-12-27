//! #2041/#3268 — saving a deck must not lose the parts the editor model does
//! not represent (theme, masters, layouts, notes, charts, media).
//!
//! These tests exercise the whole round-trip with no external services: the
//! package goes in, the model comes out of the importer, and the save path
//! writes the model back into the package.

use std::io::{Cursor, Read, Write};

use botslides::ooxml::load_pptx_preserving;
use botslides::pptx::{
    load_pptx, model_slides, preserve_pptx, slide_paragraphs, ModelSlide, ModelShape,
    PreservedPptx, SourceTexts,
};
use botslides::ooxml::{GeometryPx, TextFormat};

fn fixture() -> Option<Vec<u8>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../../bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx",
    );
    std::fs::read(path).ok()
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file
            .name()
            .map(|name| name.to_string())
            .unwrap_or_else(|_| String::new());
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read");
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .expect("part")
        .read_to_string(&mut content)
        .expect("read");
    content
}

/// Minimal OPC-ish zip: the preserving path only needs slide parts, so a
/// single part is enough to exercise the decision logic and the patch.
///
/// The one shape holds text and nothing else — no `p:spPr`/`a:xfrm`, no
/// `p:cNvPr`. That is enough for a text patch (its `<a:t>` is addressed by
/// range) and for a paragraph insert, but it is not a slot a new shape can be
/// cloned from: there is no frame to copy a rectangle into and no id to renew.
fn sample_pptx(paragraph: &str) -> Vec<u8> {
    single_slide_pptx(format!(
        "<p:sp><p:txBody><a:p><a:r><a:t>{paragraph}</a:t></a:r></a:p></p:txBody></p:sp>"
    ))
}

/// The same single-part package with a schema-shaped shape: `p:nvSpPr` (so the
/// clone can take a fresh `p:cNvPr/@id`) and `p:spPr/a:xfrm` (the frame a new
/// shape clones and the rectangle the patch rewrites). Its frame is the one
/// `model_of` describes, so only the added shape is planned. `sample_pptx` has
/// neither element, which is exactly why a shape added there is refused.
fn framed_pptx(paragraph: &str) -> Vec<u8> {
    single_slide_pptx(format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"TextBox 1\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm>\
         <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
         <p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>\
         <a:p><a:r><a:t>{paragraph}</a:t></a:r></a:p></p:txBody></p:sp>"
    ))
}

/// One package with a single slide part holding `body`.
fn single_slide_pptx(body: String) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("ppt/slides/slide1.xml", options)
            .expect("entry");
        let xml = format!("<p:sld><p:cSld><p:spTree>{body}</p:spTree></p:cSld></p:sld>");
        zip.write_all(xml.as_bytes()).expect("write");
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

fn source_of(original: &[u8]) -> SourceTexts {
    SourceTexts::of(&load_pptx_preserving(original).expect("parse"))
}

/// One model slide holding a single text box with `paragraphs`.
fn model_of(paragraphs: &[&str]) -> Vec<ModelSlide> {
    vec![ModelSlide {
        source_id: None,
        shapes: vec![ModelShape {
            paragraphs: paragraphs.iter().map(|line| line.to_string()).collect(),
            run_selection: None,
            rect: GeometryPx {
                x: 0.0,
                y: 0.0,
                width: 400.0,
                height: 100.0,
            },
            format: TextFormat::default(),
            rotation: 0.0,
            fill: None,
            fill_opacity: None,
            fill_change: None,
        }],
        tables: Vec::new(),
        pictures: 0,
        picture_frames: Vec::new(),
        picture_rotations: Vec::new(),
        picture_signatures: Vec::new(),
        charts: 0,
        chart_rotations: Vec::new(),
        chart_data: Vec::new(),
        chart_elements: Vec::new(),
        table_rotations: Vec::new(),
        other: Vec::new(),
        other_signatures: Vec::new(),
        notes: Vec::new(),
        part_xml: String::new(),
        needs_media: false,
    }]
}

#[test]
fn unchanged_text_returns_the_original_bytes() {
    let original = sample_pptx("Rice and Beans");
    let source = source_of(&original);
    let model = model_of(&["Rice and Beans"]);
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original);
            assert_eq!(report.preserved, 1);
            assert_eq!(report.re_emitted, 0);
        }
        other => panic!("expected unchanged, got {other:?}"),
    }
}

#[test]
fn edited_text_patches_only_the_slide_part() {
    let original = sample_pptx("Beans");
    let source = source_of(&original);
    let model = model_of(&["Beans and rice"]);
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert_eq!(report.re_emitted, 1);
            assert!(
                part(&bytes, "ppt/slides/slide1.xml").contains("Beans and rice"),
                "the edit must reach the slide XML"
            );
        }
        other => panic!("expected patched, got {other:?}"),
    }
}

#[test]
fn an_added_paragraph_is_patched_not_regenerated() {
    let original = sample_pptx("One");
    let source = source_of(&original);
    let model = model_of(&["One", "Two"]);
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            let xml = part(&bytes, "ppt/slides/slide1.xml");
            assert!(xml.contains(">One<") && xml.contains(">Two<"), "{xml}");
            assert_eq!(report.preserved, 1);
            assert_eq!(report.re_emitted, 1);
        }
        other => panic!("an added paragraph must patch, got {other:?}"),
    }
}

#[test]
fn a_shape_added_by_the_editor_is_patched_into_the_slide() {
    let original = framed_pptx("One");
    let source = source_of(&original);
    let mut model = model_of(&["One"]);
    model[0].shapes.push(ModelShape {
        paragraphs: vec!["New box".to_string()],
        run_selection: None,
        rect: GeometryPx {
            x: 0.0,
            y: 200.0,
            width: 400.0,
            height: 100.0,
        },
        format: TextFormat::default(),
        rotation: 0.0,
        fill: None,
        fill_opacity: None,
        fill_change: None,
    });
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.preserved, 1, "the untouched shape text stays");
            assert_eq!(report.re_emitted, 1, "one new shape paragraph");
            let xml = part(&bytes, "ppt/slides/slide1.xml");
            assert!(xml.contains(">New box<"), "the new shape reaches the slide: {xml}");
            assert!(xml.contains(">One<"), "the original text stays: {xml}");
            // `<p:sp>` matches only a shape open; `<p:spPr>` does not match it.
            assert_eq!(xml.matches("<p:sp>").count(), 2, "{xml}");
            let added = xml
                .split("<p:sp>")
                .find(|block| block.contains("New box"))
                .unwrap_or_else(|| panic!("the new shape is in the package: {xml}"));
            assert!(
                added.contains("<a:ext cx=\"5080000\" cy=\"1270000\"/>"),
                "the clone takes the model rectangle: {added}"
            );
            let mut ids: Vec<&str> = xml
                .split("<p:cNvPr id=\"")
                .skip(1)
                .map(|rest| rest.split('"').next().unwrap_or(""))
                .collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(
                ids.len(),
                2,
                "every shape keeps a distinct p:cNvPr/@id: {xml}"
            );
        }
        other => panic!("expected a patched slide, got {other:?}"),
    }
}

/// The minimal fixture has no frame to clone, so the refusal is the answer —
/// a new shape there would have to be invented XML. The patch path itself is
/// covered by the test above.
#[test]
fn a_shape_added_to_a_slide_with_no_frame_to_clone_is_refused() {
    let original = sample_pptx("One");
    let source = source_of(&original);
    let mut model = model_of(&["One"]);
    model[0].shapes.push(ModelShape {
        paragraphs: vec!["New box".to_string()],
        run_selection: None,
        rect: GeometryPx {
            x: 0.0,
            y: 200.0,
            width: 400.0,
            height: 100.0,
        },
        format: TextFormat::default(),
        rotation: 0.0,
        fill: None,
        fill_opacity: None,
        fill_change: None,
    });
    match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "shape_insert_unanchored");
            assert_eq!(report.slides_patched, 0, "a refusal writes nothing");
        }
        other => panic!("a shape with no frame to clone must be refused, got {other:?}"),
    }
}

/// The attached real deck (3.1 MB, charts, media, notes) must round-trip
/// untouched and change only the edited slide when text moves.
#[test]
fn real_deck_round_trips() {
    let Some(original) = fixture() else {
        return; // fixture is optional in a trimmed checkout
    };
    let parsed = load_pptx_preserving(&original).expect("fixture must parse");
    let source = SourceTexts::of(&parsed);
    let imported = load_pptx(&original).expect("import must parse");
    let model = model_slides(&imported);

    match preserve_pptx(&original, &source, &model).expect("untouched") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original);
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("untouched save must return the source, got {other:?}"),
    }

    let mut edited = model_slides(&imported);
    let Some(first) = edited
        .first_mut()
        .and_then(|slide| slide.shapes.first_mut())
        .and_then(|shape| shape.paragraphs.first_mut())
    else {
        return; // a deck without text cannot exercise the text patch
    };
    *first = format!("{first} (edited)");
    let patched = match preserve_pptx(&original, &source, &edited).expect("patched") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("a text edit must patch, got {other:?}"),
    };
    let before = parts(&original);
    let after = parts(&patched);
    assert_eq!(before.len(), after.len(), "part list must not change");
    for ((name, a), (patched_name, b)) in before.iter().zip(after.iter()) {
        assert_eq!(name, patched_name);
        if name.starts_with("ppt/slides/slide") {
            continue;
        }
        assert_eq!(a, b, "part {name} must stay byte-identical");
    }
}

/// The canvas model comes from the importer, not from the preserving scan. The
/// two must agree on slide order, paragraph counts and rectangles, otherwise
/// the first save of an untouched deck rebuilds it.
#[test]
fn the_imported_model_saves_without_a_rebuild() {
    let Some(original) = fixture() else {
        return;
    };
    let parsed = load_pptx_preserving(&original).expect("fixture must parse");
    let source = SourceTexts::of(&parsed);
    let imported = load_pptx(&original).expect("import must parse");
    assert_eq!(
        source.paragraphs,
        imported.slides.iter().map(slide_paragraphs).collect::<Vec<_>>(),
        "the model and the package must hold the same slides"
    );
    let model = model_slides(&imported);
    // #3268 — formatting is compared byte-for-byte between the imported model
    // and the package, so an untouched deck can never be patched by accident.
    for (source_slide, model_slide) in source.slides.iter().zip(model.iter()) {
        for (source_shape, model_shape) in
            source_slide.shapes.iter().zip(model_slide.shapes.iter())
        {
            assert_eq!(
                model_shape.format,
                source_shape.format.baseline(),
                "the import must mirror the package formatting"
            );
        }
    }
    match preserve_pptx(&original, &source, &model).expect("untouched") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, original);
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("an untouched import must save the source, got {other:?}"),
    }
}

/// Editing one text run of an imported deck patches that slide and leaves the
/// rest of the package (theme, masters, notes, media) intact.
#[test]
fn an_edit_of_an_imported_deck_patches_one_slide() {
    let Some(original) = fixture() else {
        return;
    };
    let parsed = load_pptx_preserving(&original).expect("fixture must parse");
    let source = SourceTexts::of(&parsed);
    let imported = load_pptx(&original).expect("import must parse");
    let mut model = model_slides(&imported);

    let Some((slide_index, edited)) = model
        .iter()
        .position(|slide| {
            slide
                .shapes
                .iter()
                .any(|shape| shape.paragraphs.len() > 1)
        })
        .and_then(|slide_index| {
            model[slide_index]
                .shapes
                .iter_mut()
                .find(|shape| shape.paragraphs.len() > 1)
                .and_then(|shape| shape.paragraphs.last_mut())
                .map(|paragraph| {
                    *paragraph = format!("{paragraph} (edited)");
                    (slide_index, paragraph.clone())
                })
        })
    else {
        return;
    };

    let patched = match preserve_pptx(&original, &source, &model).expect("patched") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("an edited import must patch, got {other:?}"),
    };

    let before = parts(&original);
    let after = parts(&patched);
    let changed: Vec<&str> = before
        .iter()
        .zip(after.iter())
        .filter(|((_, a), (_, b))| a != b)
        .map(|((name, _), _)| name.as_str())
        .collect();
    assert_eq!(
        changed,
        vec![source.parts[slide_index].as_str()],
        "only the edited slide part may change"
    );
    assert!(
        part(&patched, &source.parts[slide_index]).contains(&edited),
        "the edit must reach the slide XML"
    );
}

/// #3812 — the 4.8 CSS px accent rules of the nutrition deck are 45 720 EMU
/// tall. Import must keep that extent; the old pointer-sized floor turned each
/// of them into a 20 px block. Slide 3 holds four of them (Rectangles 6, 11,
/// 16 and 21), all 566 928 EMU wide.
#[test]
fn the_nutrition_deck_keeps_its_thin_accent_rules() {
    let Some(original) = fixture() else {
        return; // fixture is optional in a trimmed checkout
    };
    let imported = load_pptx(&original).expect("import must parse");
    let slide = imported.slides.get(2).expect("the deck has a third slide");

    let expected = 45_720.0 / 12_700.0;
    let mut rules = 0;
    for element in &slide.elements {
        if (element.width * 12_700.0 - 566_928.0).abs() >= 1.0 {
            continue;
        }
        rules += 1;
        assert!(
            (element.height - expected).abs() <= 0.5,
            "the 4.8 px accent must keep its source EMU: got {} px, expected {expected} px",
            element.height
        );
        assert!(
            element.height < 20.0,
            "the old 20 px minimum must not be applied, got {} px",
            element.height
        );
    }
    assert_eq!(rules, 4, "slide 3 holds four 4.8 px accent rules");
}
