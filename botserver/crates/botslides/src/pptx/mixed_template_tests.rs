//! #4263 — mixed-template PPTX save/inheritance regressions.
//!
//! Uses the synthetic two-master, 13-layout KEY02-like fixture (A/B/A slides,
//! distinct themes/fonts, reused layout names, spare layouts, local run and
//! color-map overrides, hidden master graphics) to prove inheritance survives
//! no-op saves, unrelated text edits, reorders and added slides.

use super::mixed_template_fixture::mixed_template_deck;
use super::test_support::{has_part, part, raw_entry};
use super::{
    load_pptx, model_slides, preserve_pptx, BackgroundFill, MasterChain, PartKind, PreservedPptx,
    SourceTexts,
};
use crate::ooxml::load_pptx_preserving;
use crate::types::Presentation;

pub(super) const MASTER_A: &str = "ppt/slideMasters/slideMaster1.xml";
pub(super) const MASTER_B: &str = "ppt/slideMasters/slideMaster2.xml";
pub(super) const THEME_A: &str = "ppt/theme/theme1.xml";
pub(super) const THEME_B: &str = "ppt/theme/theme2.xml";
pub(super) const LAYOUT_1: &str = "ppt/slideLayouts/slideLayout1.xml";
pub(super) const LAYOUT_2: &str = "ppt/slideLayouts/slideLayout2.xml";
pub(super) const LAYOUT_7: &str = "ppt/slideLayouts/slideLayout7.xml";

pub(super) fn resolve(chain: &MasterChain, deck: &[u8], slide_part: &str) -> super::ResolvedSlide {
    let xml = part(deck, slide_part);
    chain.resolve_slide(slide_part, &xml)
}

pub(super) fn inherited_names(chain: &MasterChain, deck: &[u8], slide_part: &str) -> Vec<String> {
    resolve(chain, deck, slide_part)
        .inherited_elements
        .into_iter()
        .filter_map(|element| element.name)
        .collect()
}

pub(super) fn all_layout_parts() -> Vec<String> {
    (1..=13)
        .map(|index| format!("ppt/slideLayouts/slideLayout{index}.xml"))
        .collect()
}

pub(super) fn assert_untouched_non_slide_parts(original: &[u8], edited: &[u8]) {
    let mut parts = vec![
        MASTER_A.to_string(),
        MASTER_B.to_string(),
        THEME_A.to_string(),
        THEME_B.to_string(),
        "ppt/media/logoA.png".to_string(),
        "ppt/media/logoB.png".to_string(),
        "ppt/media/backgroundA.png".to_string(),
        "ppt/media/backgroundB.png".to_string(),
    ];
    for layout in all_layout_parts() {
        let rels = format!("{}.rels", layout.replace("/slideLayouts/", "/slideLayouts/_rels/"));
        if has_part(original, &rels) {
            parts.push(rels);
        }
        parts.push(layout);
    }
    for name in parts {
        assert_eq!(
            raw_entry(edited, &name),
            raw_entry(original, &name),
            "{name} must be raw-copied unchanged"
        );
    }
}

pub(super) fn background_image_part(chain: &MasterChain, deck: &[u8], slide_part: &str) -> Option<String> {
    match resolve(chain, deck, slide_part).background.fill {
        BackgroundFill::Image { media_part, .. } => Some(media_part),
        other => panic!("expected an inherited picture background, got {other:?}"),
    }
}

pub(super) fn imported_title(imported: &Presentation, slide: usize) -> &crate::types::SlideElement {
    imported.slides[slide]
        .elements
        .iter()
        .find(|element| {
            element
                .content
                .text
                .as_deref()
                .is_some_and(|text| text.contains("slide") || text.contains("title") || text.contains("Derived"))
        })
        .or_else(|| imported.slides[slide].elements.first())
        .expect("title element")
}

#[test]
fn master_chain_resolves_ab_slides_themes_and_all_thirteen_layouts() {
    let deck = mixed_template_deck(false);
    for required in [
        MASTER_A,
        MASTER_B,
        THEME_A,
        THEME_B,
        LAYOUT_1,
        LAYOUT_2,
        LAYOUT_7,
        "ppt/slideLayouts/slideLayout6.xml",
        "ppt/slideLayouts/slideLayout13.xml",
        "ppt/slides/slide1.xml",
        "ppt/slides/slide2.xml",
        "ppt/slides/slide3.xml",
    ] {
        assert!(has_part(&deck, required), "missing part {required}");
    }
    for layout in all_layout_parts() {
        assert!(has_part(&deck, &layout), "missing layout part {layout}");
    }
    assert!(
        !has_part(&deck, "ppt/slideLayouts/_rels/slideLayout7.xml.rels"),
        "layout 7 exercises the master-side slideLayout fallback"
    );

    let chain = MasterChain::load(&deck).expect("load mixed inheritance chain");
    let slides = chain.slide_parts();
    assert_eq!(slides.len(), 3, "A/B/A presentation order");
    assert_eq!(slides[0], "ppt/slides/slide1.xml");
    assert_eq!(slides[1], "ppt/slides/slide2.xml");
    assert_eq!(slides[2], "ppt/slides/slide3.xml");

    let masters = chain.masters();
    assert_eq!(masters.len(), 2, "both master parts are kept");
    let master_a = &masters[0];
    assert_eq!(master_a.part, MASTER_A);
    assert_eq!(master_a.name, "A Master");
    assert_eq!(master_a.theme_part.as_deref(), Some(THEME_A));
    assert_eq!(master_a.theme_name, "Aurora");
    assert_eq!(master_a.major_font.as_deref(), Some("Aptos Display"));
    assert_eq!(master_a.minor_font.as_deref(), Some("Aptos"));
    assert_eq!(master_a.palette.get("accent1").map(String::as_str), Some("#2563eb"));
    assert_eq!(master_a.layouts.len(), 6, "all A layouts stay under master A");
    assert_eq!(master_a.slide_count, 2, "A slides resolve to master A");
    let master_b = &masters[1];
    assert_eq!(master_b.part, MASTER_B);
    assert_eq!(master_b.name, "B Master");
    assert_eq!(master_b.theme_part.as_deref(), Some(THEME_B));
    assert_eq!(master_b.theme_name, "Ember");
    assert_eq!(master_b.major_font.as_deref(), Some("Beta Display"));
    assert_eq!(master_b.minor_font.as_deref(), Some("Beta"));
    assert_eq!(master_b.palette.get("accent1").map(String::as_str), Some("#dc2626"));
    assert_eq!(master_b.layouts.len(), 7, "all B layouts stay under master B");
    assert_eq!(master_b.slide_count, 1, "the B slide resolves to master B");

    let layouts = chain.layouts();
    assert_eq!(layouts.len(), 13, "all 13 layout parts are summarised");
    let layout1 = layouts.iter().find(|l| l.part == LAYOUT_1).expect("layout1");
    let layout7 = layouts.iter().find(|l| l.part == LAYOUT_7).expect("layout7");
    assert_eq!(layout1.name, "Title Only");
    assert_eq!(layout7.name, "Title Only");
    assert_eq!(layout1.master_part.as_deref(), Some(MASTER_A));
    assert_eq!(layout7.master_part.as_deref(), Some(MASTER_B));
    assert_eq!(layout1.slide_count, 1);
    assert_eq!(layout7.slide_count, 1);
    let spare_a = layouts
        .iter()
        .find(|l| l.part == "ppt/slideLayouts/slideLayout6.xml")
        .expect("spare A layout");
    let spare_b = layouts
        .iter()
        .find(|l| l.part == "ppt/slideLayouts/slideLayout13.xml")
        .expect("spare B layout");
    assert_eq!(spare_a.slide_count, 0);
    assert_eq!(spare_b.slide_count, 0);
    assert_eq!(spare_a.master_part.as_deref(), Some(MASTER_A));
    assert_eq!(spare_b.master_part.as_deref(), Some(MASTER_B));

    let slide1 = resolve(&chain, &deck, "ppt/slides/slide1.xml");
    let slide2 = resolve(&chain, &deck, "ppt/slides/slide2.xml");
    let slide3 = resolve(&chain, &deck, "ppt/slides/slide3.xml");
    assert_eq!(slide1.layout_part.as_deref(), Some(LAYOUT_1));
    assert_eq!(slide1.master_part.as_deref(), Some(MASTER_A));
    assert_eq!(slide1.theme_part.as_deref(), Some(THEME_A));
    assert_eq!(slide1.theme_name, "Aurora");
    assert_eq!(slide1.background.source, PartKind::Master);
    assert_eq!(
        background_image_part(&chain, &deck, "ppt/slides/slide1.xml").as_deref(),
        Some("ppt/media/backgroundA.png")
    );

    assert_eq!(slide2.layout_part.as_deref(), Some(LAYOUT_7));
    assert_eq!(slide2.master_part.as_deref(), Some(MASTER_B));
    assert_eq!(slide2.theme_part.as_deref(), Some(THEME_B));
    assert_eq!(slide2.theme_name, "Ember");
    assert_eq!(
        background_image_part(&chain, &deck, "ppt/slides/slide2.xml").as_deref(),
        Some("ppt/media/backgroundB.png")
    );
    assert_eq!(slide3.layout_part.as_deref(), Some(LAYOUT_2));
    assert_eq!(slide3.master_part.as_deref(), Some(MASTER_A));
    assert_eq!(slide3.theme_part.as_deref(), Some(THEME_A));

    let colors1 = chain.theme_colors_for_resolved(&slide1).expect("A palette");
    assert_eq!(colors1.resolve("accent1").as_deref(), Some("#2563eb"));
    assert_eq!(colors1.resolve("tx1").as_deref(), Some("#2563eb"), "slide override maps tx1 to accent1");
    let colors2 = chain.theme_colors_for_resolved(&slide2).expect("B palette");
    assert_eq!(colors2.resolve("accent1").as_deref(), Some("#dc2626"));
    assert_eq!(colors2.resolve("tx1").as_deref(), Some("#1c1917"));
    let colors3 = chain.theme_colors_for_resolved(&slide3).expect("A palette");
    assert_eq!(colors3.resolve("tx1").as_deref(), Some("#101820"));

    let title1 = slide1.placeholders.first().expect("A title placeholder");
    assert_eq!(title1.ph_type, "title");
    assert_eq!(title1.frame_source, Some(PartKind::Layout));
    let frame1 = title1.frame.expect("layout title geometry");
    assert!((frame1.x - 80.0).abs() < 0.01 && (frame1.width - 900.0).abs() < 0.01);
    let style1 = title1.style_for_level(1).expect("A title style");
    assert_eq!(style1.color.as_deref(), Some("#2563eb"));
    assert_eq!(style1.font_family.as_deref(), Some("Aptos Display"));
    assert_eq!(style1.bold, Some(true));

    let title2 = slide2.placeholders.first().expect("B title placeholder");
    assert_eq!(title2.frame_source, Some(PartKind::Layout));
    let frame2 = title2.frame.expect("layout title geometry");
    assert!((frame2.x - 140.0).abs() < 0.01 && (frame2.width - 640.0).abs() < 0.01);
    let style2 = title2.style_for_level(1).expect("B title style");
    assert_eq!(style2.color.as_deref(), Some("#1c1917"));
    assert_eq!(style2.font_family.as_deref(), Some("Beta Display"));
    assert_eq!(style2.italic, Some(true));
    let body2 = slide2.placeholders.get(1).expect("B body placeholder");
    assert_eq!(body2.frame_source, Some(PartKind::Master), "missing body xfrm inherits from B master");
    let body_frame = body2.frame.expect("master body geometry");
    assert!((body_frame.x - 100.0).abs() < 0.01);

    // Master artwork: one inherited logo/footer/rule on visible slides, none
    // on the showMasterSp="0" slide; hidden shapes stay hidden.
    let names1 = inherited_names(&chain, &deck, "ppt/slides/slide1.xml");
    assert_eq!(names1.iter().filter(|n| n.ends_with("Logo")).count(), 1);
    assert!(names1.contains(&"A Logo".to_string()));
    assert!(names1.contains(&"A Footer".to_string()));
    assert!(names1.contains(&"A Layout 1 Rule".to_string()));
    assert!(!names1.contains(&"A Hidden".to_string()));
    let names2 = inherited_names(&chain, &deck, "ppt/slides/slide2.xml");
    assert_eq!(names2.iter().filter(|n| n.ends_with("Logo")).count(), 1);
    assert!(names2.contains(&"B Logo".to_string()));
    assert!(names2.contains(&"B Footer".to_string()));
    assert!(!names2.contains(&"B Hidden".to_string()));
    assert!(slide3.inherited_elements.is_empty(), "showMasterSp=0 suppresses master graphics");
    assert_eq!(slide3.placeholders.len(), 1, "placeholders still inherit geometry/style");
    assert_eq!(slide3.placeholders[0].frame_source, Some(PartKind::Layout));
}

#[test]
fn single_slide_seed_noop_and_derived_title_edit_keep_every_non_slide_part() {
    let deck = mixed_template_deck(true);
    assert!(has_part(&deck, MASTER_A) && has_part(&deck, MASTER_B));
    assert!(has_part(&deck, THEME_A) && has_part(&deck, THEME_B));
    for layout in all_layout_parts() {
        assert!(has_part(&deck, &layout), "the single-slide seed keeps {layout}");
    }
    let chain = MasterChain::load(&deck).expect("load seed chain");
    assert_eq!(chain.masters().len(), 2);
    assert_eq!(chain.layouts().len(), 13);
    assert_eq!(chain.slide_parts().len(), 1);

    let imported = load_pptx(&deck).expect("import single-slide seed");
    assert_eq!(imported.slides.len(), 1);
    let title = imported_title(&imported, 0);
    assert_eq!(title.content.text.as_deref(), Some("Derived title"));
    assert_eq!(title.style.color.as_deref(), Some("#2563eb"));
    assert_eq!(title.style.font_family.as_deref(), Some("Aptos Display"));

    let parsed = load_pptx_preserving(&deck).expect("preserve scan");
    let source = SourceTexts::of(&parsed);
    let model = model_slides(&imported);
    match preserve_pptx(&deck, &source, &model).expect("no-op preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, deck, "no-op save returns exact source bytes");
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        }
        other => panic!("single-slide no-op must stay byte-identical: {other:?}"),
    }

    let mut edited = model.clone();
    edited[0].shapes[0].paragraphs = vec!["Derived title edited".to_string()];
    let patched = match preserve_pptx(&deck, &source, &edited).expect("edit preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "{:?}", report.warnings);
            assert_eq!(report.slides_patched, 1);
            bytes
        }
        other => panic!("title edit must patch the slide part: {other:?}"),
    };
    assert_untouched_non_slide_parts(&deck, &patched);
    let slide = part(&patched, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:r><a:t>Derived title edited</a:t></a:r>"), "{slide}");
    assert_eq!(slide.matches("<p:sp>").count(), 1, "no new shapes");
    assert_eq!(slide.matches("<p:pic>").count(), 0, "inherited logo is not serialized");
    assert!(!slide.contains("<a:rPr"), "inherited weight/font/color is not hard-coded");
    assert!(!slide.contains("<a:solidFill"), "no fallback fill is written");
    assert!(!slide.contains("Aptos Display"), "theme font is not baked into the slide");
    assert!(!slide.contains("2563eb") && !slide.contains("2563EB"), "theme color is not baked in");

    let reopened = MasterChain::load(&patched).expect("cold reopen chain");
    assert_eq!(reopened.masters().len(), 2);
    assert_eq!(reopened.layouts().len(), 13);
    let reopened_slide = resolve(&reopened, &patched, "ppt/slides/slide1.xml");
    assert_eq!(reopened_slide.layout_part.as_deref(), Some(LAYOUT_1));
    assert_eq!(reopened_slide.master_part.as_deref(), Some(MASTER_A));
    assert_eq!(reopened_slide.theme_part.as_deref(), Some(THEME_A));
    let reopened_import = load_pptx(&patched).expect("cold reopen import");
    let reopened_title = imported_title(&reopened_import, 0);
    assert_eq!(reopened_title.content.text.as_deref(), Some("Derived title edited"));
    assert_eq!(reopened_title.style.color.as_deref(), Some("#2563eb"));
    assert_eq!(reopened_title.style.font_family.as_deref(), Some("Aptos Display"));
}
