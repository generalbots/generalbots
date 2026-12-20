//! #4263 — mixed-template save regressions: B-title edit, reorder and added
//! slide keep each slide's layout → master → theme chain, local overrides and
//! both masters' spare layouts intact.

use super::mixed_template_fixture::mixed_template_deck;
use super::mixed_template_tests::{
    all_layout_parts, assert_untouched_non_slide_parts, background_image_part, imported_title,
    inherited_names, resolve, LAYOUT_1, LAYOUT_2, LAYOUT_7, MASTER_A, MASTER_B, THEME_A, THEME_B,
};
use super::test_support::{has_part, model, part, raw_entry, shape};
use super::{load_pptx, model_slides, preserve_pptx, MasterChain, PreservedPptx, SourceTexts};
use crate::ooxml::load_pptx_preserving;

#[test]
fn editing_only_the_b_title_keeps_inheritance_overrides_and_logo_counts() {
    let deck = mixed_template_deck(false);
    let parsed = load_pptx_preserving(&deck).expect("preserve scan");
    let source = SourceTexts::of(&parsed);
    let imported = load_pptx(&deck).expect("import mixed deck");
    assert_eq!(imported.slides.len(), 3);
    let title2 = imported_title(&imported, 1);
    assert_eq!(title2.style.color.as_deref(), Some("#1c1917"));
    assert_eq!(title2.style.font_family.as_deref(), Some("Beta Display"));
    let body2 = imported.slides[1]
        .elements
        .iter()
        .find(|element| element.content.text.as_deref() == Some("Local override"))
        .expect("locally overridden body run");
    assert_eq!(body2.style.color.as_deref(), Some("#dc2626"), "scheme override resolves through B theme");
    assert_eq!(body2.style.font_family.as_deref(), Some("Courier New"));
    assert_eq!(body2.style.font_weight.as_deref(), Some("bold"));

    let model = model_slides(&imported);
    match preserve_pptx(&deck, &source, &model).expect("untouched preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, deck);
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("untouched mixed deck must stay byte-identical: {other:?}"),
    }

    let mut edited = model.clone();
    let b_title = edited[1]
        .shapes
        .iter_mut()
        .find(|shape| shape.paragraphs.iter().any(|text| text == "B slide with local run override"))
        .expect("B title shape");
    b_title.paragraphs = vec!["B slide edited".to_string()];
    let patched = match preserve_pptx(&deck, &source, &edited).expect("edit preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("B title edit must patch: {other:?}"),
    };
    assert_untouched_non_slide_parts(&deck, &patched);
    for untouched in ["ppt/slides/slide1.xml", "ppt/slides/slide3.xml"] {
        assert_eq!(raw_entry(&patched, untouched), raw_entry(&deck, untouched), "{untouched} must stay raw");
    }
    let slide2 = part(&patched, "ppt/slides/slide2.xml");
    assert!(slide2.contains("<a:r><a:t>B slide edited</a:t></a:r>"), "{slide2}");
    assert_eq!(slide2.matches("<p:sp>").count(), 2, "no duplicate slide shapes");
    assert_eq!(slide2.matches("<p:pic>").count(), 0, "no slide-level logo copy");
    assert_eq!(slide2.matches("<a:rPr").count(), 1, "only the authored body override remains");
    assert_eq!(slide2.matches("<a:solidFill").count(), 1, "no inherited fill is serialized");
    assert!(!slide2.contains("Beta Display"), "inherited font is not hard-coded");
    assert!(!slide2.contains("1c1917") && !slide2.contains("1C1917"), "inherited color is not hard-coded");

    let reopened = MasterChain::load(&patched).expect("cold reopen chain");
    let reopened_slide1 = resolve(&reopened, &patched, "ppt/slides/slide1.xml");
    let reopened_slide2 = resolve(&reopened, &patched, "ppt/slides/slide2.xml");
    let reopened_slide3 = resolve(&reopened, &patched, "ppt/slides/slide3.xml");
    assert_eq!(reopened_slide1.layout_part.as_deref(), Some(LAYOUT_1));
    assert_eq!(reopened_slide2.layout_part.as_deref(), Some(LAYOUT_7));
    assert_eq!(reopened_slide2.master_part.as_deref(), Some(MASTER_B));
    assert_eq!(reopened_slide2.theme_part.as_deref(), Some(THEME_B));
    assert_eq!(reopened_slide3.layout_part.as_deref(), Some(LAYOUT_2));
    let colors1 = reopened.theme_colors_for_resolved(&reopened_slide1).expect("A palette");
    let colors2 = reopened.theme_colors_for_resolved(&reopened_slide2).expect("B palette");
    assert_eq!(colors1.resolve("accent1").as_deref(), Some("#2563eb"));
    assert_eq!(colors2.resolve("accent1").as_deref(), Some("#dc2626"));
    assert_eq!(
        background_image_part(&reopened, &patched, "ppt/slides/slide2.xml").as_deref(),
        Some("ppt/media/backgroundB.png")
    );
    for part_name in ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/slides/slide3.xml"] {
        let names = inherited_names(&reopened, &patched, part_name);
        assert_eq!(
            names.iter().filter(|name| name.ends_with("Logo")).count(),
            if part_name == "ppt/slides/slide3.xml" { 0 } else { 1 },
            "logo count on {part_name}"
        );
        assert!(!names.contains(&"A Hidden".to_string()));
        assert!(!names.contains(&"B Hidden".to_string()));
    }
    assert!(reopened_slide3.inherited_elements.is_empty());

    let reopened_import = load_pptx(&patched).expect("cold reopen import");
    let reopened_title2 = imported_title(&reopened_import, 1);
    assert_eq!(reopened_title2.content.text.as_deref(), Some("B slide edited"));
    assert_eq!(reopened_title2.style.color.as_deref(), Some("#1c1917"));
    assert_eq!(reopened_title2.style.font_family.as_deref(), Some("Beta Display"));
    let reopened_body2 = reopened_import.slides[1]
        .elements
        .iter()
        .find(|element| element.content.text.as_deref() == Some("Local override"))
        .expect("preserved local override");
    assert_eq!(reopened_body2.style.color.as_deref(), Some("#dc2626"));
    assert_eq!(reopened_body2.style.font_family.as_deref(), Some("Courier New"));
}

#[test]
fn reorder_and_added_slide_keep_the_mixed_chain_and_spare_layouts() {
    let deck = mixed_template_deck(false);
    let parsed = load_pptx_preserving(&deck).expect("preserve scan");
    let source = SourceTexts::of(&parsed);
    let imported = load_pptx(&deck).expect("import mixed deck");
    let slides = model_slides(&imported);
    let reordered = vec![slides[1].clone(), slides[0].clone(), slides[2].clone()];
    let patched = match preserve_pptx(&deck, &source, &reordered).expect("reorder preserve") {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("reordering must patch the slide list: {other:?}"),
    };
    assert_untouched_non_slide_parts(&deck, &patched);
    for slide in ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml", "ppt/slides/slide3.xml"] {
        assert_eq!(raw_entry(&patched, slide), raw_entry(&deck, slide), "{slide} stays raw");
    }
    let presentation = part(&patched, "ppt/presentation.xml");
    let b_first = presentation.find("id=\"257\"").expect("B slide id");
    let a_second = presentation.find("id=\"256\"").expect("A slide id");
    assert!(b_first < a_second, "B slide moved first: {presentation}");
    let reordered_import = load_pptx(&patched).expect("reopen reordered deck");
    assert_eq!(reordered_import.slides.len(), 3);
    let second_model = model_slides(&reordered_import);
    // Cold reopen then put B back between the two A slides.
    let restored = vec![second_model[1].clone(), second_model[0].clone(), second_model[2].clone()];
    let parsed_restored = load_pptx_preserving(&patched).expect("scan reordered");
    let restored_source = SourceTexts::of(&parsed_restored);
    let patched_again = match preserve_pptx(&patched, &restored_source, &restored)
        .expect("second preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("second reorder must patch: {other:?}"),
    };
    let restored_presentation = part(&patched_again, "ppt/presentation.xml");
    let a_first = restored_presentation.find("id=\"256\"").expect("A slide id");
    let b_middle = restored_presentation.find("id=\"257\"").expect("B slide id");
    let a_last = restored_presentation.find("id=\"258\"").expect("A slide id");
    assert!(a_first < b_middle && b_middle < a_last, "{restored_presentation}");
    let chain = MasterChain::load(&patched_again).expect("reopen restored chain");
    assert_eq!(chain.masters().len(), 2);
    assert_eq!(chain.layouts().len(), 13);
    assert_eq!(resolve(&chain, &patched_again, "ppt/slides/slide2.xml").master_part.as_deref(), Some(MASTER_B));
    assert_eq!(resolve(&chain, &patched_again, "ppt/slides/slide1.xml").master_part.as_deref(), Some(MASTER_A));

    // Adding a slide after the B slide must follow B's layout, not layout1.
    let parsed_again = load_pptx_preserving(&patched_again).expect("scan restored");
    let base = model_slides(&load_pptx(&patched_again).expect("import restored"));
    let new_slide = model(vec![shape(
        &["Inserted next to B"],
        (10.0, 20.0, 400.0, 100.0),
    )]);
    let with_added = vec![base[0].clone(), base[1].clone(), new_slide, base[2].clone()];
    let added_bytes = match preserve_pptx(
        &patched_again,
        &SourceTexts::of(&parsed_again),
        &with_added,
    )
    .expect("add preserve")
    {
        PreservedPptx::Patched(bytes, _) => bytes,
        other => panic!("adding a slide must patch the package: {other:?}"),
    };
    let new_rels = part(&added_bytes, "ppt/slides/_rels/slide4.xml.rels");
    assert!(new_rels.contains("../slideLayouts/slideLayout7.xml"), "{new_rels}");
    assert!(!new_rels.contains("slideLayout1.xml"), "new slide must not jump to master A: {new_rels}");
    let added_chain = MasterChain::load(&added_bytes).expect("load added chain");
    assert_eq!(added_chain.masters().len(), 2);
    assert_eq!(added_chain.layouts().len(), 13);
    assert!(has_part(&added_bytes, "ppt/slideLayouts/slideLayout6.xml"));
    assert!(has_part(&added_bytes, "ppt/slideLayouts/slideLayout13.xml"));
    let new_xml = part(&added_bytes, "ppt/slides/slide4.xml");
    let resolved_new = added_chain.resolve_slide("ppt/slides/slide4.xml", &new_xml);
    assert_eq!(resolved_new.master_part.as_deref(), Some(MASTER_B));
    assert_eq!(resolved_new.theme_part.as_deref(), Some(THEME_B));
    for layout in all_layout_parts() {
        assert_eq!(
            raw_entry(&added_bytes, &layout),
            raw_entry(&patched_again, &layout),
            "{layout} survives the added-slide save"
        );
    }
    assert_eq!(raw_entry(&added_bytes, MASTER_A), raw_entry(&patched_again, MASTER_A));
    assert_eq!(raw_entry(&added_bytes, MASTER_B), raw_entry(&patched_again, MASTER_B));
    assert_eq!(raw_entry(&added_bytes, THEME_A), raw_entry(&patched_again, THEME_A));
    assert_eq!(raw_entry(&added_bytes, THEME_B), raw_entry(&patched_again, THEME_B));
}
