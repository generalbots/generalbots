//! Slide alignment: which model slide corresponds to which package slide, and
//! which ones are additions or deletions (#3268).

use super::alignment::align_slides;
use super::model::{ModelShape, ModelSlide};
use super::source::{SourceSlide, SourceTexts};
use crate::ooxml::{GeometryPx, TextFormat};

fn source_slide(part: &str, texts: &[&str]) -> SourceSlide {
    identified_source_slide(part, "", texts)
}

fn identified_source_slide(part: &str, source_id: &str, texts: &[&str]) -> SourceSlide {
    SourceSlide {
        part: part.to_string(),
        source_id: source_id.to_string(),
        texts: texts.iter().map(|text| text.to_string()).collect(),
        shapes: Vec::new(),
        tables: Vec::new(),
        pictures: 0,
        picture_frames: Vec::new(),
        picture_rotations: Vec::new(),
        charts: 0,
        chart_rotations: Vec::new(),
        graphic_frames: 0,
        timing: Default::default(),
        notes: None,
    }
}

/// A picture-only slide with one frame at `x`, used to prove empty visible
/// text still collides unless a stable id or a unique fingerprint separates it.
fn source_picture_slide(part: &str, source_id: &str, x: f64) -> SourceSlide {
    let mut slide = identified_source_slide(part, source_id, &[]);
    slide.pictures = 1;
    slide.picture_frames = vec![GeometryPx {
        x,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    }];
    slide.picture_rotations = vec![0.0];
    slide
}

fn model_picture_slide(source_id: Option<&str>, x: f64) -> ModelSlide {
    let mut slide = model_slide(&[]);
    slide.shapes.clear();
    slide.source_id = source_id.map(str::to_string);
    slide.pictures = 1;
    slide.picture_frames = vec![GeometryPx {
        x,
        y: 0.0,
        width: 100.0,
        height: 100.0,
    }];
    slide.picture_rotations = vec![0.0];
    slide
}

fn source_of(slides: Vec<SourceSlide>) -> SourceTexts {
    SourceTexts {
        paragraphs: slides.iter().map(|slide| slide.texts.clone()).collect(),
        parts: slides.iter().map(|slide| slide.part.clone()).collect(),
        slides,
    }
}

fn model_slide(texts: &[&str]) -> ModelSlide {
    model_slide_with_id(None, texts)
}

fn model_slide_with_id(source_id: Option<&str>, texts: &[&str]) -> ModelSlide {
    ModelSlide {
        source_id: source_id.map(str::to_string),
        shapes: vec![ModelShape {
            paragraphs: texts.iter().map(|text| text.to_string()).collect(),
            run_selection: None,
            rect: GeometryPx {
                x: 0.0,
                y: 0.0,
                width: 100.0,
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
    }
}

fn deck() -> SourceTexts {
    source_of(vec![
        source_slide("ppt/slides/slide1.xml", &["A"]),
        source_slide("ppt/slides/slide2.xml", &["B"]),
        source_slide("ppt/slides/slide3.xml", &["C"]),
    ])
}

#[test]
fn an_untouched_deck_pairs_every_slide() {
    let source = deck();
    let model = vec![model_slide(&["A"]), model_slide(&["B"]), model_slide(&["C"])];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 0), (1, 1), (2, 2)]);
    assert!(alignment.added.is_empty());
    assert!(alignment.removed.is_empty());
    assert!(!alignment.is_structural());
    assert_eq!(alignment.order(3), vec![Some(0), Some(1), Some(2)]);
}

#[test]
fn a_slide_inserted_in_the_middle_is_an_addition() {
    let source = deck();
    let model = vec![
        model_slide(&["A"]),
        model_slide(&["New"]),
        model_slide(&["B"]),
        model_slide(&["C"]),
    ];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 0), (2, 1), (3, 2)]);
    assert_eq!(alignment.added, vec![1]);
    assert!(alignment.removed.is_empty());
    assert_eq!(
        alignment.order(4),
        vec![Some(0), None, Some(1), Some(2)]
    );
}

#[test]
fn a_deleted_slide_is_the_only_removed_one() {
    let source = deck();
    let model = vec![model_slide(&["A"]), model_slide(&["C"])];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 0), (1, 2)]);
    assert!(alignment.added.is_empty());
    assert_eq!(alignment.removed, vec![1]);
}

#[test]
fn an_edited_slide_stays_paired_with_its_own_part() {
    let source = deck();
    let model = vec![
        model_slide(&["A"]),
        model_slide(&["B edited"]),
        model_slide(&["C"]),
    ];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 0), (1, 1), (2, 2)]);
    assert!(alignment.added.is_empty() && alignment.removed.is_empty());
}

#[test]
fn a_reorder_keeps_every_part_and_changes_only_the_order() {
    let source = deck();
    let model = vec![model_slide(&["C"]), model_slide(&["A"]), model_slide(&["B"])];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 2), (1, 0), (2, 1)]);
    assert!(alignment.added.is_empty() && alignment.removed.is_empty());
    assert_eq!(
        alignment.order(3),
        vec![Some(2), Some(0), Some(1)]
    );
}

#[test]
fn every_slide_removed_leaves_nothing_paired() {
    let source = deck();
    let alignment = align_slides(&source, &[]);
    assert!(alignment.pairs.is_empty());
    assert_eq!(alignment.removed, vec![0, 1, 2]);
}

#[test]
fn deleting_the_first_of_two_duplicate_title_slides_keeps_the_survivor_id() {
    let source = source_of(vec![
        identified_source_slide(
            "ppt/slides/slide1.xml",
            "pptx:256:ppt/slides/slide1.xml",
            &["Review"],
        ),
        identified_source_slide(
            "ppt/slides/slide2.xml",
            "pptx:257:ppt/slides/slide2.xml",
            &["Review"],
        ),
    ]);
    // The model still holds the second slide's persisted id after the delete.
    let model = vec![ModelSlide {
        source_id: Some("pptx:257:ppt/slides/slide2.xml".to_string()),
        ..model_slide(&["Review"])
    }];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 1)]);
    assert_eq!(alignment.removed, vec![0]);
    assert!(alignment.added.is_empty());
    assert!(!alignment.is_ambiguous(), "the stable id proves the owner");
}

#[test]
fn swapping_two_duplicate_title_slides_uses_their_stable_ids() {
    let source = source_of(vec![
        identified_source_slide(
            "ppt/slides/slide1.xml",
            "pptx:256:ppt/slides/slide1.xml",
            &["Review"],
        ),
        identified_source_slide(
            "ppt/slides/slide2.xml",
            "pptx:257:ppt/slides/slide2.xml",
            &["Review"],
        ),
    ]);
    let model = vec![
        model_slide_with_id(Some("pptx:257:ppt/slides/slide2.xml"), &["Review"]),
        model_slide_with_id(Some("pptx:256:ppt/slides/slide1.xml"), &["Review"]),
    ];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 1), (1, 0)]);
    assert!(alignment.added.is_empty());
    assert!(alignment.removed.is_empty());
    assert!(!alignment.is_structural(), "a reorder only changes order");
    assert_eq!(alignment.order(2), vec![Some(1), Some(0)]);
    assert!(!alignment.is_ambiguous());
}

#[test]
fn duplicate_text_without_stable_ids_is_ambiguous_for_delete_and_swap() {
    let source = source_of(vec![
        source_slide("ppt/slides/slide1.xml", &["Review"]),
        source_slide("ppt/slides/slide2.xml", &["Review"]),
    ]);
    let delete = align_slides(&source, &[model_slide(&["Review"])]);
    assert!(delete.is_ambiguous(), "duplicate text cannot prove the survivor");
    assert!(delete.is_structural());

    let swap = align_slides(
        &source,
        &[model_slide(&["Review"]), model_slide(&["Review"])],
    );
    assert!(swap.is_ambiguous());
    assert_eq!(swap.ambiguous_slides, vec![0, 1]);
}

#[test]
fn duplicate_model_source_ids_are_reported_ambiguous() {
    let source = source_of(vec![
        identified_source_slide(
            "ppt/slides/slide1.xml",
            "pptx:256:ppt/slides/slide1.xml",
            &["Review"],
        ),
        identified_source_slide(
            "ppt/slides/slide2.xml",
            "pptx:257:ppt/slides/slide2.xml",
            &["Review"],
        ),
    ]);
    let model = vec![
        model_slide_with_id(Some("pptx:256:ppt/slides/slide1.xml"), &["Review"]),
        model_slide_with_id(Some("pptx:256:ppt/slides/slide1.xml"), &["Review"]),
    ];
    let alignment = align_slides(&source, &model);
    assert!(alignment.is_ambiguous());
    assert!(!alignment.ambiguous_slides.is_empty());
}

#[test]
fn picture_only_slides_without_identity_are_duplicate_and_ambiguous() {
    let source = source_of(vec![
        source_picture_slide("ppt/slides/slide1.xml", "", 0.0),
        source_picture_slide(
            "ppt/slides/slide2.xml",
            "pptx:257:ppt/slides/slide2.xml",
            0.0,
        ),
    ]);
    let delete = align_slides(&source, &[model_picture_slide(None, 0.0)]);
    assert!(
        delete.is_ambiguous(),
        "empty visible text is still duplicate evidence"
    );
    let identified = align_slides(
        &source,
        &[model_picture_slide(Some("pptx:257:ppt/slides/slide2.xml"), 0.0)],
    );
    assert_eq!(identified.pairs, vec![(0, 1)]);
    assert_eq!(identified.removed, vec![0]);
    assert!(!identified.is_ambiguous());
}

#[test]
fn unique_picture_geometry_separates_picture_only_slides_without_ids() {
    let source = source_of(vec![
        source_picture_slide("ppt/slides/slide1.xml", "", 0.0),
        source_picture_slide("ppt/slides/slide2.xml", "", 200.0),
    ]);
    let model = vec![
        model_picture_slide(None, 200.0),
        model_picture_slide(None, 0.0),
    ];
    let alignment = align_slides(&source, &model);
    assert_eq!(alignment.pairs, vec![(0, 1), (1, 0)]);
    assert!(!alignment.is_ambiguous());
}
