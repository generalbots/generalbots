//! #3268 — a structural or formatting edit on a *real* deck is patched into the
//! original package instead of re-authoring it from the minimal model.
//!
//! The fixture is `bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx`:
//! eleven slides, one master, eleven layouts, ten media parts and no notes page.
//! A preserve that keeps its promise must change those parts **and nothing
//! else** — byte for byte — while the edited slide carries the edit.

use std::io::{Cursor, Read};

use botslides::ooxml::load_pptx_preserving;
use botslides::ooxml::{GeometryPx, TextFormat};
use botslides::pptx::{
    load_pptx, model_slides, preserve_pptx, ModelShape, ModelSlide, PreservedPptx, SourceTexts,
};

fn fixture() -> Option<Vec<u8>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../../bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx",
    );
    std::fs::read(path).ok()
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(|name| name.to_string()).unwrap_or_default();
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read");
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn names(bytes: &[u8]) -> Vec<String> {
    entries(bytes).into_iter().map(|(name, _)| name).collect()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .unwrap_or_else(|_| panic!("part {name}"))
        .read_to_string(&mut content)
        .expect("read");
    content
}

/// Every part whose bytes differ or which was added/removed, sorted — the
/// honest answer to "what did the save touch?".
fn changed(before: &[u8], after: &[u8]) -> Vec<String> {
    let before = entries(before);
    let after = entries(after);
    let mut out: Vec<String> = Vec::new();
    for (name, content) in &before {
        match after.iter().find(|(other, _)| other == name) {
            Some((_, now)) if now == content => {}
            _ => out.push(name.clone()),
        }
    }
    for (name, _) in &after {
        if !before.iter().any(|(other, _)| other == name) {
            out.push(name.clone());
        }
    }
    out.sort();
    out
}

/// The parts that hold what the model cannot express: a save must never rewrite
/// them.
const UNMODELLED: [&str; 4] = [
    "ppt/theme/",
    "ppt/slideMasters/",
    "ppt/slideLayouts/",
    "ppt/media/",
];

fn assert_unmodelled_untouched(before: &[u8], after: &[u8]) {
    let after = entries(after);
    for (name, content) in entries(before) {
        if !UNMODELLED.iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        let now = after
            .iter()
            .find(|(other, _)| *other == name)
            .unwrap_or_else(|| panic!("{name} disappeared"));
        assert_eq!(content, now.1, "{name} must keep its bytes");
    }
}

#[test]
fn a_formatting_only_edit_patches_that_run_in_the_real_deck() {
    let Some(original) = fixture() else {
        return; // fixture absent in a trimmed checkout
    };
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse"));
    let imported = load_pptx(&original).expect("import");
    let mut model = model_slides(&imported);

    let Some(shape) = model
        .iter_mut()
        .flat_map(|slide| slide.shapes.iter_mut())
        .find(|shape| shape.paragraphs.len() == 1)
    else {
        return;
    };
    // The first run of this deck is already bold, so the edit flips the flag:
    // writing the value the package already holds would be a no-op.
    let desired = match shape.format.bold {
        Some(true) => Some(false),
        _ => Some(true),
    };
    shape.format.bold = desired;
    let text = shape.paragraphs[0].clone();
    let flag = if desired == Some(true) { "1" } else { "0" };

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.re_emitted, 0, "a formatting edit rewrites no text");
            bytes
        }
        other => panic!("a bold edit must patch, got {other:?}"),
    };
    let touched = changed(&original, &patched);
    assert_eq!(touched.len(), 1, "one slide part: {touched:?}");
    assert_unmodelled_untouched(&original, &patched);
    let xml = part(&patched, &touched[0]);
    let before = part(&original, &touched[0]);
    let needle = format!("b=\"{flag}\"");
    assert_eq!(
        xml.matches(&needle).count(),
        before.matches(&needle).count().saturating_add(1),
        "exactly one run gains b=\"{flag}\": {xml}"
    );
    // The run keeps every other property and its text: only `b` was written.
    let escaped = text.replace('&', "&amp;").replace('<', "&lt;");
    assert!(
        xml.contains(&format!("<a:t>{escaped}</a:t>")),
        "the edited run keeps its text: {xml}"
    );
    assert_eq!(
        xml.matches("<a:t>").count(),
        before.matches("<a:t>").count(),
        "a formatting edit adds and removes no run"
    );
}

#[test]
fn an_added_paragraph_patches_that_shape_in_the_real_deck() {
    let Some(original) = fixture() else {
        return;
    };
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse"));
    let imported = load_pptx(&original).expect("import");
    let mut model = model_slides(&imported);

    let Some(shape) = model
        .iter_mut()
        .flat_map(|slide| slide.shapes.iter_mut())
        .find(|shape| !shape.paragraphs.is_empty())
    else {
        return;
    };
    shape.paragraphs.push("A brand new bullet".to_string());

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.re_emitted, 1, "one paragraph inserted");
            bytes
        }
        other => panic!("an added paragraph must patch, got {other:?}"),
    };
    let touched = changed(&original, &patched);
    assert_eq!(touched.len(), 1, "one slide part: {touched:?}");
    assert_unmodelled_untouched(&original, &patched);
    assert!(
        part(&patched, &touched[0]).contains("A brand new bullet"),
        "the new bullet is in the package"
    );
    assert_eq!(
        names(&original),
        names(&patched),
        "an added paragraph adds no part"
    );
}

#[test]
fn deleting_a_slide_drops_only_that_slide_and_keeps_the_rest() {
    let Some(original) = fixture() else {
        return;
    };
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse"));
    let imported = load_pptx(&original).expect("import");
    let mut model = model_slides(&imported);
    let last = source.parts.len().saturating_sub(1);
    if model.len() < 2 || source.parts.len() < 2 {
        return;
    }
    let removed_part = source.parts[last].clone();
    model.remove(last);

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("a deleted slide must patch, got {other:?}"),
    };

    let after = names(&patched);
    assert!(
        !after.contains(&removed_part),
        "{removed_part} must be gone: {after:?}"
    );
    let presentation = part(&patched, "ppt/presentation.xml");
    assert_eq!(
        presentation.matches("<p:sldId ").count(),
        model.len(),
        "the slide list shrinks: {presentation}"
    );
    let types = part(&patched, "[Content_Types].xml");
    assert!(
        !types.contains(&removed_part),
        "its content-type override is gone: {types}"
    );
    let presentation_rels = part(&patched, "ppt/_rels/presentation.xml.rels");
    let target = format!(
        "slides/{}",
        removed_part.rsplit('/').next().unwrap_or_default()
    );
    assert!(
        !presentation_rels.contains(&target),
        "its presentation relationship is gone: {presentation_rels}"
    );
    assert_unmodelled_untouched(&original, &patched);
    // Every part except the dropped slide, its relationship part and the three
    // deck-level parts keeps its bytes.
    let deck_level = [
        "ppt/presentation.xml",
        "ppt/_rels/presentation.xml.rels",
        "[Content_Types].xml",
    ];
    let removed: Vec<String> = vec![
        removed_part.clone(),
        format!(
            "ppt/slides/_rels/{}.rels",
            removed_part.rsplit('/').next().unwrap_or_default()
        ),
    ];
    for (name, content) in entries(&original) {
        if removed.contains(&name) || deck_level.contains(&name.as_str()) {
            continue;
        }
        let now = entries(&patched)
            .into_iter()
            .find(|(other, _)| *other == name)
            .unwrap_or_else(|| panic!("{name} disappeared"));
        assert_eq!(content, now.1, "{name} must keep its bytes");
    }
    assert_eq!(
        changed(&original, &patched),
        {
            let mut expected: Vec<String> =
                deck_level.iter().map(|name| name.to_string()).collect();
            expected.extend(removed.iter().cloned());
            expected.sort();
            expected
        },
        "only the deck-level parts change and the dropped slide goes"
    );
}

#[test]
fn adding_a_slide_writes_one_fresh_part_and_keeps_every_original() {
    let Some(original) = fixture() else {
        return;
    };
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse"));
    let imported = load_pptx(&original).expect("import");
    let mut model = model_slides(&imported);
    if model.is_empty() {
        return;
    }

    let text = "Added by the editor";
    let added = ModelSlide {
        source_id: None,
        shapes: vec![ModelShape {
            paragraphs: vec![text.to_string()],
            run_selection: None,
            rect: GeometryPx {
                x: 10.0,
                y: 10.0,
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
        part_xml: format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
             xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
             <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
             <p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"TextBox 1\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
             <p:spPr><a:xfrm><a:off x=\"127000\" y=\"127000\"/><a:ext cx=\"5080000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
             <p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
        ),
        needs_media: false,
    };
    model.push(added);
    let expected = model
        .last()
        .map(|slide| slide.part_xml.clone())
        .unwrap_or_default();

    let patched = match preserve_pptx(&original, &source, &model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            bytes
        }
        other => panic!("an added slide must patch, got {other:?}"),
    };

    let after = names(&patched);
    let added_parts: Vec<&String> = after
        .iter()
        .filter(|name| !names(&original).contains(name))
        .collect();
    assert_eq!(
        added_parts.len(),
        2,
        "one slide part and its relationship part: {added_parts:?}"
    );
    let new_slide = after
        .iter()
        .find(|name| name.starts_with("ppt/slides/slide") && !names(&original).contains(name))
        .cloned()
        .unwrap_or_else(|| panic!("no fresh slide part: {after:?}"));
    assert_eq!(part(&patched, &new_slide), expected, "the model wrote the part");
    let base = new_slide.rsplit('/').next().unwrap_or_default();
    assert!(
        after.contains(&format!("ppt/slides/_rels/{base}.rels")),
        "the new part has a relationship part: {after:?}"
    );
    assert!(
        part(&patched, "[Content_Types].xml").contains(&new_slide),
        "the new part has a content-type override"
    );
    let presentation = part(&patched, "ppt/presentation.xml");
    assert_eq!(
        presentation.matches("<p:sldId ").count(),
        model.len(),
        "the slide list grows: {presentation}"
    );

    for (name, content) in entries(&original) {
        let now = entries(&patched)
            .into_iter()
            .find(|(other, _)| *other == name)
            .unwrap_or_else(|| panic!("original part {name} disappeared"));
        if name == "ppt/presentation.xml"
            || name == "ppt/_rels/presentation.xml.rels"
            || name == "[Content_Types].xml"
        {
            continue;
        }
        assert_eq!(content, now.1, "original part {name} must keep its bytes");
    }
}

/// A deck without a notes master accepts new speaker notes: the notes page,
/// its master and their relationships/content types are created, and no
/// original unmodelled part changes.
#[test]
fn adding_speaker_notes_to_a_page_that_has_none_is_patched() {
    let Some(original) = fixture() else {
        return;
    };
    let source = SourceTexts::of(&load_pptx_preserving(&original).expect("parse"));
    let imported = load_pptx(&original).expect("import");
    let mut model = model_slides(&imported);
    let Some(slide) = model.first_mut() else {
        return;
    };
    slide.notes = vec!["Speak to the numbers on this slide".to_string()];

    let outcome = preserve_pptx(&original, &source, &model).expect("preserve");
    match outcome {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_unmodelled_untouched(&original, &bytes);
            let notes = names(&bytes)
                .into_iter()
                .find(|name| name.starts_with("ppt/notesSlides/"))
                .unwrap_or_else(|| panic!("no notes page was created"));
            assert!(
                part(&bytes, &notes).contains("Speak to the numbers on this slide"),
                "the note text is in the new part"
            );
            assert!(
                part(&bytes, "ppt/slides/_rels/slide1.xml.rels").contains("notesSlides/"),
                "the slide now references its notes page"
            );
            assert!(
                part(&bytes, "[Content_Types].xml").contains(&notes),
                "the notes page has a content-type override"
            );
            assert!(
                part(&bytes, "ppt/notesMasters/notesMaster1.xml").contains("<p:notesMaster"),
                "a missing notes master is synthesized"
            );
            assert!(
                part(&bytes, "ppt/notesMasters/_rels/notesMaster1.xml.rels")
                    .contains("theme/theme1.xml"),
                "the synthesized master links the existing theme"
            );
            assert!(
                part(&bytes, "ppt/presentation.xml").contains("notesMasterIdLst"),
                "the presentation lists the synthesized master"
            );
        }
        other => panic!("adding notes must patch the real deck: {other:?}"),
    }
}
