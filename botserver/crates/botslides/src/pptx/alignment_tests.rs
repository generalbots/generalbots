//! Slide alignment: which model slide corresponds to which package slide, and
//! which ones are additions or deletions (#3268).

use super::alignment::align_slides;
use super::model::{ModelShape, ModelSlide};
use super::source::{SourceSlide, SourceTexts};
use crate::ooxml::{GeometryPx, TextFormat};

fn source_slide(part: &str, texts: &[&str]) -> SourceSlide {
    SourceSlide {
        part: part.to_string(),
        source_id: String::new(),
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

fn source_of(slides: Vec<SourceSlide>) -> SourceTexts {
    SourceTexts {
        paragraphs: slides.iter().map(|slide| slide.texts.clone()).collect(),
        parts: slides.iter().map(|slide| slide.part.clone()).collect(),
        slides,
    }
}

fn model_slide(texts: &[&str]) -> ModelSlide {
    ModelSlide {
        source_id: None,
        shapes: vec![ModelShape {
            paragraphs: texts.iter().map(|text| text.to_string()).collect(),
            rect: GeometryPx {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
            },
            format: TextFormat::default(),
            rotation: 0.0,
        }],
        tables: Vec::new(),
        pictures: 0,
        picture_frames: Vec::new(),
        picture_rotations: Vec::new(),
        charts: 0,
        chart_rotations: Vec::new(),
        table_rotations: Vec::new(),
        other: Vec::new(),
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
